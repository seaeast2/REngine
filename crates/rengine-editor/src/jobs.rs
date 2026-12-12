//! Durable, revision-pinned local jobs. Workers never accept command lines or PIDs.
//! A short metadata lock serializes status transitions; a separate OS lock is held
//! for the entire execution so a crashed worker can be distinguished from a slow one.
use crate::{Result, api, hash, project, required};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Queued,
    Running,
    Cancelling,
    Cancelled,
    Succeeded,
    Failed,
    Interrupted,
}

impl Status {
    fn active(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Cancelling)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    id: String,
    request_id: String,
    tool: String,
    arguments: Value,
    revision: String,
    design: String,
    digest: String,
    created_ms: u64,
    updated_ms: u64,
    attempt: u32,
    status: Status,
    cancel_requested: bool,
    error: Option<String>,
    result: Option<Value>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn validate(tool: &str, args: &Value) -> Result<()> {
    let allowed: &[&str] = match tool {
        "run_playtest" => &["tick", "replay", "include_actors"],
        "observe_view" => &["tick", "capture"],
        "verify_game" => &["ticks", "capture"],
        "autoplay" => &["runs", "seed", "budget", "capture", "shots", "fix"],
        "build_game" | "preview" => &[],
        _ => return Err(format!("unsupported job tool {tool}").into()),
    };
    let map = args.as_object().ok_or("job arguments must be an object")?;
    if map.contains_key("candidate") && map.contains_key("revision") {
        return Err("choose either candidate or revision".into());
    }
    for (key, value) in map {
        if matches!(key.as_str(), "candidate" | "revision") {
            if !value.as_str().is_some_and(valid_hash) {
                return Err(format!("invalid {key}").into());
            }
        } else if !allowed.contains(&key.as_str()) {
            return Err(format!("unsupported {tool} argument {key}").into());
        }
    }
    for field in ["capture", "include_actors", "fix"] {
        if args.get(field).is_some_and(|v| !v.is_boolean()) {
            return Err(format!("{field} must be boolean").into());
        }
    }
    Ok(())
}

fn design(root: &Path) -> Result<String> {
    Ok(hash(&project::bytes(&project::docs(root)?)?))
}

impl Job {
    fn new(root: &Path, request: &str, tool: &str, arguments: Value) -> Result<Self> {
        validate(tool, &arguments)?;
        let (revision, _) = project::select(root, &arguments)?;
        let mut job = Self {
            id: hash(request.as_bytes()),
            request_id: request.into(),
            tool: tool.into(),
            arguments,
            revision,
            design: design(root)?,
            digest: String::new(),
            created_ms: now(),
            updated_ms: now(),
            attempt: 1,
            status: Status::Queued,
            cancel_requested: false,
            error: None,
            result: None,
        };
        job.digest = job.fingerprint()?;
        Ok(job)
    }

    fn fingerprint(&self) -> Result<String> {
        Ok(hash(&project::bytes(&(
            &self.request_id,
            &self.tool,
            &self.arguments,
            &self.revision,
            &self.design,
        ))?))
    }

    fn pinned(&self, root: &Path) -> Result<Value> {
        validate(&self.tool, &self.arguments)?;
        let mut args = self.arguments.clone();
        if !args.as_object().unwrap().contains_key("candidate") {
            args["revision"] = json!(self.revision);
        }
        let (id, _) = project::select(root, &args)?;
        if id != self.revision || design(root)? != self.design {
            return Err(
                "job inputs changed. submit a new request_id for the current design and revision"
                    .into(),
            );
        }
        Ok(args)
    }

    fn view(&self, include_result: bool) -> Value {
        let mut out = json!({"id":self.id,"request_id":self.request_id,"tool":self.tool,
            "revision":self.revision,"design":self.design,"status":self.status,
            "created_ms":self.created_ms,"updated_ms":self.updated_ms,"attempt":self.attempt,
            "cancel_requested":self.cancel_requested,"error":self.error});
        if self.cancel_requested && matches!(self.status, Status::Succeeded | Status::Failed) {
            out["cancellation"] = json!("too_late");
        }
        if include_result {
            out["result"] = json!(self.result);
        }
        out
    }

    fn failed(&mut self, e: impl ToString) {
        self.status = Status::Failed;
        self.error = Some(e.to_string());
    }
}

struct Store {
    dir: PathBuf,
    id: String,
}

impl Store {
    fn open(root: &Path, id: &str) -> Result<Self> {
        if !valid_hash(id) {
            return Err("expected job id (64 lowercase hex digits)".into());
        }
        Ok(Self {
            dir: project::safe_dir(root, ".rengine/jobs")?,
            id: id.into(),
        })
    }

    fn file(&self, extension: &str) -> PathBuf {
        self.dir.join(format!("{}.{}", self.id, extension))
    }

    fn lockfile(&self, kind: &str) -> Result<File> {
        let path = self.file(kind);
        if path.is_symlink() {
            return Err("unsafe job lock".into());
        }
        Ok(File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?)
    }

    fn transaction(&self) -> Result<File> {
        let lock = self.lockfile("lock")?;
        lock.lock()?;
        Ok(lock)
    }

    fn claim(&self) -> Result<Option<File>> {
        let lock = self.lockfile("worker")?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn write(&self, job: &mut Job) -> Result<()> {
        job.updated_ms = now();
        project::write(&self.file("json"), &project::bytes(job)?)
    }

    fn read(&self) -> Result<Job> {
        let path = self.file("json");
        if path.is_symlink() || !path.is_file() {
            return Err("unknown job or unsafe job path".into());
        }
        let job: Job = serde_json::from_slice(&fs::read(path)?)?;
        validate(&job.tool, &job.arguments)?;
        if job.id != self.id
            || hash(job.request_id.as_bytes()) != self.id
            || job.attempt == 0
            || !valid_hash(&job.revision)
            || job.fingerprint()? != job.digest
        {
            return Err("job identity or immutable inputs changed".into());
        }
        Ok(job)
    }

    // Caller holds the transaction lock. Queued workers need a grace period to
    // start. Once running, the process lock alone determines liveness.
    fn recover(&self) -> Result<Job> {
        let mut job = self.read()?;
        let expected = matches!(job.status, Status::Running | Status::Cancelling)
            || (job.status == Status::Queued && now().saturating_sub(job.updated_ms) >= 60_000);
        if expected && let Some(_missing) = self.claim()? {
            job.status = Status::Interrupted;
            job.error=Some("worker exited before recording a result. inspect any generated files before retrying".into());
            self.write(&mut job)?;
        }
        Ok(job)
    }

    fn launch(&self, root: &Path, job: &mut Job) -> Result<()> {
        self.write(job)?;
        let launch = (|| -> Result<_> {
            let mut cmd = editor()?;
            Ok(cmd
                .arg("worker")
                .arg(std::path::absolute(root)?)
                .arg(&self.id)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?)
        })();
        match launch {
            Ok(mut child) => {
                thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(e) => {
                job.failed(e);
                self.write(job)?;
            }
        }
        Ok(())
    }
}

fn editor() -> Result<Command> {
    let cmd = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    let cmd = {
        use std::os::windows::process::CommandExt;
        let mut hidden = cmd;
        hidden.creation_flags(0x08000000); // CREATE_NO_WINDOW
        hidden
    };
    Ok(cmd)
}

fn list(root: &Path, args: &Value) -> Result<Value> {
    let dir = project::safe_dir(root, ".rengine/jobs")?;
    let mut rows = Vec::new();
    let mut diagnostics = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|s| s.strip_suffix(".json"))
            .filter(|s| valid_hash(s))
        else {
            continue;
        };
        let store = Store::open(root, id)?;
        let _lock = store.transaction()?;
        match store.recover() {
            Ok(job) => rows.push(job.view(false)),
            Err(e) => diagnostics.push(json!({"id":id,"error":e.to_string()})),
        }
    }
    rows.sort_by_key(|v| std::cmp::Reverse(v["created_ms"].as_u64()));
    let total = rows.len();
    let offset = args["offset"].as_u64().unwrap_or(0).min(total as u64) as usize;
    let end = (offset + args["limit"].as_u64().unwrap_or(50).clamp(1, 200) as usize).min(total);
    Ok(
        json!({"total":total,"items":&rows[offset..end],"next_offset":(end<total).then_some(end),"diagnostics":diagnostics}),
    )
}

pub fn call(root: &Path, tool: &str, args: &Value) -> Result<Value> {
    if !args.is_object() {
        return Err("expected job arguments object".into());
    }
    if tool == "list_jobs" {
        return list(root, args);
    }
    if tool == "start_job" {
        let request = required(args, "request_id")?;
        if request.trim().is_empty() {
            return Err("request_id cannot be blank".into());
        }
        let action = required(args, "tool")?;
        let params = args.get("arguments").cloned().unwrap_or_else(|| json!({}));
        validate(action, &params)?;
        let store = Store::open(root, &hash(request.as_bytes()))?;
        let _lock = store.transaction()?;
        if store.file("json").try_exists()? {
            let job = store.recover()?;
            if job.request_id != request || job.tool != action || job.arguments != params {
                return Err("request_id is already bound to a different job".into());
            }
            return Ok(job.view(true));
        }
        let mut job = Job::new(root, request, action, params)?;
        store.launch(root, &mut job)?;
        return Ok(job.view(true));
    }
    let store = Store::open(root, required(args, "id")?)?;
    let wait = args["wait_ms"].as_u64().unwrap_or(0).min(30_000);
    let deadline = Instant::now() + Duration::from_millis(wait);
    loop {
        let lock = store.transaction()?;
        let mut job = store.recover()?;
        match tool {
            "get_job" if job.status.active() && Instant::now() < deadline => {
                drop(lock);
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            "get_job" => {}
            "cancel_job" if job.status.active() => {
                job.cancel_requested = true;
                job.status = if job.status == Status::Queued {
                    Status::Cancelled
                } else {
                    Status::Cancelling
                };
                store.write(&mut job)?;
            }
            "cancel_job" => {}
            "retry_job" => {
                if !matches!(
                    job.status,
                    Status::Cancelled | Status::Failed | Status::Interrupted
                ) {
                    return Err("only cancelled, interrupted or failed jobs can be retried".into());
                }
                job.pinned(root)?;
                let _idle = store
                    .claim()?
                    .ok_or("worker is still finishing. retry shortly")?;
                project::write(
                    &store.file(&format!("{}.json", job.attempt)),
                    &project::bytes(&job)?,
                )?;
                job.attempt = job.attempt.checked_add(1).ok_or("job attempt overflow")?;
                job.status = Status::Queued;
                job.cancel_requested = false;
                job.error = None;
                job.result = None;
                store.launch(root, &mut job)?;
            }
            _ => return Err(format!("unknown jobs tool {tool}").into()),
        }
        return Ok(job.view(true));
    }
}

// Replay is read-only and has no descendants, so the worker can safely cancel
// its exact Child handle. A PID from a job file is never used for process control.
fn replay(root: &Path, store: &Store, args: &Value) -> Result<Option<Value>> {
    let mut child = editor()?
        .arg("call")
        .arg(root)
        .arg("run_playtest")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let read = |mut stream: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut data = Vec::new();
            stream.read_to_end(&mut data).map(|_| data)
        })
    };
    let output = read(Box::new(child.stdout.take().unwrap()));
    let errors = read(Box::new(child.stderr.take().unwrap()));
    let status = (|| -> Result<_> {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(args)?)?;
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(Some(status));
            }
            if store.read()?.cancel_requested && child.kill().is_ok() {
                child.wait()?;
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(40));
        }
    })();
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let output = output.join().map_err(|_| "replay output reader failed")??;
    let errors = errors
        .join()
        .map_err(|_| "replay diagnostic reader failed")??;
    let Some(status) = status? else {
        return Ok(None);
    };
    if !status.success() {
        return Err(format!(
            "playtest failed: {}",
            String::from_utf8_lossy(&errors).trim()
        )
        .into());
    }
    Ok(Some(serde_json::from_slice(&output)?))
}

fn execute(root: &Path, store: &Store, job: &Job) -> Result<Option<Value>> {
    let args = job.pinned(root)?;
    if store.read()?.cancel_requested {
        return Ok(None);
    }
    let response = match job.tool.as_str() {
        "run_playtest" => replay(root, store, &args)?,
        "build_game" | "observe_view" | "verify_game" | "preview" | "autoplay" => {
            Some(api::call(root, &job.tool, &args)?)
        }
        _ => return Err("unsupported job tool".into()),
    };
    let Some(response) = response else {
        return Ok(None);
    };
    if response["revision"] != job.revision {
        return Err("job result revision mismatch".into());
    }
    // Do not report success if the active project or design moved during execution.
    job.pinned(root)?;
    Ok(Some(response["result"].clone()))
}

pub fn worker(root: &Path, id: &str) -> Result<()> {
    let store = Store::open(root, id)?;
    let (job, _lease) = {
        let _lock = store.transaction()?;
        let mut job = store.read()?;
        if job.status != Status::Queued {
            return Ok(());
        }
        let Some(lease) = store.claim()? else {
            return Ok(());
        };
        job.status = Status::Running;
        store.write(&mut job)?;
        (job, lease)
    };
    let outcome = execute(root, &store, &job);
    let _lock = store.transaction()?;
    let mut current = store.read()?;
    if current.attempt != job.attempt
        || current.digest != job.digest
        || !matches!(current.status, Status::Running | Status::Cancelling)
    {
        return Err("job changed while worker was active".into());
    }
    match outcome {
        Ok(Some(value)) => {
            current.status = Status::Succeeded;
            current.result = Some(value);
        }
        Ok(None) => current.status = Status::Cancelled,
        Err(e) => current.failed(e),
    }
    store.write(&mut current)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "rengine-job-{}-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let game = crate::template::create("topdown", 1).unwrap();
            project::init(&root, game).unwrap();
            Self(root)
        }
        fn queued(&self, action: &str) -> Store {
            let mut job = Job::new(&self.0, "demo", action, json!({})).unwrap();
            let store = Store::open(&self.0, &job.id).unwrap();
            store.write(&mut job).unwrap();
            store
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            if self.0.parent() == Some(std::env::temp_dir().as_path())
                && self
                    .0
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("rengine-job-")
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn duplicate_submission_and_queued_cancellation_are_idempotent() {
        let f = Fixture::new();
        let store = f.queued("run_playtest");
        let job = call(
            &f.0,
            "start_job",
            &json!({"tool":"run_playtest","request_id":"demo"}),
        )
        .unwrap();
        assert_eq!(job["attempt"], 1);
        assert!(
            call(
                &f.0,
                "start_job",
                &json!({"tool":"preview","request_id":"demo"})
            )
            .is_err()
        );
        let req = json!({"id":store.id});
        assert_eq!(
            call(&f.0, "cancel_job", &req).unwrap()["status"],
            "cancelled"
        );
        worker(&f.0, &store.id).unwrap();
        assert_eq!(call(&f.0, "get_job", &req).unwrap()["status"], "cancelled");
        assert_eq!(call(&f.0, "list_jobs", &json!({})).unwrap()["total"], 1);
    }

    #[test]
    fn live_worker_is_distinct_from_interrupted_worker() {
        let f = Fixture::new();
        let store = f.queued("preview");
        let mut job = store.read().unwrap();
        job.status = Status::Running;
        store.write(&mut job).unwrap();
        let lease = store.claim().unwrap().unwrap();
        assert_eq!(store.recover().unwrap().status, Status::Running);
        drop(lease);
        assert_eq!(store.recover().unwrap().status, Status::Interrupted);
    }

    #[test]
    fn worker_persists_result_and_refuses_modified_arguments() {
        let f = Fixture::new();
        let store = f.queued("observe_view");
        worker(&f.0, &store.id).unwrap();
        let mut job = store.read().unwrap();
        assert_eq!(job.status, Status::Succeeded);
        assert_eq!(job.result.unwrap()["observed_tick"], 0);
        job.result = None;
        job.status = Status::Queued;
        job.arguments = json!({"tick":1});
        store.write(&mut job).unwrap();
        assert!(worker(&f.0, &store.id).is_err());
        assert!(validate("apply_changes", &json!({})).is_err());
        assert!(validate("preview", &json!({"cmd":"run"})).is_err());
        assert!(Store::open(&f.0, "../outside").is_err());
    }

    #[test]
    fn stale_inputs_cannot_be_retried_silently() {
        let f = Fixture::new();
        let store = f.queued("preview");
        let docs = project::safe_dir(&f.0, "docs").unwrap();
        fs::write(docs.join("goal.md"), "changed").unwrap();
        worker(&f.0, &store.id).unwrap();
        assert_eq!(store.read().unwrap().status, Status::Failed);
        assert!(call(&f.0, "retry_job", &json!({"id":store.id})).is_err());
    }
}
