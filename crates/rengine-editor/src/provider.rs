//! Local, role-specific CLI settings. A project can supply game data, never a
//! program path, command-line arguments or credentials.
use crate::{Result, project};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

mod process;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Codex,
    Claude,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Hybrid,
    State,
    Vision,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hybrid => "Hybrid",
            Self::State => "State",
            Self::Vision => "Vision",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub create: Provider,
    pub test: Provider,
    pub repair: Provider,
    pub verify: Provider,
    pub rounds: u32,
    pub runs: u32,
    pub target: u32,
    pub apply: bool,
    pub mode: Mode,
    pub live: bool,
    pub turns: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            create: Provider::Codex,
            test: Provider::Codex,
            repair: Provider::Codex,
            verify: Provider::Codex,
            rounds: 3,
            runs: 1000,
            target: 90,
            apply: false,
            mode: Mode::Hybrid,
            live: false,
            turns: 12,
        }
    }
}

fn directory(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn config_path() -> Result<PathBuf> {
    if let Some(file) = env::var_os("RENGINE_AI_CONFIG") {
        if file.is_empty() {
            return Err("RENGINE_AI_CONFIG must name a settings file".into());
        }
        return Ok(std::path::absolute(file)?);
    }
    #[cfg(windows)]
    let root = directory("APPDATA")
        .or_else(|| directory("LOCALAPPDATA"))
        .or_else(|| directory("USERPROFILE").map(|d| d.join("AppData/Roaming")));
    #[cfg(not(windows))]
    let root =
        directory("XDG_CONFIG_HOME").or_else(|| directory("HOME").map(|d| d.join(".config")));
    Ok(root
        .ok_or("Cannot locate user settings. Set RENGINE_AI_CONFIG.")?
        .join("REngine/ai.json"))
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        for (key, value, min, max) in [
            ("rounds", self.rounds, 1, 10),
            ("runs", self.runs, 12, 10_000),
            ("target", self.target, 1, 100),
            ("turns", self.turns, 1, 60),
        ] {
            if !(min..=max).contains(&value) {
                return Err(format!("AI {key} must be in {min}..={max}").into());
            }
        }
        Ok(())
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&config_path()?)
    }

    fn load_from(path: &Path) -> Result<Self> {
        let file = match fs::File::open(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            opened => opened?,
        };
        let mut data = Vec::new();
        file.take(65_537).read_to_end(&mut data)?;
        if data.len() > 65_536 {
            return Err("AI settings exceed 64 KiB".into());
        }
        let settings: Self =
            serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
                .map_err(|e| format!("Invalid AI settings in {} ({e})", path.display()))?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&config_path()?)
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        self.validate()?;
        fs::create_dir_all(path.parent().ok_or("Missing AI settings directory")?)?;
        project::write(path, &serde_json::to_vec_pretty(self)?)
    }
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude",
        }
    }

    fn variable(self) -> &'static str {
        match self {
            Self::Codex => "RENGINE_CODEX",
            Self::Claude => "RENGINE_CLAUDE",
        }
    }

    pub fn available(self) -> bool {
        self.executable().is_some()
    }

    pub fn ask(
        self,
        prompt: &str,
        frames: &[PathBuf],
        cancel: &dyn Fn() -> bool,
    ) -> Result<String> {
        process::ask(self, prompt, frames, cancel)
    }

    fn executable(self) -> Option<PathBuf> {
        // An explicit override is authoritative. Never silently use a different
        // installation when a selected binary was removed.
        if let Some(file) = env::var_os(self.variable()) {
            let path = PathBuf::from(file);
            if path.components().count() == 1 && path.file_name().is_some() {
                return search_path(&path);
            }
            return native(std::path::absolute(path).ok()?);
        }
        let name = match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        };
        if let Some(path) = search_path(Path::new(name)) {
            return Some(path);
        }
        #[cfg(windows)]
        {
            if let Some(home) = directory("USERPROFILE")
                && let Some(path) = native(home.join(".local/bin").join(name))
            {
                return Some(path);
            }
            if let Some(app) = directory("APPDATA") {
                let packages = app.join("npm/node_modules");
                for arch in ["x64", "arm64"] {
                    let target = if arch == "arm64" { "aarch64" } else { "x86_64" };
                    let relative = match self {
                        Self::Codex => format!(
                            "@openai/codex/node_modules/@openai/codex-win32-{arch}/vendor/{target}-pc-windows-msvc/bin/codex.exe"
                        ),
                        Self::Claude => format!(
                            "@anthropic-ai/claude-code/node_modules/@anthropic-ai/claude-code-win32-{arch}/claude.exe"
                        ),
                    };
                    if let Some(path) = native(packages.join(relative)) {
                        return Some(path);
                    }
                }
            }
            if self == Self::Codex
                && let Some(app) = directory("LOCALAPPDATA")
            {
                let bin = app.join("OpenAI/Codex/bin");
                if let Some(path) = native(bin.join("codex.exe")) {
                    return Some(path);
                }
                return fs::read_dir(bin)
                    .ok()?
                    .flatten()
                    .filter_map(|d| native(d.path().join("codex.exe")))
                    .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
            }
        }
        #[cfg(not(windows))]
        if let Some(home) = directory("HOME") {
            return native(home.join(".local/bin").join(name));
        }
        None
    }
}

// Ignore empty and relative PATH entries. Resolve a real binary before setting
// the child's isolated working directory, including on Windows.
fn search_path(name: &Path) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .find_map(|dir| native(dir.join(name)))
}

fn native(path: PathBuf) -> Option<PathBuf> {
    #[cfg(windows)]
    let path = {
        let path = if path.extension().is_none() {
            path.with_extension("exe")
        } else {
            path
        };
        if !path.extension()?.to_str()?.eq_ignore_ascii_case("exe") {
            return None;
        }
        path
    };
    if !path.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.metadata().ok()?.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_settings_are_typed_and_roles_are_independent() {
        let temp = process::Scratch::new().unwrap();
        let path = temp.0.join("ai.json");
        let default = Settings::load_from(&path).unwrap();
        assert_eq!(default, Settings::default());
        let settings = Settings {
            test: Provider::Claude,
            verify: Provider::Claude,
            ..default
        };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), settings);
        let swapped = Settings {
            create: Provider::Claude,
            repair: Provider::Claude,
            ..default
        };
        swapped.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), swapped);
        fs::write(&path, br#"{"create":"claude","executable":"untrusted"}"#).unwrap();
        assert!(Settings::load_from(&path).is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn older_settings_keep_live_agents_opt_in() {
        let old: Settings = serde_json::from_str(r#"{"verify":"claude","runs":360}"#).unwrap();
        assert_eq!(old.verify, Provider::Claude);
        assert_eq!((old.live, old.mode, old.turns), (false, Mode::Hybrid, 12));
        for mode in [Mode::Hybrid, Mode::State, Mode::Vision] {
            let text = mode.label().to_ascii_lowercase();
            let cfg: Settings =
                serde_json::from_value(serde_json::json!({"live":true,"mode":text,"turns":60}))
                    .unwrap();
            assert!(cfg.live && cfg.validate().is_ok());
            assert_eq!(cfg.mode, mode);
            assert_eq!(serde_json::to_value(cfg).unwrap()["mode"], text);
        }
        assert!(serde_json::from_str::<Settings>(r#"{"mode":"screen"}"#).is_err());
    }

    #[test]
    fn settings_limits_and_provider_names() {
        for raw in [
            r#"{"turns":0}"#,
            r#"{"turns":61}"#,
            r#"{"rounds":0}"#,
            r#"{"rounds":11}"#,
            r#"{"runs":11}"#,
            r#"{"runs":10001}"#,
            r#"{"target":0}"#,
            r#"{"target":101}"#,
        ] {
            assert!(
                serde_json::from_str::<Settings>(raw)
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
        assert!(serde_json::from_str::<Settings>(r#"{"create":"shell"}"#).is_err());
        assert_eq!(
            serde_json::to_string(&Provider::Claude).unwrap(),
            r#""claude""#
        );
    }
}
