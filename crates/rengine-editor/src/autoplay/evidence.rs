//! Each run is self-contained except for content-addressed project assets.
//! Never replace the current project's replay or a player's saved session.
use super::*;
use crate::{assets, hash, required};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) struct Store {
    root: PathBuf,
    pub id: String,
    pub dir: PathBuf,
    revision: String,
}

fn frame_name(index: usize, tick: u32) -> String {
    format!("frames/{index}-{tick}.png")
}

fn failure(out: &Outcome) -> (String, String, String, u32) {
    if let Some(issue) = out.issues.first() {
        return (
            issue.kind.clone(),
            issue.actor.clone(),
            issue.detail.clone(),
            issue.tick,
        );
    }
    let (kind, text) = if out.phase == "lost" {
        ("lost", "게임의 패배 조건에 도달했습니다.")
    } else {
        (
            "incomplete",
            "입력이 끝날 때까지 승리하지 못했습니다. 다른 조작으로 계속 진행할 수 있습니다.",
        )
    };
    (kind.into(), String::new(), text.into(), out.tick)
}

fn quote_ps(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

impl Store {
    pub(super) fn create(root: &Path, revision: &str) -> Result<Self> {
        let root = std::path::absolute(root)?;
        let parent = project::safe_dir(&root, ".rengine/autoplay")?;
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let id =
            hash(format!("{revision}-{nonce}-{}", std::process::id()).as_bytes())[..32].to_owned();
        let dir = parent.join(&id);
        fs::create_dir(&dir)?;
        fs::create_dir(dir.join("replays"))?;
        fs::create_dir(dir.join("frames"))?;
        let file = root.join("game.json");
        if file.is_symlink() {
            return Err("invalid source".into());
        }
        let bytes = fs::read(file)?;
        if hash(&bytes) != revision {
            return Err("project changed during discovery".into());
        }
        fs::write(dir.join("source.json"), bytes)?;
        Ok(Self {
            root,
            id,
            dir,
            revision: revision.into(),
        })
    }
    pub(super) fn write(&self, name: &str, data: &impl serde::Serialize) -> Result<()> {
        fs::write(self.dir.join(name), serde_json::to_vec(data)?)?;
        Ok(())
    }

    pub(super) fn record(
        &self,
        game: &Game,
        cases: &[Trial],
        outcomes: &[Outcome],
        after: Option<&[Outcome]>,
        opts: &Options,
        warnings: &mut Vec<String>,
    ) -> Result<Vec<Value>> {
        let mut records = Vec::new();
        let mut failures = Vec::new();
        let executable = quote_ps(&std::env::current_exe()?.to_string_lossy());
        let root = quote_ps(&self.root.to_string_lossy());
        let mut candidates = vec![];
        for (i, (trial, out)) in cases.iter().zip(outcomes).enumerate() {
            let index = i + 1;
            let mut record = json!({"index":index,"mutation":trial.mutation,"site":trial.site+1,
                "offset":trial.offset,"exploration":trial.exploration,"before":out,
                "after":after.map(|a|&a[i]),"input_hash":hash(&serde_json::to_vec(&trial.steps)?)});
            if !suite::passed(out) {
                let path = format!("replays/{index}.json");
                let replay = Replay {
                    steps: trial.steps.clone(),
                    phase: out.phase.clone(),
                    expect: vec![],
                };
                self.write(&path, &replay)?;
                // Re-read the file the tester will receive, including its f32
                // round trip. Do not infer reproducibility from the original run.
                let recorded: Replay = serde_json::from_slice(&fs::read(self.dir.join(&path))?)?;
                let confirmed = probe::run(game, &recorded.steps) == *out;
                let (kind, actor, detail, tick) = failure(out);
                record["failure_tick"] = json!(tick);
                let command = format!("& {executable} reproduce {root} {} {index}", self.id);
                if confirmed {
                    // Prioritise distinct suspected defects, then actual losses
                    // and unfinished runs. Never label a normal defeat as a bug.
                    let priority = match kind.as_str() {
                        "invalid" | "collision" => 0,
                        "stuck" | "blocked" | "out_of_bounds" => 1,
                        "lost" => 2,
                        _ => 3,
                    };
                    candidates.push((
                        priority,
                        index,
                        failures.len(),
                        tick,
                        format!("{kind}/{actor}"),
                        trial.mutation.clone(),
                    ));
                }
                failures.push(json!({"index":index,"kind":kind,"tick":tick,"actor":actor,
                    "detail":detail,"phase":out.phase,"mutation":trial.mutation,"site":trial.site+1,
                    "offset":trial.offset,"exploration":trial.exploration,"player":out.issues.first().map_or(out.player,|issue|issue.position),
                    "issues":out.issues,"replay":path,"command":command,"confirmed":confirmed,"image":null}));
            }
            records.push(record);
        }
        self.write("trials.json", &records)?;
        let manifest = json!({"revision":self.revision,"run_id":self.id,
            "trials":hash(&fs::read(self.dir.join("trials.json"))?)});
        self.write("manifest.json", &manifest)?;
        if opts.shots == 0 || candidates.is_empty() {
            return Ok(failures);
        }
        if !cfg!(feature = "render") {
            warnings.push("렌더 기능이 비활성화되어 프레임을 저장하지 못했습니다.".into());
            return Ok(failures);
        }
        candidates.sort();
        let mut groups = BTreeSet::new();
        let mut mutations = BTreeSet::new();
        let mut order = vec![];
        for (p, index, i, tick, key, mutation) in candidates {
            let tier = if groups.insert(key.clone()) {
                0
            } else if !mutations.contains(&(key.clone(), mutation.clone())) {
                1
            } else {
                2
            };
            mutations.insert((key, mutation));
            order.push((tier, p, index, i, tick));
        }
        order.sort();
        for (_, _, index, i, tick) in order.into_iter().take(opts.shots as usize) {
            match capture(&self.root, &self.id, index, tick) {
                Ok(image) => failures[i]["image"] = json!(image),
                Err(err) => warnings.push(format!("테스트 {index} 화면 캡처 실패 · {err}")),
            }
        }
        Ok(failures)
    }
}

fn capture(root: &Path, id: &str, index: usize, tick: u32) -> Result<String> {
    if !cfg!(feature = "render") {
        return Err("capture requires render feature".into());
    }
    let mut cmd = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .arg("autoplay-frame")
        .arg(root)
        .arg(id)
        .arg(index.to_string())
        .arg("--tick")
        .arg(tick.to_string())
        .output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .lines()
            .rev()
            .take(5)
            .collect::<Vec<_>>()
            .join(" ")
            .into());
    }
    let name = frame_name(index, tick);
    let file = assets::local_file(root, &format!(".rengine/autoplay/{id}/{name}"), ".rengine")?;
    if image::image_dimensions(file)? != (1280, 720) {
        return Err("unexpected image dimensions".into());
    }
    Ok(name)
}

struct Playback {
    id: String,
    index: usize,
    revision: String,
    game: Game,
    out: Outcome,
    tick: u32,
}
fn read(root: &Path, args: &Value) -> Result<Playback> {
    let id = required(args, "run_id")?;
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid run id".into());
    }
    let index = number(args, "index", 0, 1, 10000)? as usize;
    if index == 0 {
        return Err("missing test index".into());
    }
    let data = |name: &str| -> Result<Vec<u8>> {
        Ok(fs::read(assets::local_file(
            root,
            &format!(".rengine/autoplay/{id}/{name}"),
            ".rengine",
        )?)?)
    };
    let manifest: Value = serde_json::from_slice(&data("manifest.json")?)?;
    let source = data("source.json")?;
    let trials = data("trials.json")?;
    let revision = hash(&source);
    if manifest["revision"] != revision
        || manifest["run_id"] != id
        || manifest["trials"] != hash(&trials)
    {
        return Err("modified AutoPlay source or trials".into());
    }
    let trials: Value = serde_json::from_slice(&trials)?;
    let record = &trials[index - 1];
    let default = record["failure_tick"]
        .as_u64()
        .ok_or("not a recorded failure index")?;
    let mut game = serde_json::from_slice::<project::Revision>(&source)?.game;
    let expected: Outcome = serde_json::from_value(record["before"].clone())?;
    game.replay = serde_json::from_slice(&data(&format!("replays/{index}.json"))?)?;
    if record["input_hash"] != hash(&serde_json::to_vec(&game.replay.steps)?)
        || game.replay.phase != expected.phase
        || !game.replay.expect.is_empty()
    {
        return Err("modified failure replay".into());
    }
    validate::ensure(root, &game)?;
    let out = probe::run(&game, &game.replay.steps);
    if out != expected || suite::passed(&out) {
        return Err("failure no longer reproduces exactly".into());
    }
    let tick = number(args, "tick", default, 0, out.tick.into())? as u32;
    Ok(Playback {
        id: id.into(),
        index,
        revision,
        game,
        out,
        tick,
    })
}

pub(super) fn reproduce(root: &Path, args: &Value) -> Result<Value> {
    let p = read(root, args)?;
    let file = if boolean(args, "capture", cfg!(feature = "render"))? {
        let name = capture(root, &p.id, p.index, p.tick)?;
        Some(std::path::absolute(
            root.join(".rengine/autoplay").join(&p.id).join(name),
        )?)
    } else {
        None
    };
    Ok(
        json!({"revision":p.revision,"run_id":p.id,"index":p.index,"confirmed":true,"tick":p.tick,
        "outcome":p.out,"file":file,"active_revision":project::load(root).ok().map(|v|v.0)}),
    )
}

pub(super) fn display(root: &Path, args: &Value, watch: bool) -> Result<Value> {
    let p = read(root, args)?;
    if watch {
        #[cfg(feature = "render")]
        crate::view::watch(root, p.game)?;
        #[cfg(not(feature = "render"))]
        return Err("watch requires render feature".into());
    } else {
        let dir = project::safe_dir(root, &format!(".rengine/autoplay/{}/frames", p.id))?;
        let file = dir.join(format!("{}-{}.png", p.index, p.tick));
        if file.is_symlink() {
            return Err("invalid screenshot destination".into());
        }
        crate::package::launch(root, p.game, false, Some((p.tick, file)), None)?;
    }
    Ok(json!({"confirmed":true,"index":p.index,"tick":p.tick}))
}
