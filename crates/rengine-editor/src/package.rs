use crate::{
    Result, assets,
    project::{self, Revision},
    validate,
};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

pub mod resume;

fn release(root: &Path) -> Result<(String, Revision)> {
    let (revision, stored) = project::load(root)?;
    let expected = fs::read_to_string(root.join("release.id"))?;
    if expected != revision {
        return Err("packaged game revision mismatch".into());
    }
    Ok((revision, stored))
}

pub fn verify(root: &Path) -> Result<Value> {
    let (revision, stored) = release(root)?;
    let end = validate::complete(root, &stored.game)?;
    Ok(
        json!({"revision":revision,"phase":end.phase,"tick":end.tick,"events":end.events,"score":end.score}),
    )
}

pub fn build(root: &Path, id: &str, stored: &Revision) -> Result<Value> {
    if !cfg!(feature = "render") {
        return Err("building a playable game requires render feature".into());
    }
    let game = &stored.game;
    let end = validate::complete(root, game)?;
    let bytes = project::bytes(stored)?;
    if crate::hash(&bytes) != id {
        return Err("noncanonical game.json. edit using plan_changes".into());
    }
    let dist = project::safe_dir(root, "dist")?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = dist.join(format!("{}-{nonce}", &id[..12]));
    fs::create_dir(&path)?;
    let mut copied = std::collections::HashSet::new();
    for asset in &game.assets {
        if !copied.insert(&asset.path) {
            continue;
        }
        let file = assets::local_file(root, &asset.path, "assets")?;
        let target = path.join(&asset.path);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(file, target)?;
        assets::verify(&path, asset)?;
    }
    fs::write(path.join("game.json"), bytes)?;
    fs::write(path.join("release.id"), id)?;
    let exe = path.join(format!("Game{}", std::env::consts::EXE_SUFFIX));
    fs::copy(std::env::current_exe()?, &exe)?;
    // Test the installed binary, resolving files against the package, not the editor.
    let output = Command::new(exe.canonicalize()?)
        .arg("--verify")
        .current_dir(&path)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "packaged replay failed {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let verified: Value = serde_json::from_slice(&output.stdout)?;
    if verified["revision"] != id
        || verified["phase"] != "won"
        || verified["tick"] != end.tick
        || verified["events"] != json!(end.events)
    {
        return Err("package and editor replay differ".into());
    }
    let report = json!({"revision":id,"verified":verified,"profile":if cfg!(debug_assertions){"debug"}else{"release"},
        "assets":copied.len(),"platform":std::env::consts::OS,"arch":std::env::consts::ARCH,
        "executable":std::path::absolute(exe)?,"game":game.title});
    fs::write(path.join("verification.json"), project::bytes(&report)?)?;
    Ok(report)
}

#[cfg(feature = "render")]
pub fn launch(
    root: &Path,
    game: crate::model::Game,
    review: bool,
    capture: Option<(u32, std::path::PathBuf)>,
    focus: Option<String>,
) -> Result<()> {
    validate::ensure(root, &game)?;
    Ok(crate::view::run(root, game, review, capture, focus)?)
}
#[cfg(not(feature = "render"))]
pub fn launch(
    _: &Path,
    _: crate::model::Game,
    _: bool,
    _: Option<(u32, std::path::PathBuf)>,
    _: Option<String>,
) -> Result<()> {
    Err("render disabled in this build".into())
}

/// Every GPU request has its own Bevy process so MCP stdout stays a JSON-RPC transport.
pub fn capture(root: &Path, id: &str, tick: u32, candidate: bool) -> Result<Value> {
    if !cfg!(feature = "render") {
        return Err("render disabled in this build".into());
    }
    let dir = project::safe_dir(root, ".rengine/frames")?;
    let frame = dir.join(format!("{id}-{tick}.png"));
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("capture")
        .arg(root)
        .arg(tick.to_string())
        .arg(id);
    if candidate {
        command.arg("--candidate");
    }
    let output = command.output()?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "GPU capture failed. {}",
            err.lines()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n")
        )
        .into());
    }
    let info = image::image_dimensions(&frame)?;
    if info != (1280, 720) {
        return Err("frame dimensions differ from expected 1280x720".into());
    }
    Ok(
        json!({"path":std::path::absolute(&frame)?,"hash":crate::hash(&fs::read(&frame)?),"observed_tick":tick,"revision":id,"size":[info.0,info.1]}),
    )
}
