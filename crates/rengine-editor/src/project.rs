use crate::{Result, assets, edit, hash, model::Game, required, validate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    pub number: u64,
    pub previous: String,
    pub design: String,
    pub game: Game,
}

pub fn bytes<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec_pretty(value)?)
}

pub fn write(path: &Path, contents: &[u8]) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().ok_or("missing directory")?;
    let temp = parent.join(format!(
        ".writing-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = File::create_new(&temp)?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)?;
    Ok(())
}

pub fn safe_dir(root: &Path, name: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in name.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains([':', '\\']) {
            return Err("invalid directory name".into());
        }
        path.push(part);
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
        if !path.is_dir()
            || path.is_symlink()
            || !path.canonicalize()?.starts_with(root.canonicalize()?)
        {
            return Err("unsafe project directory".into());
        }
    }
    Ok(path)
}

pub fn docs(root: &Path) -> Result<Value> {
    let mut paths = vec![];
    let mut pending = vec![root.join("docs")];
    while let Some(dir) = pending.pop() {
        if !dir.exists() || dir.is_symlink() {
            continue;
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path())
            } else if entry.file_type()?.is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("md"))
            {
                paths.push(
                    entry
                        .path()
                        .strip_prefix(root)?
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    paths.sort();
    let mut result = vec![];
    for name in paths {
        let data = fs::read_to_string(assets::local_file(root, &name, "docs")?)?;
        result.push(json!({"path":name,"hash":hash(data.as_bytes()),"title":data.lines().find_map(|l| l.strip_prefix("# ")),"bytes":data.len()}))
    }
    Ok(json!(result))
}
fn design(root: &Path) -> Result<String> {
    Ok(hash(&bytes(&docs(root)?)?))
}

pub fn load(root: &Path) -> Result<(String, Revision)> {
    let path = root.join("game.json");
    if path.is_symlink() {
        return Err("invalid game.json".into());
    }
    let data = fs::read(path).map_err(|e| format!("{} game.json {e}", root.display()))?;
    Ok((hash(&data), serde_json::from_slice(&data)?))
}

fn stored(root: &Path, folder: &str, id: &str) -> Result<Vec<u8>> {
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected 64 digit revision hash".into());
    }
    let file = assets::local_file(root, &format!(".rengine/{folder}/{id}.json"), ".rengine")?;
    let data = fs::read(file)?;
    if hash(&data) != id {
        return Err(format!("modified {folder}/{id}").into());
    }
    Ok(data)
}

fn lock(root: &Path) -> Result<File> {
    let path = safe_dir(root, ".rengine")?.join("project.lock");
    if path.is_symlink() {
        return Err("invalid project.lock".into());
    }
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock()
        .map_err(|_| "project busy. retry after the other edit finishes")?;
    Ok(file)
}

pub fn init(root: &Path, game: Game) -> Result<String> {
    let _lock = lock(root)?;
    if root.join("game.json").try_exists()? {
        return Err("project already exists".into());
    }
    validate::ensure(root, &game)?;
    let data = bytes(&Revision {
        number: 1,
        previous: String::new(),
        design: design(root)?,
        game,
    })?;
    write(&root.join("game.json"), &data)?;
    Ok(hash(&data))
}

pub fn plan(root: &Path, request: &Value) -> Result<Value> {
    let (base, current) = load(root)?;
    if required(request, "base_revision")? != base {
        return Err(format!("revision conflict, current {base}").into());
    }
    let game = if let Some(revert) = request.get("restore").and_then(Value::as_str) {
        if request.get("operations").is_some() {
            return Err("choose restore or operations".into());
        }
        serde_json::from_slice::<Revision>(&stored(root, "history", revert)?)?.game
    } else {
        edit::apply(root, &current.game, &request["operations"])?
    };
    let diagnostics = validate::check(root, &game);
    let changes = edit::diff(&current.game, &game);
    let revision = Revision {
        number: current.number.checked_add(1).ok_or("revision overflow")?,
        previous: base.clone(),
        design: design(root)?,
        game,
    };
    let data = bytes(&revision)?;
    let id = hash(&data);
    write(
        &safe_dir(root, ".rengine/candidates")?.join(format!("{id}.json")),
        &data,
    )?;
    Ok(
        json!({"candidate":id,"base_revision":base,"changes":changes,"diagnostics":diagnostics,"valid":diagnostics.is_empty()}),
    )
}

pub fn select(root: &Path, request: &Value) -> Result<(String, Revision)> {
    let (base, current) = load(root)?;
    if let Some(id) = request.get("candidate") {
        let id = id.as_str().ok_or("expected candidate hash")?;
        if base == id {
            return Ok((base, current));
        }
        let candidate: Revision = serde_json::from_slice(&stored(root, "candidates", id)?)?;
        if candidate.previous != base || candidate.design != design(root)? {
            return Err(format!(
                "stale candidate, game or design changed. current revision {base}"
            )
            .into());
        }
        Ok((id.to_owned(), candidate))
    } else {
        if request.get("revision").is_some_and(|r| r != &base) {
            return Err(format!("revision conflict, current {base}").into());
        }
        Ok((base, current))
    }
}

pub fn commit(root: &Path, request: &Value) -> Result<Value> {
    let id = required(request, "candidate")?;
    let _lock = lock(root)?;
    let (_, candidate) = select(root, request)?;
    let (base, current) = load(root)?;
    if base == id {
        return Ok(json!({"revision":id,"number":current.number,"already_applied":true}));
    }
    if candidate.previous != base || current.number.checked_add(1) != Some(candidate.number) {
        return Err("candidate base mismatch".into());
    }
    let end = validate::complete(root, &candidate.game)?;
    let history = safe_dir(root, ".rengine/history")?;
    let path = root.join("game.json");
    let previous = fs::read(&path)?;
    if hash(&previous) != base || design(root)? != candidate.design {
        return Err("revision changed during validation".into());
    }
    write(&history.join(format!("{base}.json")), &previous)?;
    let data = bytes(&candidate)?;
    if hash(&data) != id {
        return Err("candidate is not canonical".into());
    }
    write(&path, &data)?;
    Ok(
        json!({"revision":id,"previous":base,"number":candidate.number,"phase":end.phase,"tick":end.tick}),
    )
}

pub fn history(root: &Path) -> Result<Value> {
    let (mut id, mut rev) = load(root)?;
    let mut out = vec![];
    loop {
        out.push(json!({"revision":id,"number":rev.number,"title":rev.game.title,"previous":rev.previous}));
        if rev.previous.is_empty() || out.len() >= 100 {
            break;
        }
        id = rev.previous;
        rev = serde_json::from_slice(&stored(root, "history", &id)?)?;
    }
    Ok(json!(out))
}
