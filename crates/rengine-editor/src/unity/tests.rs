use super::*;
use flate2::{Compression, write::GzEncoder};
use std::io::Cursor;
use zip::write::SimpleFileOptions;

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("rengine-unity-{nonce}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn dir(&self) -> PathBuf {
        self.0.join("작업 프로젝트")
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        if self.0.canonicalize().ok().as_ref() == Some(&self.0) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
fn png(color: u8) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        2,
        2,
        image::Rgba([color, 30, 60, 255]),
    ))
    .write_to(&mut out, image::ImageFormat::Png)
    .unwrap();
    out.into_inner()
}
fn unity(files: &[(&str, &[u8])]) -> Vec<u8> {
    let gz = GzEncoder::new(Vec::new(), Compression::fast());
    let mut tar = tar::Builder::new(gz);
    for (i, (path, data)) in files.iter().enumerate() {
        for (name, bytes) in [
            ("asset", *data),
            ("preview.png", &b"thumbnail"[..]),
            ("pathname", path.as_bytes()),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o600);
            header.set_size(bytes.len() as u64);
            header.set_cksum();
            tar.append_data(&mut header, format!("{:032x}/{name}", i + 1), bytes)
                .unwrap();
        }
    }
    tar.into_inner().unwrap().finish().unwrap()
}
fn zipfile(file: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(file).unwrap());
    for (key, bytes) in entries {
        zip.start_file(*key, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn nested_package_does_not_extract_untrusted_paths_or_code() -> Result<()> {
    let temp = Sandbox::new();
    let file = temp.0.join("단일.zip");
    let data = unity(&[
        ("Assets/Test/꽃.png\n00", &png(88)),
        ("Assets/../unsafe.jpg", &png(0)),
        ("Assets/Editor/Test.cs", b"ignored"),
    ]);
    zipfile(
        &file,
        &[
            ("../bad.png", &png(15)),
            ("Package/Original.unitypackage", &data),
            ("Editor/addon.dll", b"bad"),
        ],
    );
    let before = fs::read(&file)?;
    let page = process(&file, None, &json!({"supported":true}))?;
    assert_eq!(page["total"], 3);
    assert_eq!(page["ignored"], 2);
    assert_eq!(page["supported"], 1);
    assert_eq!(page["items"][0]["guid"], format!("{:032x}", 1));
    assert!(!temp.dir().exists());
    assert!(
        process(
            &file,
            Some(&temp.dir()),
            &json!({"fingerprint":"older-listing"})
        )
        .is_err()
    );
    let result = process(
        &file,
        Some(&temp.dir()),
        &json!({"path":page["items"][0]["path"],"fingerprint":page["fingerprint"]}),
    )?;
    assert_eq!(result["imported"], 1);
    let asset = project::load(&temp.dir())?.1.game.assets.remove(0);
    assert_eq!(fs::read(temp.dir().join(asset.path))?, png(88));
    assert_eq!(before, fs::read(&file)?);
    assert!(!temp.0.join("bad.png").exists());
    assert_eq!(fs::read_dir(temp.dir().join("assets/unity"))?.count(), 1);
    Ok(())
}
#[test]
fn raw_folder_slicing_and_stage_before_markdown() -> Result<()> {
    let t = Sandbox::new();
    let dir = t.0.join("Assets");
    fs::create_dir(&dir)?;
    fs::write(dir.join("sheet.png"), png(77))?;
    fs::write(
        dir.join("sheet.png.meta"),
        "fileFormatVersion: 2\nguid: 00000000000000000000000000000001\nTextureImporter:\n  spriteMode: 2\n  spriteSheet:\n    sprites:\n    - name: Green\n      rect: {x: 0, y: 1, width: 1, height: 1}\n",
    )?;
    let result = process(&dir, Some(&t.dir()), &json!({"kind":"sprite","stage":true}))?;
    assert_eq!(result["imported"], 1);
    assert!(!t.dir().join("game.json").exists());
    let item = &result["items"][0];
    let (_, _, data) = assets::inspect(&t.dir(), item["path"].as_str().unwrap())?;
    assert_eq!(data["details"]["width"], 1);
    let plan = json!({"title":"Unity","template":"topdown","operations":[{"op":"import_asset","value":{"id":"test","path":item["path"]}},{"op":"set","collection":"actors","id":"hero","path":"/asset","value":"test"}]});
    crate::design::create_text(
        &format!("\u{60}\u{60}\u{60}rengine\n{plan}\n\u{60}\u{60}\u{60}"),
        &t.dir(),
        true,
    )?;
    assert_eq!(
        project::load(&t.dir())?.1.game.actor("hero").unwrap().asset,
        "test"
    );
    Ok(())
}
#[test]
fn mcp_requires_relative_package_and_revision_and_can_restore() -> Result<()> {
    let t = Sandbox::new();
    let pkg = t.0.join("Test.unitypackage");
    let dir = t.dir();
    fs::create_dir(&dir)?;
    fs::write(
        &pkg,
        unity(&[
            ("Assets/invalid.png", b"broken"),
            ("Assets/texture.png", &png(42)),
        ]),
    )?;
    let base = project::init(&dir, crate::template::create("topdown", 2)?)?;
    let req = json!({"package":"Test.unitypackage","base_revision":base});
    let call = |name: &str, data: &Value| in_warehouse(&t.0, &dir, name, data);
    assert!(call("unity_list", &json!({"package":"../Test.unitypackage"})).is_err());
    assert!(call("unity_import", &json!({"package":"Test.unitypackage"})).is_err());
    assert_eq!(
        call("unity_packages", &json!({"search":"test"}))?["total"],
        1
    );
    let applied = call("unity_import", &req)?;
    assert_eq!(applied["failed"], 1);
    assert_eq!(applied["imported"], 1);
    assert!(call("unity_import", &req).is_err());
    let mut again = json!({"package":"Test.unitypackage","base_revision":applied["revision"],"search":"texture"});
    assert_eq!(call("unity_import", &again)?["skipped"], 1);
    assert_eq!(project::load(&dir)?.1.number, 2);
    fs::write(&pkg, unity(&[("Assets/texture.png", &png(12))]))?;
    assert!(call("unity_import", &again).is_err());
    assert_eq!(fs::read_dir(dir.join("assets/unity"))?.count(), 1);
    again["replace"] = json!(true);
    let changed = call("unity_import", &again)?;
    let current = project::load(&dir)?.1.game;
    assert_eq!(current.assets.len(), 1);
    assert_eq!(current.assets[0].hash, crate::hash(&png(12)));
    crate::api::call(
        &dir,
        "revert_changes",
        &json!({"base_revision":changed["revision"],"restore":applied["revision"]}),
    )?;
    assert_eq!(
        project::load(&dir)?.1.game.assets[0].hash,
        crate::hash(&png(42))
    );
    Ok(())
}
#[test]
fn invalid_or_unsupported_inputs_fail_without_creating_game() -> Result<()> {
    let t = Sandbox::new();
    let path = t.0.join("invalid.unitypackage");
    for file in [
        b"not gzip".to_vec(),
        unity(&[("Assets/script.cs", b"do not run")]),
        unity(&[("Assets/foo.mp3", b"broken")]),
    ] {
        fs::write(&path, file)?;
        assert!(process(&path, Some(&t.dir()), &json!({})).is_err());
        assert!(!t.dir().join("game.json").exists());
    }
    Ok(())
}
