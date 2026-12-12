//! Single writer per project. Stop requests are scoped to a particular run.
use super::*;
use std::fs::File;
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
fn location(root: &Path) -> Result<PathBuf> {
    let parent = root.join(".rengine");
    let dir = parent.join("autopilot");
    if parent.is_symlink()
        || dir.is_symlink()
        || !dir.is_dir()
        || !dir.canonicalize()?.starts_with(root.canonicalize()?)
    {
        return Err("no local autopilot history".into());
    }
    Ok(dir)
}
fn validate_id(id: &str) -> Result<()> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("invalid autopilot run id".into());
    }
    Ok(())
}

fn read(path: &Path) -> Result<Value> {
    if path.is_symlink() || fs::metadata(path)?.len() > 2_000_000 {
        return Err("invalid autopilot status".into());
    }
    let value: Value = serde_json::from_slice(&fs::read(path)?)?;
    validate_id(required(&value, "run_id")?)?;
    Ok(value)
}

pub fn status(root: &Path) -> Result<Value> {
    let dir = location(root)?;
    let latest = dir.join("latest.json");
    let mut state = read(&latest)?;
    if state["status"] == "running" {
        let path = dir.join("worker.lock");
        if path.is_symlink() {
            return Err("invalid autopilot lock".into());
        }
        let lock = File::options().read(true).write(true).open(path)?;
        if lock.try_lock().is_ok() {
            // An abrupt process termination must not present as a live job forever.
            state = read(&latest)?;
            if state["status"] == "running" {
                state["status"] = json!("failed");
                state["reason"] = json!("실행 도중 작업 프로세스가 종료되었습니다.");
            }
        }
    }
    Ok(state)
}

pub fn cancel(root: &Path, run_id: &str) -> Result<()> {
    validate_id(run_id)?;
    let current = status(root)?;
    if current["run_id"] != run_id || current["status"] != "running" {
        return Err("run is not active".into());
    }
    let dir = location(root)?.join(run_id);
    if dir.is_symlink() || !dir.is_dir() {
        return Err("invalid run directory".into());
    }
    match File::create_new(dir.join("cancel")) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(super) struct Journal {
    _lock: File,
    pub(super) dir: PathBuf,
    pub(super) state: Value,
    events: Vec<Value>,
}
impl Journal {
    pub(super) fn open(root: &Path, settings: Settings) -> Result<Self> {
        let store = project::safe_dir(root, ".rengine/autopilot")?;
        let path = store.join("worker.lock");
        if path.is_symlink() {
            return Err("invalid autopilot lock".into());
        }
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        lock.try_lock()
            .map_err(|_| "autopilot already running for this project")?;
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let id = &crate::hash(format!("{}-{nonce}", std::process::id()).as_bytes())[..32];
        let dir = store.join(id);
        fs::create_dir(&dir)?;
        let state = json!({"schema":1,"run_id":id,"settings":settings,"rounds":settings.rounds,"round":0,
            "status":"running","stage":"create","reason":"실행 준비 중","applied":0,"started_ms":now(),
            "goal_met":false,"report":dir.join("report.json"),"summary_html":dir.join("index.html")});
        let mut journal = Self {
            _lock: lock,
            dir,
            state,
            events: vec![],
        };
        journal.flush()?;
        Ok(journal)
    }
    pub(super) fn cancelled(&self) -> bool {
        let marker = self.dir.join("cancel");
        marker.is_symlink() || marker.try_exists().unwrap_or(true)
    }
    pub(super) fn check(&self) -> Result<()> {
        if self.cancelled() {
            return Err("사용자가 실행을 중단했습니다.".into());
        }
        Ok(())
    }
    pub(super) fn stage(&mut self, stage: &str, reason: &str) -> Result<()> {
        self.check()?;
        self.state["stage"] = json!(stage);
        self.state["reason"] = json!(reason);
        self.flush()
    }
    pub(super) fn record(
        &mut self,
        provider: Option<Provider>,
        text: &str,
        data: Value,
    ) -> Result<()> {
        self.events.push(
            json!({"stage":self.state["stage"],"round":self.state["round"],
             "provider":provider,"message":text,"data":data,"time_ms":now()}),
        );
        self.flush()
    }
    pub(super) fn finish(mut self, state: &str, reason: &str) -> Result<Value> {
        self.state["last_stage"] = self.state["stage"].clone();
        self.state["stage"] = json!("done");
        self.state["status"] = json!(state);
        self.state["reason"] = json!(reason);
        self.state["ended_ms"] = json!(now());
        self.flush()?;
        Ok(self.state)
    }
    fn flush(&mut self) -> Result<()> {
        if self.dir.is_symlink() {
            return Err("autopilot directory changed".into());
        }
        self.state["updated_ms"] = json!(now());
        let mut full = self.state.clone();
        full["events"] = json!(self.events);
        project::write(&self.dir.join("report.json"), &project::bytes(&full)?)?;
        project::write(
            &self.dir.join("index.html"),
            super::report::html(&self.state, &self.events).as_bytes(),
        )?;
        project::write(
            &self.dir.parent().unwrap().join("latest.json"),
            &project::bytes(&self.state)?,
        )?;
        Ok(())
    }
}
