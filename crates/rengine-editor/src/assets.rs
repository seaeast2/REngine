use crate::{
    Result,
    model::{Asset, Game},
    motion,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// Only asset-local, ordinary relative paths are ever accepted by the player and MCP.
pub fn local_file(root: &Path, relative: &str, folder: &str) -> Result<PathBuf> {
    if !relative.starts_with(&format!("{folder}/"))
        || relative.contains([':', '\\', '#', '?'])
        || relative
            .split('/')
            .any(|s| s.is_empty() || s.trim_end_matches([' ', '.']) != s)
        || Path::new(relative)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(format!("invalid {folder} path {relative:?}").into());
    }
    let mut path = root.to_path_buf();
    for segment in relative.split('/') {
        path.push(segment);
        if fs::symlink_metadata(&path)?.is_symlink()
            || !path.canonicalize()?.starts_with(root.canonicalize()?)
        {
            return Err(format!("outside project {relative:?}").into());
        }
    }
    if !path.is_file() {
        return Err(format!("{relative} is not a file").into());
    }
    Ok(path)
}

pub fn inspect(root: &Path, path: &str) -> Result<(String, String, Value)> {
    let file = local_file(root, path, "assets")?;
    if file.metadata()?.len() > 256 * 1024 * 1024 {
        return Err("asset exceeds 256 MiB".into());
    }
    let bytes = fs::read(&file)?;
    let ext = file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    inspect_bytes(&bytes, &ext)
}

pub(crate) fn inspect_bytes(bytes: &[u8], ext: &str) -> Result<(String, String, Value)> {
    let (kind, details) = match ext {
        "png" | "jpg" | "jpeg" => {
            let format = image::ImageFormat::from_extension(ext).unwrap();
            if image::guess_format(bytes)? != format {
                return Err("image extension mismatch".into());
            }
            let reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
            let (w, h) = reader.into_dimensions()?;
            if w as u64 * h as u64 > 32_000_000 {
                return Err("image too large".into());
            }
            let decoded = image::load_from_memory_with_format(bytes, format)?;
            (
                "image",
                json!({"width":w,"height":h,"alpha":decoded.color().has_alpha()}),
            )
        }
        "glb" => ("model", motion::inspect_glb(bytes)?),
        "ogg"
            if bytes.starts_with(b"OggS") && bytes.windows(6).take(128).any(|x| x == b"vorbis") =>
        {
            ("audio", json!({"codec":"vorbis"}))
        }
        "wav" if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") => {
            ("audio", json!({"codec":"wav"}))
        }
        "ttf" | "otf" if bytes.starts_with(b"OTTO") || bytes.starts_with(&[0, 1, 0, 0]) => {
            ("font", json!({}))
        }
        _ => return Err(format!("unsupported or invalid asset format {ext}").into()),
    };
    Ok((
        kind.into(),
        crate::hash(bytes),
        json!({"bytes":bytes.len(),"format":ext,"details":details}),
    ))
}

pub fn import(root: &Path, mut asset: Asset) -> Result<Asset> {
    (asset.kind, asset.hash, asset.metadata) = inspect(root, &asset.path)?;
    Ok(asset)
}
pub fn verify(root: &Path, asset: &Asset) -> Result<()> {
    let file = local_file(root, &asset.path, "assets")?;
    if file.metadata()?.len() > 256 * 1024 * 1024 || crate::hash(&fs::read(file)?) != asset.hash {
        return Err(format!("{} changed, reimport asset {}", asset.path, asset.id).into());
    }
    Ok(())
}
pub fn catalog(root: &Path, game: &Game) -> Result<Value> {
    let mut pending = vec![root.join("assets")];
    let mut items = vec![];
    while let Some(dir) = pending.pop() {
        if !dir.exists() || dir.is_symlink() {
            continue;
        }
        for e in fs::read_dir(dir)? {
            let e = e?;
            if e.file_type()?.is_dir() {
                pending.push(e.path());
                continue;
            }
            if !e.file_type()?.is_file() {
                continue;
            }
            let path = e
                .path()
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            let mut item = match inspect(root, &path) {
                Ok((kind, hash, metadata)) => json!({"kind":kind,"hash":hash,"metadata":metadata,
                 "ids_with_same_hash":game.assets.iter().filter(|a|a.hash==hash).map(|a|&a.id).collect::<Vec<_>>()}),
                Err(e) => json!({"error":e.to_string()}),
            };
            item["path"] = path.into();
            items.push(item);
        }
    }
    items.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(json!(items))
}

pub fn usage(game: &Game, id: &str) -> Value {
    json!({"actors":game.actors.iter().filter(|a| a.asset==id).map(|a| &a.id).collect::<Vec<_>>(),
        "prefabs":game.prefabs.iter().filter(|a|a.asset==id).map(|a|&a.id).collect::<Vec<_>>(),
        "music":game.music==id})
}
