//! Only expose the report from this launcher's completed AutoPlay job.
//! Opening a project never follows HTML paths found in user-authored files.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) struct Report {
    root: PathBuf,
    run: String,
    digest: blake3::Hash,
}

fn path_and_digest(root: &Path, run: &str) -> crate::Result<(PathBuf, blake3::Hash)> {
    if run.is_empty()
        || run.len() > 128
        || !run
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err("Invalid AutoPlay run id".into());
    }
    let mut path = std::path::absolute(root)?;
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return Err("Expected a local project folder".into());
        }
    }
    let mut expected = path.canonicalize()?;
    for component in [".rengine", "autoplay", run, "report.html"] {
        path.push(component);
        expected.push(component);
        let meta = fs::symlink_metadata(&path)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err("Refusing a linked AutoPlay report".into());
            }
        }
        if meta.is_symlink()
            || (component == "report.html" && !meta.is_file())
            || (component != "report.html" && !meta.is_dir())
            || path.canonicalize()? != expected
        {
            return Err("Unsafe AutoPlay report path".into());
        }
    }
    let mut file = fs::File::open(&path)?;
    let mut digest = blake3::Hasher::new();
    std::io::copy(&mut file, &mut digest)?;
    Ok((path, digest.finalize()))
}

impl Report {
    pub fn verified(root: &Path, data: &Value) -> Result<Self, String> {
        let run = data["run_id"].as_str().ok_or("Missing AutoPlay run id")?;
        let (path, digest) = path_and_digest(root, run).map_err(|e| e.to_string())?;
        if data["report"].as_str().map(Path::new) != Some(path.as_path()) {
            return Err("Unexpected AutoPlay report path".into());
        }
        Ok(Self {
            root: root.to_path_buf(),
            run: run.to_owned(),
            digest,
        })
    }

    fn checked_path(&self) -> Result<PathBuf, String> {
        let (path, digest) = path_and_digest(&self.root, &self.run).map_err(|e| e.to_string())?;
        if digest != self.digest {
            return Err("AutoPlay report changed. Run the test again.".into());
        }
        Ok(path)
    }

    pub fn open(&self) -> Result<(), String> {
        let path = self.checked_path()?;
        #[cfg(windows)]
        let program = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|root| root.is_absolute())
            .ok_or("Missing Windows directory")?
            .join("explorer.exe");
        #[cfg(target_os = "macos")]
        let program = "/usr/bin/open";
        #[cfg(not(any(windows, target_os = "macos")))]
        let program = "/usr/bin/xdg-open";
        let mut opener = Command::new(program)
            .arg(&path)
            .spawn()
            .map_err(|e| format!("{e}\n{}", path.display()))?;
        std::thread::spawn(move || {
            let _ = opener.wait();
        });
        Ok(())
    }
}

pub(super) fn summary(report: &Value, korean: bool) -> (String, bool) {
    let s = &report["summary"];
    let count = |key: &str| s[key].as_u64().unwrap_or_default();
    let variants = count("variants");
    let passed = count("passed");
    let failed = count("failed");
    let rate = if variants > 0 {
        format!("{:.1}%", s["rate"].as_f64().unwrap_or_default())
    } else {
        "—".into()
    };
    let suspected = [
        "stuck",
        "blocked",
        "out_of_bounds",
        "collision",
        "invalid",
        "tight",
    ]
    .iter()
    .filter(|k| count(k) > 0)
    .count();
    let tr = |ko: &'static str, en: &'static str| if korean { ko } else { en };
    let source = match report["search"]["source"].as_str() {
        Some("search") => tr("경로 발견", "Route found"),
        Some("authored") => tr("기존 경로", "Saved route"),
        _ => tr("부분 경로", "Partial route"),
    };
    let fix = match report["fix"]["accepted"].as_bool() {
        Some(true) => tr("개선 후보 있음", "Fix proposed"),
        Some(false) => tr("수정 보류", "Fix deferred"),
        None => tr("후보 없음", "No fix"),
    };
    let warning = suspected > 0
        || report["search"]["won"] != true
        || report["regression"] == false
        || report["warnings"]
            .as_array()
            .is_some_and(|items| !items.is_empty());
    let text = if korean {
        format!(
            "AutoPlay 1,000회    {source}    변형 통과 {passed}/{variants} ({rate})\n실패 {failed}회 (탐색 포함)   ·   징후 {suspected}종   ·   {fix}   ·   리포트 F10"
        )
    } else {
        format!(
            "AutoPlay 1,000    {source}    Variants passed {passed}/{variants} ({rate})\nFailures {failed} incl. probes   /   {suspected} alerts   /   {fix}   /   Report F10"
        )
    };
    (text, warning)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_unrelated_or_changed_reports() {
        let root = std::env::temp_dir().join(format!(
            "rengine-autoplay-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = root.join(".rengine/autoplay/run_1/report.html");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "report").unwrap();
        let data = json!({"run_id":"run_1","report":path});
        let saved = Report::verified(&root, &data).unwrap();
        assert_eq!(saved.checked_path().unwrap(), path);
        assert!(
            Report::verified(
                &root,
                &json!({"run_id":"run_1","report":root.join("other.html")})
            )
            .is_err()
        );
        for invalid in [
            "..",
            "user/file",
            "http://example.invalid",
            "c:\\temp",
            "x y",
        ] {
            assert!(path_and_digest(&root, invalid).is_err());
        }
        fs::write(&path, "changed").unwrap();
        assert!(saved.checked_path().is_err());
        fs::remove_file(path).unwrap();
        for dir in [
            ".rengine/autoplay/run_1",
            ".rengine/autoplay",
            ".rengine",
            "",
        ] {
            fs::remove_dir(root.join(dir)).unwrap();
        }
    }

    #[test]
    fn separates_search_from_saved_replays_and_probe_losses() {
        let data = json!({"search":{"source":"authored","won":false},"summary":{"variants":900,"passed":810,"rate":90,"failed":190},"fix":{"accepted":true}});
        let (text, warning) = summary(&data, true);
        assert!(warning);
        assert!(
            text.contains("기존 경로")
                && text.contains("810/900 (90.0%)")
                && text.contains("실패 190회")
                && text.contains("개선 후보")
        );
    }
}
