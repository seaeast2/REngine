//! Local, data-only Unity importer. The archive is not a project or a plugin.
mod archive;
mod audio;
mod fbx;
mod materials;
mod sprites;
#[cfg(test)]
mod tests;

use crate::{
    Result, assets,
    model::{Asset, Game},
    project,
};
use archive::{Archive, MAX_FILE, MIB, ext};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

fn kind(name: &str) -> &'static str {
    match ext(name).as_str() {
        "jpg" | "jpeg" | "png" => "image",
        "wav" | "ogg" | "mp3" => "audio",
        "ttf" | "otf" => "font",
        "fbx" | "glb" => "model",
        "prefab" => "prefab",
        "mat" => "material",
        "unity" => "scene",
        "cs" | "dll" | "exe" => "code",
        "shader" | "shadergraph" => "shader",
        _ => "other",
    }
}
struct Item<'a> {
    name: String,
    path: &'a str,
    kind: &'static str,
    supported: bool,
    slice: Option<sprites::Slice>,
    texture: Option<&'a str>,
    pivot: &'a str,
}
fn scope(path: &str) -> &str {
    path.split_once("!/").map_or("", |p| p.0)
}
fn textures(arc: &Archive) -> BTreeMap<&str, &str> {
    let mut paths = BTreeMap::new();
    let mut links = BTreeMap::<_, BTreeSet<_>>::new();
    let mut base = BTreeMap::new();
    for (path, entry) in &arc.files {
        let prefix = scope(path);
        if let Some(guid) = &entry.guid {
            paths
                .entry((prefix, guid.clone()))
                .and_modify(|p| *p = None)
                .or_insert(Some(path.as_str()));
            if ext(path) == "mat"
                && let Some(tex) = materials::texture(&entry.yaml)
            {
                base.insert((prefix, guid.clone()), tex);
            }
        }
        if ext(path) == "prefab" {
            for (model, mat) in materials::models(&entry.yaml) {
                links.entry((prefix, model)).or_default().insert(mat);
            }
        }
    }
    let mut result = BTreeMap::new();
    for (key, refs) in links {
        if refs.len() == 1
            && let Some(Some(mesh)) = paths.get(&key)
            && let Some(tex) = base.get(&(key.0, refs.into_iter().next().unwrap()))
            && let Some(Some(image)) = paths.get(&(key.0, tex.clone()))
            && kind(image) == "image"
            && ext(mesh) == "fbx"
            && arc.files[*image].size <= 32 * MIB
        {
            result.insert(*mesh, *image);
        }
    }
    result
}

fn options(args: &Value) -> Result<(usize, usize)> {
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let limit = args["limit"].as_u64().unwrap_or(100);
    if !(1..=500).contains(&limit) {
        return Err("limit must be 1..500".into());
    }
    Ok((offset, limit as usize))
}
fn matches(args: &Value, name: &str, k: &str) -> bool {
    args.get("path").is_none_or(|p| p == name)
        && args.get("kind").is_none_or(|v| v == k)
        && args["search"]
            .as_str()
            .is_none_or(|v| name.to_lowercase().contains(&v.to_lowercase()))
}
fn process(source: &Path, root: Option<&Path>, args: &Value) -> Result<Value> {
    let (offset, limit) = options(args)?;
    let mut hasher = blake3::Hasher::new();
    // Keep one read-only handle open while mapping indices and fetching data.
    // On Windows the share mask prevents replacement during the two passes.
    let guard = if source.is_file() {
        let mut opts = fs::File::options();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.share_mode(1);
        }
        let mut file = opts.open(source)?;
        if root.is_none() || args.get("fingerprint").is_some() {
            hasher.update_reader(&mut file)?;
        }
        Some(file)
    } else {
        None
    };
    let arc = Archive::open(source, args["inner"].as_str())?;
    for (path, e) in &arc.files {
        hasher
            .update(path.as_bytes())
            .update(&[0])
            .update(&e.size.to_le_bytes());
        if guard.is_none() {
            hasher.update(e.meta.as_bytes());
        }
    }
    let fingerprint = hasher.finalize().to_hex().to_string();
    if args.get("fingerprint").is_some_and(|id| id != &fingerprint) {
        return Err("archive changed since listing. reload the package".into());
    }
    let atlas = textures(&arc);
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut warnings = arc.warnings.clone();
    let mut available = 0;
    let mut total = 0;
    let mut matched = 0;
    let only_supported = root.is_some() || args["supported"] == true;
    let mut page = Vec::new();
    let mut select = |item| {
        let item: Item<'_> = item;
        if matches(args, &item.name, item.kind) {
            total += 1;
            *counts.entry(item.kind).or_default() += 1;
            if item.supported {
                available += 1;
            }
            if item.supported || !only_supported {
                if matched >= offset && page.len() < limit {
                    page.push(item)
                }
                matched += 1;
            }
        }
    };
    let explicit = args["texture"].as_str();
    let pivot = args["pivot"].as_str().unwrap_or("fit");
    if !matches!(pivot, "fit" | "source" | "center" | "ground") {
        return Err("pivot must be fit, center, ground or source".into());
    }
    if let Some(t) = explicit
        && t != "none"
        && (kind(t) != "image" || !arc.files.contains_key(t))
    {
        return Err("--texture needs an exact image path from unity list, or none".into());
    }
    let mut slices = 0;
    for (path, entry) in &arc.files {
        let k = kind(path);
        let supported = matches!(k, "image" | "audio" | "font" | "model")
            && entry.size > 0
            && entry.size <= MAX_FILE
            && (ext(path) != "fbx" || entry.size <= 128 * MIB);
        let texture = if ext(path) == "fbx" {
            match explicit {
                Some("none") => None,
                Some(t) => Some(t),
                None => atlas.get(path.as_str()).copied(),
            }
        } else {
            None
        };
        select(Item {
            name: path.clone(),
            path,
            kind: k,
            supported,
            slice: None,
            texture,
            pivot,
        });
        if k == "image" && supported && !entry.meta.is_empty() {
            match sprites::slices(&entry.meta) {
                Ok(rects) => {
                    for (index, slice) in rects.into_iter().enumerate() {
                        slices += 1;
                        if slices > 200_000 {
                            return Err("too many sprite rectangles".into());
                        }
                        select(Item {
                            name: format!("{path}#{}-{}", index, slice.name),
                            path,
                            kind: "sprite",
                            supported: true,
                            slice: Some(slice),
                            texture: None,
                            pivot,
                        });
                    }
                }
                Err(e) => {
                    if warnings.len() < 100 {
                        warnings.push(format!("sprite metadata {path}: {e}"))
                    }
                }
            }
        }
    }
    let next = offset.saturating_add(page.len());
    if let Some(root) = root {
        if page.is_empty() {
            return Err(
                "no compatible resources for this selection. check unity list --supported".into(),
            );
        }
        let mut report = import(source, root, &arc, &page, args)?;
        report["available"] = json!(available);
        report["warnings"] = json!(warnings);
        report["next_offset"] = json!((next < matched).then_some(next));
        Ok(report)
    } else {
        let items=page.iter().map(|item|{
            let entry=&arc.files[item.path];
            json!({"path":item.name,"kind":item.kind,"supported":item.supported,"bytes":entry.size,
                "guid":entry.guid,"texture":item.texture,"rect":item.slice.as_ref().map(|s|[s.x,s.y,s.width,s.height])})
        }).collect::<Vec<_>>();
        Ok(
            json!({"total":total,"supported":available,"counts":counts,"items":items,"fingerprint":fingerprint,
            "next_offset":(next<matched).then_some(next),"ignored":arc.ignored,"warnings":warnings}),
        )
    }
}

fn slug(raw: &str) -> String {
    let value = raw
        .chars()
        .take(50)
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>();
    let s = value.trim_matches('_');
    if s.is_empty() {
        "asset".into()
    } else {
        s.chars().take(30).collect()
    }
}

fn convert(item: &Item, raw: &BTreeMap<String, Vec<u8>>) -> Result<(String, Vec<u8>)> {
    let bytes = &raw[item.path];
    if let Some(slice) = &item.slice {
        return Ok(("png".into(), sprites::crop(bytes, slice)?));
    }
    match ext(item.path).as_str() {
        "mp3" => Ok(("wav".into(), audio::wav(bytes)?)),
        "fbx" => {
            let texture = item.texture.map(|p| {
                (
                    raw[p].as_slice(),
                    if ext(p) == "png" {
                        "image/png"
                    } else {
                        "image/jpeg"
                    },
                )
            });
            Ok(("glb".into(), fbx::convert(bytes, texture, item.pivot)?))
        }
        x => Ok((x.to_string(), bytes.clone())),
    }
}

fn prepare(
    pack: &str,
    arc: &Archive,
    item: &Item,
    raw: &BTreeMap<String, Vec<u8>>,
    license: &str,
    remaining: &mut u64,
) -> Result<(Asset, Vec<u8>)> {
    let (extension, data) = convert(item, raw)?;
    if data.len() as u64 > *remaining || data.len() as u64 > MAX_FILE {
        return Err("import output size limit exceeded".into());
    }
    *remaining -= data.len() as u64;
    let stem = Path::new(item.path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    let id = format!(
        "u-{}-{}",
        slug(item.slice.as_ref().map_or(stem, |s| s.name.as_str())),
        &crate::hash(format!("{pack}\n{}", item.name).as_bytes())[..16]
    );
    let digest = crate::hash(&data);
    let name = format!("{id}-{}.{}", &digest[..16], extension);
    let path = format!("assets/unity/{name}");
    let mut tags = vec!["unity".to_string(), pack.to_string(), item.name.clone()];
    if let Some(guid) = &arc.files[item.path].guid {
        tags.push(format!("guid:{guid}"))
    }
    if ext(item.path) == "fbx" {
        tags.push("static-mesh".into());
        tags.push(format!("pivot:{}", item.pivot));
        if let Some(tex) = item.texture {
            tags.push(format!("texture:{tex}"));
        }
    }
    if item.slice.is_some() {
        tags.push("sprite".into())
    }
    // Validate bytes before they reach the project's active catalog.
    assets::inspect_bytes(&data, &extension)?;
    let asset = Asset {
        id,
        path,
        tags,
        license: license.into(),
        hash: digest,
        ..Default::default()
    };
    Ok((asset, data))
}

// Roll back only files this operation created. Hash-named historical versions
// must remain available for revert_changes.
#[derive(Default)]
struct PendingFiles(Vec<PathBuf>);
impl PendingFiles {
    fn store(&mut self, root: &Path, asset: &Asset, data: &[u8]) -> Result<()> {
        project::safe_dir(root, "assets/unity")?;
        let file = root.join(&asset.path);
        if !file.try_exists()? {
            let mut output = fs::File::create_new(&file)?;
            self.0.push(file);
            output.write_all(data)?;
            output.sync_all()?;
        }
        assets::verify(root, asset)
    }
}
impl Drop for PendingFiles {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

fn import(source: &Path, root: &Path, arc: &Archive, page: &[Item], args: &Value) -> Result<Value> {
    let existing = root.join("game.json").try_exists()?;
    let stage = args["stage"] == true;
    let current = if existing {
        Some(project::load(root)?)
    } else {
        None
    };
    if let Some(base) = args.get("base_revision")
        && current.as_ref().is_none_or(|(rev, _)| base != rev)
    {
        return Err("revision conflict before Unity import".into());
    }
    if existing && stage {
        return Err("--stage is for preparing assets before create".into());
    }
    let name = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("expected package or folder name")?;
    let license = args["license"]
        .as_str()
        .unwrap_or("user supplied; terms unverified");
    let paths = page
        .iter()
        .flat_map(|item| std::iter::once(item.path).chain(item.texture))
        .collect::<BTreeSet<_>>();
    let raw = arc.read(source, &paths)?;
    fs::create_dir_all(root)?;
    let lock_path = project::safe_dir(root, ".rengine")?.join("unity-import.lock");
    if lock_path.is_symlink() {
        return Err("invalid import lock".into());
    }
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(lock_path)?;
    lock.try_lock()
        .map_err(|_| "another Unity import is running")?;
    if root.join("game.json").try_exists()? != existing
        || (existing && project::load(root)?.0 != current.as_ref().unwrap().0)
    {
        return Err("project changed during Unity import".into());
    }
    let mut pending = PendingFiles::default();
    let mut operations = Vec::new();
    let mut outcomes = Vec::new();
    let mut remaining = 512 * MIB;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    for item in page {
        let result = prepare(name, arc, item, &raw, license, &mut remaining);
        match result {
            Ok((asset, data)) => {
                let old = current
                    .as_ref()
                    .and_then(|(_, rev)| rev.game.assets.iter().find(|a| a.id == asset.id));
                let state = if old.is_some_and(|a| {
                    a.hash == asset.hash && a.tags == asset.tags && a.license == asset.license
                }) {
                    pending.store(root, &asset, &data)?;
                    skipped += 1;
                    "unchanged"
                } else if old.is_some() && args["replace"] != true {
                    failed += 1;
                    "conflict: changed resource; use --replace to explicitly update this ID"
                } else {
                    pending.store(root, &asset, &data)?;
                    operations.push(json!({"op":"import_asset","value":{"id":asset.id,"path":asset.path,"tags":asset.tags,"license":asset.license}}));
                    if stage { "staged" } else { "imported" }
                };
                outcomes.push(json!({"source":item.name,"id":asset.id,"kind":item.kind,"texture":item.texture,"path":asset.path,"hash":asset.hash,"status":state}));
            }
            Err(err) => {
                failed += 1;
                outcomes
                    .push(json!({"source":item.name,"status":"failed","error":err.to_string()}));
            }
        }
    }
    if failed == page.len() {
        return Err(format!("no assets imported. {}", outcomes[0]).into());
    }
    let mut revision = None;
    if !stage && !operations.is_empty() {
        if let Some((base, _)) = current {
            let plan = project::plan(root, &json!({"base_revision":base,"operations":operations}))?;
            if plan["valid"] != true {
                return Err(
                    format!("Unity import failed validation {}", plan["diagnostics"]).into(),
                );
            }
            revision = Some(project::commit(root, &plan)?["revision"].clone());
        } else {
            let game = sample(root, &operations)?;
            revision = Some(json!(project::init(root, game)?));
        }
    } else if let Some((base, _)) = current {
        revision = Some(json!(base))
    }
    pending.0.clear();
    Ok(
        json!({"project":std::path::absolute(root)?,"package":name,"revision":revision,"new_project":!existing&&!stage,
        "imported":operations.len(),"failed":failed,"skipped":skipped,"stage":stage,"items":outcomes}),
    )
}

// A first import into an empty directory creates a runnable sample. Never
// replace existing level content or bindings when adding to a real project.
fn sample(root: &Path, ops: &[Value]) -> Result<Game> {
    let spatial = ops.iter().any(|op| {
        op["value"]["path"]
            .as_str()
            .is_some_and(|s| ext(s) == "glb")
    });
    let mut game = crate::template::create(if spatial { "first_person" } else { "topdown" }, 3)?;
    game.title = "Unity Asset Preview".into();
    game = crate::edit::apply(root, &game, &json!(ops))?;
    let mut displays = game
        .assets
        .iter()
        .filter(|a| a.kind == if spatial { "model" } else { "image" });
    for a in &mut game.actors {
        if a.kind == "goal"
            && let Some(asset) = displays.next()
        {
            a.asset = asset.id.clone();
            a.color = "#ffffff".into();
            a.shape = "box".into();
            a.rig.clear();
            a.clip.clear();
            a.prefab.clear();
        }
    }
    if let Some(sound) = game.assets.iter().find(|a| a.kind == "audio") {
        game.rules.push(crate::sim::Rule {
            on: "goal".into(),
            actions: vec![crate::sim::Action::Sound {
                id: sound.id.clone(),
            }],
            ..Default::default()
        });
    }
    crate::validate::complete(root, &game)?;
    Ok(game)
}

fn packages(root: &Path, args: &Value) -> Result<Value> {
    let (offset, limit) = options(args)?;
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let canonical = root.canonicalize()?;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_symlink() || !path.canonicalize()?.starts_with(&canonical) {
                continue;
            }
            if entry.file_type()?.is_dir() {
                stack.push(path);
                continue;
            }
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            let k = ext(&name);
            if matches!(k.as_str(), "unitypackage" | "zip") && matches(args, &name, &k) {
                found.push((name, entry.metadata()?.len(), k));
            }
        }
    }
    found.sort();
    let end = offset.saturating_add(limit);
    let total = found.len();
    let items = found
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(name, bytes, kind)| json!({"package":name,"bytes":bytes,"kind":kind}))
        .collect::<Vec<_>>();
    Ok(json!({"total":total,"items":items,"next_offset":(end<total).then_some(end)}))
}

pub fn cli(args: &[String]) -> Result<Value> {
    if let [op, source, output, spec] = args
        && op == "slice"
    {
        return sprites::export(Path::new(source), Path::new(output), Path::new(spec));
    }
    let usage = "unity scan <warehouse> | list <source> | import <source> <project> [--kind ...] [--search ...] [--path ...] [--limit 1..500] [--offset N]";
    let mut it = args.iter();
    let command = it.next().ok_or(usage)?.as_str();
    let source = Path::new(it.next().ok_or(usage)?);
    let root = if command == "import" {
        Some(Path::new(it.next().ok_or(usage)?))
    } else {
        None
    };
    let mut request = json!({});
    while let Some(flag) = it.next() {
        let k = flag.strip_prefix("--").ok_or(usage)?;
        request[k] = match k {
            "stage" | "replace" if root.is_some() => json!(true),
            "supported" if command == "list" => json!(true),
            "offset" | "limit" => json!(it.next().ok_or(usage)?.parse::<usize>()?),
            "kind" | "search" | "path" | "inner" | "texture" | "license" | "fingerprint"
            | "pivot" => {
                json!(it.next().ok_or(usage)?)
            }
            _ => return Err(format!("unknown flag {flag}").into()),
        }
    }
    match command {
        "scan" => packages(source, &request),
        "list" | "import" => process(source, root, &request),
        _ => Err(usage.into()),
    }
}

/// External reads are opt-in for MCP. The caller can select a relative package
/// but cannot replace the library root configured by the owner of the server.
pub fn call(root: &Path, tool: &str, args: &Value) -> Result<Value> {
    let warehouse = PathBuf::from(
        std::env::var_os("RENGINE_UNITY_WAREHOUSE")
            .filter(|s| !s.is_empty())
            .ok_or("set RENGINE_UNITY_WAREHOUSE for this MCP server")?,
    );
    in_warehouse(&warehouse, root, tool, args)
}

fn in_warehouse(warehouse: &Path, root: &Path, tool: &str, args: &Value) -> Result<Value> {
    if tool == "unity_packages" {
        return packages(warehouse, args);
    }
    let package = crate::required(args, "package")?;
    if package.contains(['\\', ':'])
        || !matches!(ext(package).as_str(), "unitypackage" | "zip")
        || Path::new(package)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("expected a relative package path using /".into());
    }
    let source = warehouse.join(package);
    if !source.is_file()
        || source.is_symlink()
        || !source
            .canonicalize()?
            .starts_with(warehouse.canonicalize()?)
    {
        return Err("package must be inside the configured Warehouse".into());
    }
    let dest = if tool == "unity_import" {
        crate::required(args, "base_revision")?;
        Some(root)
    } else {
        None
    };
    process(&source, dest, args)
}
