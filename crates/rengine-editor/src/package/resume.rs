//! Verify a play slot by running two consecutive installed game processes.
//! Both workers are headless. The only gameplay slot either can open is
//! save.json inside the fresh, explicitly requested verification directory.
use super::release;
use crate::{
    Result, hash,
    model::Game,
    project, saves,
    sim::{Simulation, Snapshot},
    validate,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    process::Command,
};

const REQUEST: &str = "resume-request.json";
const REPORT: &str = "resume-verification.json";
const SLOT: &str = "save.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    revision: String,
    checkpoint_tick: u32,
    end_tick: u32,
    nonce: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pass {
    pid: u32,
    stage: String,
    checkpoint_hash: String,
    checkpoint_view_hash: String,
    final_hash: String,
    result: Value,
}

fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}

fn summary(frame: &Snapshot) -> Result<Value> {
    Ok(json!({
        "phase":frame.phase, "tick":frame.tick, "elapsed":frame.elapsed,
        "score":frame.score, "health":frame.health, "goals":frame.goals, "total":frame.total,
        "events":frame.events,"message":frame.message, "status":frame.vars,
        "view_hash":hash(&serde_json::to_vec(frame)?)
    }))
}

/// The input index is the absolute replay tick, including title/retry controls.
/// A checkpoint may lie inside a repeated input segment.
fn play_until(world: &mut Simulation, game: &Game, end: u32) -> Result<()> {
    let start = world.observe().tick;
    if start >= end {
        return Err("resume requires a nonempty replay interval".into());
    }
    let mut cursor = 0u32;
    for step in &game.replay.steps {
        let next = cursor
            .checked_add(step.ticks)
            .ok_or("invalid replay duration")?;
        for _ in cursor.max(start)..next.min(end) {
            world.step(&step.input);
            let seen = world.observe();
            if !seen.fault.is_empty() {
                return Err(format!("replay failed at tick {}: {}", seen.tick, seen.fault).into());
            }
        }
        cursor = next;
        if cursor >= end {
            break;
        }
    }
    if world.observe().tick != end {
        return Err("requested tick exceeds authored replay".into());
    }
    Ok(())
}

fn pass(game: &Game, dir: &Path, request: &Request, stage: &str) -> Result<Pass> {
    let slot = dir.join(SLOT);
    let mut world = Simulation::new(game);
    match stage {
        "save" => {
            play_until(&mut world, game, request.checkpoint_tick)?;
            if world.observe().phase != "playing" {
                return Err("choose --tick during active gameplay".into());
            }
            saves::store(&slot, game, &world)?;
        }
        "restore" => {
            if saves::restore(&slot, &mut world)? != saves::Restored::Primary {
                return Err("expected the primary play slot".into());
            }
        }
        _ => return Err("unknown verification pass".into()),
    }
    let checkpoint = world.snapshot();
    if checkpoint.phase != "playing" || checkpoint.tick != request.checkpoint_tick {
        return Err("restored checkpoint has the wrong phase or tick".into());
    }
    let checkpoint_hash = hash(world.save().as_bytes());
    if hash(&fs::read(&slot)?) != checkpoint_hash {
        return Err("checkpoint state differs from saved bytes".into());
    }
    play_until(&mut world, game, request.end_tick)?;
    Ok(Pass {
        pid: std::process::id(),
        stage: stage.into(),
        checkpoint_hash,
        checkpoint_view_hash: hash(&serde_json::to_vec(&checkpoint)?),
        final_hash: hash(world.save().as_bytes()),
        result: summary(&world.snapshot())?,
    })
}

/// Internal entry point of the installed binary. No default directory, local
/// save search, backups or launch fallback are allowed on this route.
pub fn worker(root: &Path, args: &[String]) -> Result<Value> {
    let [stage, dir, digest, guard] = args else {
        return Err("invalid resume verification request".into());
    };
    if guard != "--verify" {
        return Err("missing headless verification guard".into());
    }
    let dir = Path::new(dir);
    if dir.is_symlink() || dir.canonicalize()? == root.canonicalize()? {
        return Err("invalid scratch directory".into());
    }
    let marker = dir.join(REQUEST);
    if !fs::symlink_metadata(&marker)?.is_file() {
        return Err("invalid resume marker".into());
    }
    let bytes = fs::read(marker)?;
    if hash(&bytes) != *digest {
        return Err("resume request changed".into());
    }
    let request: Request = serde_json::from_slice(&bytes)?;
    let (revision, stored) = release(root)?;
    if request.revision != revision
        || request.checkpoint_tick == 0
        || request.checkpoint_tick >= request.end_tick
    {
        return Err("resume request does not match the release or replay".into());
    }
    let mut found = false;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            return Err("unexpected entry in scratch directory".into());
        }
        if entry.file_name() == REQUEST {
            continue;
        }
        if stage == "restore" && entry.file_name() == SLOT {
            found = true;
        } else {
            return Err("scratch directory contains unrelated files".into());
        }
    }
    if stage == "restore" && !found {
        return Err("missing verification slot".into());
    }
    validate::ensure(root, &stored.game)?;
    Ok(serde_json::to_value(pass(
        &stored.game,
        dir,
        &request,
        stage,
    )?)?)
}

fn checkpoint(end: &Snapshot, tick: Option<u32>) -> Result<u32> {
    let first = end
        .events
        .iter()
        .rev()
        .find(|e| e.name == "start")
        .map_or(1, |e| e.tick);
    let won = end
        .events
        .iter()
        .rev()
        .find(|e| e.name == "won")
        .map_or(end.tick, |e| e.tick);
    let tick = tick.unwrap_or_else(|| first + won.saturating_sub(first) / 2);
    if tick == 0 || tick < first || tick >= won || tick >= end.tick {
        return Err(
            format!("choose --tick during active gameplay, from {first} to before {won}").into(),
        );
    }
    Ok(tick)
}

pub fn cli(package: &Path, args: &[String]) -> Result<Value> {
    let (directory, tick) = match args {
        [dir] if !dir.starts_with("--") => (dir, None),
        [dir, flag, tick] if flag == "--tick" && !dir.starts_with("--") => {
            (dir, Some(tick.parse::<u32>()?))
        }
        _ => return Err("expected a new verification directory and optional --tick N".into()),
    };
    verify(package, Path::new(directory), tick)
}

pub fn verify(package: &Path, output: &Path, tick: Option<u32>) -> Result<Value> {
    if output.as_os_str().is_empty() || output.try_exists()? {
        return Err("verification requires a new, explicitly named directory".into());
    }
    let root = package.canonicalize()?;
    let exe = root.join(format!("Game{}", std::env::consts::EXE_SUFFIX));
    if !fs::symlink_metadata(&exe)?.is_file() {
        return Err("missing installed game".into());
    }
    let (revision, stored) = release(&root)?;
    let expected = validate::complete(&root, &stored.game)?;
    let request = Request {
        revision,
        checkpoint_tick: checkpoint(&expected, tick)?,
        end_tick: expected.tick,
        nonce: format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ),
    };
    // Atomic creation also rejects an existing empty folder or a symlink.
    fs::create_dir(output).map_err(|e| {
        format!("provide a new verification directory with an existing parent: {e}")
    })?;
    let dir = output.canonicalize()?;
    let request_bytes = project::bytes(&request)?;
    write_new(&dir.join(REQUEST), &request_bytes)?;
    let digest = hash(&request_bytes);
    let launch = |stage: &str| -> Result<Pass> {
        // output() joins this process before the next game can start.
        let child = Command::new(&exe)
            .current_dir(&dir)
            .arg("--verify-resume-pass")
            .arg(stage)
            .arg(&dir)
            .arg(&digest)
            // Older packages recognize only --verify. Keep them headless;
            // they return a non-Pass response rather than entering player mode.
            .arg("--verify")
            .output()?;
        if !child.status.success() {
            return Err(format!(
                "game {stage} pass failed at tick {}: {}",
                request.checkpoint_tick,
                String::from_utf8_lossy(&child.stderr)
            )
            .into());
        }
        let report: Pass = serde_json::from_slice(&child.stdout)?;
        if report.stage != stage {
            return Err("unexpected game verification response".into());
        }
        Ok(report)
    };
    let saved = launch("save")?;
    let loaded = launch("restore")?;
    let baseline = summary(&expected)?;
    let passed = saved.checkpoint_hash == loaded.checkpoint_hash
        && saved.checkpoint_view_hash == loaded.checkpoint_view_hash
        && saved.final_hash == loaded.final_hash
        && saved.result == baseline
        && loaded.result == baseline;
    let report = json!({
        "passed":passed,"revision":request.revision,"checkpoint_tick":request.checkpoint_tick,
        "slot":dir.join(SLOT),"report":dir.join(REPORT),"hash_algorithm":"BLAKE3",
        "editor":baseline,"uninterrupted":saved,"resumed":loaded
    });
    write_new(&dir.join(REPORT), &project::bytes(&report)?)?;
    if !passed {
        return Err(format!(
            "resume verification differs from continuous play, see {}",
            dir.join(REPORT).display()
        )
        .into());
    }
    Ok(report)
}
