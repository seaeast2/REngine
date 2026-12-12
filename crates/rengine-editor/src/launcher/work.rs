use super::Action;
use crate::{design, project};
use serde_json::Value;
use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::{self, JoinHandle},
    time::Instant,
};

pub(super) struct Project {
    pub root: PathBuf,
    pub title: String,
    pub stats: String,
    pub unmet: Vec<String>,
}

impl Project {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        let (_, revision) = project::load(&root).map_err(|e| e.to_string())?;
        let g = revision.game;
        let stats = format!(
            "{}   /   {} actors   /   {} rules   /   v{}",
            g.mode,
            g.actors.len(),
            g.rules.len(),
            revision.number
        );
        let plan = root.join(".rengine/plan.json");
        let unmet = if plan.is_file() && !plan.is_symlink() && !root.join(".rengine").is_symlink() {
            fs::read(plan)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .map(|report| unmet_items(&report))
                .unwrap_or_default()
        } else {
            vec![]
        };
        Ok(Self {
            root,
            title: g.title,
            stats,
            unmet,
        })
    }
}

pub fn unmet_items(report: &Value) -> Vec<String> {
    report["plan"]["unmet"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

pub(super) fn project_directory(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        Some(path.to_owned())
    } else if path
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case("game.json")
    {
        path.parent().map(Path::to_owned)
    } else {
        None
    }
}

// Reserve atomically so a second launcher cannot pick the same directory.
pub(super) fn reserve(source: &Path) -> Result<PathBuf, String> {
    for suffix in 1..=10000 {
        let ext = if suffix == 1 {
            "rengine".to_owned()
        } else {
            format!("{suffix}.rengine")
        };
        let root = source.with_extension(ext);
        match fs::create_dir(&root) {
            Ok(()) => return Ok(root),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}  {e}", root.display())),
        }
    }
    Err("No unused adjacent project directory available".into())
}

pub(super) struct Job {
    pub action: Action,
    pub root: PathBuf,
    pub since: Instant,
    pub offline: bool,
    pub task: JoinHandle<Result<Value, String>>,
}

impl Job {
    fn command(action: Action) -> Result<Command, String> {
        let exe = env::current_exe().map_err(|e| e.to_string())?;
        let mut cmd = Command::new(exe);
        cmd.arg(action.command()).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // Suppress child console. Bevy creates its own window.
        }
        Ok(cmd)
    }

    pub fn archive(
        action: Action,
        path: &Path,
        project: Option<&Project>,
        fingerprint: &str,
    ) -> Result<Self, String> {
        let mut cmd = Self::command(action)?;
        let root = match action {
            Action::List { offset, supported } => {
                cmd.arg("list").arg(path).args(["--limit", "12"]);
                if supported {
                    cmd.arg("--supported");
                }
                if offset != 0 {
                    cmd.arg("--offset").arg(offset.to_string());
                }
                path.to_path_buf()
            }
            Action::Import { offset, limit } => {
                if fingerprint.is_empty() {
                    return Err("Missing archive fingerprint. Preview the package again.".into());
                }
                // Only the confirmation action can reserve a new directory.
                let root = match project {
                    Some(p) => p.root.clone(),
                    None => reserve(path)?,
                };
                cmd.arg("import")
                    .arg(path)
                    .arg(&root)
                    .arg("--fingerprint")
                    .arg(fingerprint)
                    .arg("--limit")
                    .arg(limit.to_string());
                if offset != 0 {
                    cmd.arg("--offset").arg(offset.to_string());
                }
                root
            }
            _ => return Err("Expected an archive command".into()),
        };
        Self::spawn(action, root, true, cmd)
    }

    pub fn start(action: Action, path: PathBuf) -> Result<Self, String> {
        let mut cmd = Self::command(action)?;
        let mut offline = false;
        let root = if action == Action::Create {
            let source = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let source = source.trim_start_matches('\u{feff}');
            if source.trim().is_empty() {
                return Err("Empty Markdown document".into());
            }
            offline = design::embedded(source)
                .map_err(|e| e.to_string())?
                .is_some();
            cmd.arg(&path);
            reserve(&path)?
        } else {
            path
        };
        cmd.arg(&root);
        if action == Action::AutoPlay {
            cmd.args(["--runs", "1000"]);
        }
        if offline {
            cmd.arg("--offline");
        }
        Self::spawn(action, root, offline, cmd)
    }

    fn spawn(
        action: Action,
        root: PathBuf,
        offline: bool,
        mut cmd: Command,
    ) -> Result<Self, String> {
        let task = thread::Builder::new()
            .name("editor-command".into())
            .spawn(move || {
                let output = cmd.output().map_err(|e| e.to_string())?;
                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    let diagnostic = stderr
                        .lines()
                        .rev()
                        .find_map(|line| {
                            serde_json::from_str::<Value>(line)
                                .ok()
                                .and_then(|v| v["error"].as_str().map(str::to_owned))
                        })
                        .unwrap_or_else(|| format!("{}   {}", output.status, stderr.trim()));
                    return Err(diagnostic);
                }
                if matches!(action, Action::Play | Action::Review) {
                    return Ok(Value::Null);
                }
                serde_json::from_slice(&output.stdout)
                    .map_err(|e| format!("Invalid command result: {e}"))
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            action,
            root,
            since: Instant::now(),
            task,
            offline,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserve_never_reuses_an_existing_output() {
        let dir = env::temp_dir().join(format!(
            "rengine-drop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let doc = dir.join("My plan.md");
        let first = reserve(&doc).unwrap();
        let second = reserve(&doc).unwrap();
        assert_eq!(first, dir.join("My plan.rengine"));
        assert_eq!(second, dir.join("My plan.2.rengine"));
        assert_eq!(
            project_directory(&first.join("game.json")),
            Some(first.clone())
        );
        fs::remove_dir(second).unwrap();
        fs::remove_dir(first).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
