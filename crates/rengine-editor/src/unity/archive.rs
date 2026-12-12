//! Read only catalog metadata first. Never extract paths supplied by an archive.
use crate::Result;
use flate2::read::MultiGzDecoder;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufReader, Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

pub const MIB: u64 = 1024 * 1024;
pub const MAX_FILE: u64 = 256 * MIB;
const MAX_NESTED: u64 = 512 * MIB;
const LIMIT: usize = 200_000;
const META_LIMIT: u64 = 4 * MIB;
const TOTAL_META: u64 = 64 * MIB;

#[derive(Debug)]
enum Location {
    Loose,
    Zip(usize),
    Tar(Option<usize>, String),
}

#[derive(Debug)]
pub struct Entry {
    pub size: u64,
    pub guid: Option<String>,
    pub meta: String,
    pub yaml: String,
    location: Location,
}
#[derive(Default)]
pub struct Archive {
    pub files: BTreeMap<String, Entry>,
    pub warnings: Vec<String>,
    pub ignored: usize,
    text_bytes: u64,
    expanded: u64,
}
pub fn ext(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn clean(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 1024
        && !name.contains(['\\', ':', '#', '?'])
        && !name.contains("!/")
        && !name.chars().any(char::is_control)
        && name.split('/').all(|s| {
            !s.is_empty()
                && !s.ends_with([' ', '.'])
                && !matches!(s, "__MACOSX" | ".git" | ".rengine")
        })
}
fn is_guid(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn bounded(source: impl Read, size: u64, limit: u64) -> Result<Vec<u8>> {
    if size > limit {
        return Err("entry size exceeds limit".into());
    }
    let mut bytes = Vec::new();
    source.take(size + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size {
        return Err("entry length changed or truncated".into());
    }
    Ok(bytes)
}
type Zip = ZipArchive<BufReader<File>>;

fn open_zip(source: &Path) -> Result<Zip> {
    let zip = ZipArchive::new(BufReader::new(File::open(source)?))?;
    if zip.len() > LIMIT {
        return Err("ZIP exceeds 200,000 entries".into());
    }
    Ok(zip)
}
fn zip_data(zip: &mut Zip, n: usize, limit: u64) -> Result<Vec<u8>> {
    let file = zip.by_index(n)?;
    if !file.is_file() || file.is_symlink() || file.encrypted() {
        return Err("unsafe or encrypted ZIP member".into());
    }
    let size = file.size();
    bounded(file, size, limit)
}
fn tar_stream(
    source: impl Read,
    mut visit: impl FnMut(&str, &str, u64, &mut dyn Read) -> Result<()>,
) -> Result<u64> {
    let mut archive = tar::Archive::new(MultiGzDecoder::new(source));
    let mut scanned = 0u64;
    for (idx, item) in archive.entries()?.raw(true).enumerate() {
        let mut entry = item?;
        let size = entry.size();
        scanned = scanned.checked_add(size).ok_or("invalid tar size")?;
        if idx >= LIMIT * 5 || scanned > 8 * 1024 * MIB {
            return Err("unitypackage expansion limit exceeded".into());
        }
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path_bytes().into_owned();
        let Ok(name) = std::str::from_utf8(&path) else {
            continue;
        };
        let Some((guid, part)) = name.trim_start_matches("./").split_once('/') else {
            continue;
        };
        if is_guid(guid) && matches!(part, "asset" | "asset.meta" | "pathname") {
            visit(&guid.to_lowercase(), part, size, &mut entry)?;
        }
    }
    Ok(scanned)
}
#[derive(Default)]
struct Group {
    path: Option<String>,
    size: Option<u64>,
    meta: String,
    yaml: String,
}

impl Archive {
    fn add(&mut self, path: String, entry: Entry) -> Result<()> {
        if self.files.len() >= LIMIT {
            return Err("catalog exceeds 200,000 entries".into());
        }
        if !clean(&path.replace("!/", "/")) {
            self.ignored += 1;
            return Ok(());
        }
        if self.files.insert(path, entry).is_some() {
            return Err("ambiguous duplicate archive path".into());
        }
        Ok(())
    }
    fn tar(&mut self, data: impl Read, inner: Option<usize>, prefix: &str) -> Result<()> {
        let mut groups = BTreeMap::<String, Group>::new();
        self.expanded += tar_stream(data, |guid, part, size, reader| {
            if groups.len() > LIMIT {
                return Err("too many unitypackage entries".into());
            }
            let g = groups.entry(guid.to_owned()).or_default();
            match part {
                "pathname" => {
                    if g.path.is_some() {
                        return Err("duplicate Unity pathname".into());
                    }
                    let path = String::from_utf8(bounded(reader, size, 4096)?)?;
                    // Several older Unity exporters append a second "00" line.
                    let path = path.trim_end_matches(['\r', '\n', '\0']);
                    let path = path.strip_suffix("\n00").unwrap_or(path);
                    g.path = Some(path.trim_end_matches(['\r', '\n', '\0']).replace('\\', "/"));
                }
                "asset" => {
                    if g.size.replace(size).is_some() {
                        return Err("duplicate Unity GUID payload".into());
                    }
                    if size <= 512 * 1024 && self.text_bytes + size <= TOTAL_META {
                        let mut start = [0; 5];
                        if size >= 5 {
                            reader.read_exact(&mut start)?;
                        }
                        if &start == b"%YAML" {
                            let mut text = start.to_vec();
                            reader.read_to_end(&mut text)?;
                            self.text_bytes += size;
                            g.yaml = String::from_utf8(text).unwrap_or_default();
                        }
                    }
                }
                "asset.meta" if size <= META_LIMIT && self.text_bytes + size <= TOTAL_META => {
                    self.text_bytes += size;
                    g.meta =
                        String::from_utf8(bounded(reader, size, META_LIMIT)?).unwrap_or_default();
                }
                _ => {}
            }
            Ok(())
        })?;
        if self.expanded > 8 * 1024 * MIB {
            return Err("combined unitypackage expansion limit exceeded".into());
        }
        if groups.is_empty() {
            return Err("missing Unity GUID/pathname entries".into());
        }
        for (guid, g) in groups {
            let (Some(path), Some(size)) = (g.path, g.size) else {
                continue;
            };
            if !path.starts_with("Assets/") || !clean(&path) {
                self.ignored += 1;
                continue;
            }
            self.add(
                format!("{prefix}{path}"),
                Entry {
                    size,
                    guid: Some(guid.clone()),
                    location: Location::Tar(inner, guid),
                    yaml: g.yaml,
                    meta: g.meta,
                },
            )?;
        }
        Ok(())
    }

    fn plain(
        &mut self,
        path: String,
        size: u64,
        location: Location,
        get: impl FnOnce() -> Result<Vec<u8>>,
    ) -> Result<()> {
        let yaml = if matches!(ext(&path).as_str(), "meta" | "prefab" | "mat")
            && size <= META_LIMIT
            && self.text_bytes + size <= TOTAL_META
        {
            self.text_bytes += size;
            String::from_utf8(get()?).unwrap_or_default()
        } else {
            String::new()
        };
        self.add(
            path,
            Entry {
                size,
                location,
                yaml,
                meta: String::new(),
                guid: None,
            },
        )
    }
    fn zip(&mut self, source: &Path, inner: Option<&str>) -> Result<()> {
        let mut zip = open_zip(source)?;
        let mut budget = MAX_NESTED;
        let mut found = false;
        for i in 0..zip.len() {
            let file = zip.by_index_raw(i)?;
            if file.is_dir() {
                continue;
            }
            let path = file.name().replace('\\', "/");
            let path = path.trim_start_matches("./").to_owned();
            if !clean(&path) || file.is_symlink() || file.encrypted() {
                self.ignored += 1;
                continue;
            }
            let size = file.size();
            drop(file);
            if inner.is_some_and(|v| v != path) {
                continue;
            }
            if ext(&path) == "unitypackage" {
                found = true;
                if size > budget {
                    if inner.is_some() {
                        return Err(
                            "nested Unity package exceeds 512 MiB, select the standalone file"
                                .into(),
                        );
                    }
                    self.warnings.push(format!("nested package skipped (512 MiB budget), use --inner or select standalone file: {path}"));
                    continue;
                }
                budget -= size;
                let data = zip_data(&mut zip, i, MAX_NESTED)?;
                self.tar(Cursor::new(data), Some(i), &format!("{path}!/"))?;
            } else if inner.is_none() {
                self.plain(path, size, Location::Zip(i), || {
                    zip_data(&mut zip, i, META_LIMIT)
                })?;
            }
        }
        if inner.is_some() && !found {
            return Err("nested unitypackage not found".into());
        }
        Ok(())
    }
    fn folder(&mut self, source: &Path) -> Result<()> {
        let root = source.canonicalize()?;
        let mut pending = vec![source.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                let file = entry.path();
                let name = file
                    .strip_prefix(source)?
                    .to_string_lossy()
                    .replace('\\', "/");
                if !clean(&name)
                    || entry.file_type()?.is_symlink()
                    || !file.canonicalize()?.starts_with(&root)
                {
                    self.ignored += 1;
                    continue;
                }
                if entry.file_type()?.is_dir() {
                    pending.push(file)
                } else if entry.file_type()?.is_file() {
                    let size = entry.metadata()?.len();
                    self.plain(name, size, Location::Loose, || {
                        bounded(File::open(file)?, size, META_LIMIT)
                    })?;
                }
            }
        }
        Ok(())
    }
    pub fn open(source: &Path, inner: Option<&str>) -> Result<Self> {
        let mut index = Self::default();
        if source.is_symlink() {
            return Err("select a regular Unity package or Assets folder".into());
        }
        if !source.is_dir() && ext(&source.to_string_lossy()) == "zip" {
            index.zip(source, inner)?
        } else if inner.is_some() {
            return Err("--inner requires a ZIP".into());
        } else if source.is_dir() {
            index.folder(source)?;
        } else if ext(&source.to_string_lossy()) == "unitypackage" {
            index.tar(BufReader::new(File::open(source)?), None, "")?
        } else {
            return Err("expected .unitypackage, .zip or a Unity Assets folder".into());
        }
        let metas = index
            .files
            .keys()
            .filter(|k| k.ends_with(".meta"))
            .cloned()
            .collect::<Vec<_>>();
        for name in metas {
            let meta = index.files.remove(&name).unwrap().yaml;
            if let Some(item) = index.files.get_mut(name.trim_end_matches(".meta")) {
                item.guid = meta
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("guid:")
                            .map(str::trim)
                            .filter(|s| is_guid(s))
                    })
                    .map(str::to_lowercase);
                item.meta = meta;
            }
        }
        if index.text_bytes > TOTAL_META - META_LIMIT {
            index
                .warnings
                .push("Some Unity metadata may be omitted by the 64 MiB budget.".into())
        }
        Ok(index)
    }

    /// The second pass keeps only selected resources. Reading an archive never
    /// creates a path based on one of its entries.
    pub fn read(&self, source: &Path, paths: &BTreeSet<&str>) -> Result<BTreeMap<String, Vec<u8>>> {
        let mut out = BTreeMap::new();
        let mut packages = BTreeMap::<Option<usize>, BTreeMap<&str, &str>>::new();
        let mut zip = if source.is_file() && ext(&source.to_string_lossy()) == "zip" {
            Some(open_zip(source)?)
        } else {
            None
        };
        let total = paths
            .iter()
            .try_fold(0u64, |total, k| total.checked_add(self.files[*k].size))
            .ok_or("batch size overflow")?;
        if total > 512 * MIB {
            return Err(
                "selection exceeds 512 MiB. use --limit or --path to import smaller batches".into(),
            );
        }
        for &path in paths {
            let e = &self.files[path];
            match &e.location {
                Location::Loose => {
                    let file = source.join(path);
                    if file.is_symlink()
                        || !file.canonicalize()?.starts_with(source.canonicalize()?)
                    {
                        return Err("source changed during import".into());
                    }
                    out.insert(
                        path.to_string(),
                        bounded(File::open(file)?, e.size, MAX_FILE)?,
                    );
                }
                Location::Zip(i) => {
                    let zip = zip.as_mut().ok_or("ZIP source changed")?;
                    let item = zip.by_index_raw(*i)?;
                    if item.name().replace('\\', "/").trim_start_matches("./") != path
                        || item.size() != e.size
                    {
                        return Err("ZIP member changed".into());
                    }
                    drop(item);
                    out.insert(path.to_string(), zip_data(zip, *i, MAX_FILE)?);
                }
                Location::Tar(group, guid) => {
                    packages.entry(*group).or_default().insert(guid, path);
                }
            }
        }
        for (inner, mut need) in packages {
            let data: Box<dyn Read> = if let Some(i) = inner {
                Box::new(Cursor::new(zip_data(
                    zip.as_mut().ok_or("missing ZIP")?,
                    i,
                    MAX_NESTED,
                )?))
            } else {
                Box::new(BufReader::new(File::open(source)?))
            };
            tar_stream(data, |key, part, size, reader| {
                if part == "asset"
                    && let Some(path) = need.remove(key)
                {
                    if self.files[path].size != size {
                        return Err("Unity source size changed during import".into());
                    }
                    out.insert(path.into(), bounded(reader, size, MAX_FILE)?);
                }
                Ok(())
            })?;
            if !need.is_empty() {
                return Err("missing selected Unity asset".into());
            }
        }
        Ok(out)
    }
}
