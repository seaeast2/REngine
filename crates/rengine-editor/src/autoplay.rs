//! AutoPlay uses the same fixed-step world as play, saved replays and GPU capture.
//! Input search, controlled timing tests and terrain probes are reported separately.
mod comparison;
mod evidence;
mod probe;
mod repair;
mod report;
mod search;
mod suite;
#[cfg(test)]
mod tests;
use crate::{
    Result,
    model::Game,
    project,
    sim::{self, Replay, Step},
    validate,
};
pub use comparison::{check_probe, compare, probe_test};
use probe::{Outcome, Trial};
use serde_json::{Value, json};
pub(crate) fn live_outcome(game: &Game, steps: &[Step]) -> Value {
    json!(probe::run(game, steps))
}
use std::{fs, path::Path, time::Instant};

struct Options {
    runs: u32,
    seed: u64,
    budget: u32,
    shots: u32,
    fix: bool,
}
fn number(args: &Value, name: &str, default: u64, min: u64, max: u64) -> Result<u64> {
    match args.get(name) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| format!("{name} must be in {min}..={max}").into()),
    }
}
fn boolean(args: &Value, name: &str, default: bool) -> Result<bool> {
    match args.get(name) {
        None => Ok(default),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{name} must be boolean").into()),
    }
}
impl Options {
    fn read(args: &Value) -> Result<Self> {
        let shots = number(args, "shots", 3, 0, 24)? as u32;
        Ok(Self {
            runs: number(args, "runs", 1000, 1, 10000)? as u32,
            seed: number(args, "seed", 42, 0, u32::MAX.into())?,
            budget: number(args, "budget", 400, 1, 4000)? as u32,
            shots: if boolean(args, "capture", cfg!(feature = "render"))? {
                shots
            } else {
                0
            },
            fix: boolean(args, "fix", true)?,
        })
    }
}

pub fn cli(op: &str, root: &Path, args: &[String]) -> Result<Value> {
    let mut args = args.iter();
    let mut req = json!({});
    if op == "autoplay" {
        while let Some(opt) = args.next() {
            match opt.as_str() {
                "--no-capture" => req["capture"] = json!(false),
                "--no-fix" => req["fix"] = json!(false),
                "--runs" | "--shots" | "--budget" | "--seed" => {
                    req[&opt[2..]] = json!(
                        args.next()
                            .ok_or("missing numeric argument")?
                            .parse::<u64>()?
                    )
                }
                _ => return Err(format!("unexpected autoplay option {opt}").into()),
            }
        }
        return call(root, "autoplay", &req);
    }
    req["run_id"] = json!(args.next().ok_or("missing run id")?);
    req["index"] = json!(args.next().ok_or("missing failure index")?.parse::<u32>()?);
    let mut watch = false;
    while let Some(opt) = args.next() {
        match opt.as_str() {
            "--no-capture" => req["capture"] = json!(false),
            "--watch" => watch = true,
            "--tick" => req["tick"] = json!(args.next().ok_or("missing tick")?.parse::<u32>()?),
            _ => return Err(format!("unexpected replay option {opt}").into()),
        }
    }
    if op == "autoplay-frame" || watch {
        return evidence::display(root, &req, watch);
    }
    call(root, "reproduce_failure", &req)
}

fn independent_search(game: &Game, budget: u32) -> search::Search {
    let mut blind = game.clone();
    blind.replay = Replay::default();
    blind.scenarios.clear();
    search::discover(&blind, budget)
}

pub fn call(root: &Path, op: &str, args: &Value) -> Result<Value> {
    if op == "reproduce_failure" {
        return evidence::reproduce(root, args);
    }
    if op != "autoplay" || args.get("candidate").is_some() {
        return Err("autoplay requires an active project".into());
    }
    let options = Options::read(args)?;
    let started = Instant::now();
    let (id, revision) = project::select(root, args)?;
    let game = &revision.game;
    validate::ensure(root, game)?;
    // Freeze the source before search. Edits made while a run is in flight
    // must not discard evidence or move it to a different version.
    let store = evidence::Store::create(root, &id)?;
    let mut warnings = vec![];
    let regression = match validate::complete(root, game) {
        Ok(_) => true,
        Err(e) => {
            warnings.push(format!("기존 승리 경로 또는 회귀 테스트 실패 · {e}"));
            false
        }
    };
    // The planner never receives authored inputs, even on a search timeout.
    let found = independent_search(game, options.budget);
    let mut base = found.steps;
    let discovered = found.won && !base.is_empty() && probe::run(game, &base).phase == "won";
    let source = if discovered {
        "search"
    } else if !game.replay.steps.is_empty() && probe::run(game, &game.replay.steps).phase == "won" {
        warnings.push(
            "탐색 예산 안에 새 경로를 찾지 못해 기존 성공 리플레이를 변형했습니다.".to_owned(),
        );
        base.clone_from(&game.replay.steps);
        "authored"
    } else {
        warnings.push(
            "완주 경로 미확보. 부분 경로의 실패만으로 진행 불가능을 확정할 수 없습니다.".to_owned(),
        );
        if base.is_empty() {
            base.push(Step {
                ticks: 1,
                input: sim::Controls {
                    start: true,
                    ..Default::default()
                },
            });
        }
        "partial"
    };
    let baseline = probe::run(game, &base);
    let search = json!({"won":discovered,"method":found.method,"objective":found.objective,
        "evaluations":found.evaluations,"budget":options.budget,"source":source,
        "ticks":baseline.tick,"phase":baseline.phase,"digest":baseline.digest});
    let suite = suite::generate(game, &base, &options)?;
    let before = suite::evaluate(game, &suite)?;
    let summary = suite::summary(&suite, &before);
    let timings = suite::timings(&suite, &before);
    let unique = suite
        .iter()
        .map(|t| crate::hash(&serde_json::to_vec(&t.steps).unwrap()))
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    if unique < suite.len() {
        warnings.push(format!("결정적 입력 {}회 중 서로 다른 입력은 {unique}개입니다. 통과율은 반복을 포함한 실행 횟수 기준입니다.",suite.len()));
    }
    let mut details = json!({"schema":1,"title":game.title,"project":std::path::absolute(root)?,
        "revision":id,"run_id":store.id,"runs":options.runs,"seed":options.seed,"program":std::env::current_exe()?,
        "report":std::path::absolute(store.dir.join("report.html"))?,
        "unique_inputs":unique,"search":search,"regression":regression,"summary":summary,"timings":timings});
    let fix = if options.fix {
        match repair::suggest(root, &id, game, &base, &suite, &before, &mut warnings) {
            Ok(candidate) => candidate,
            Err(e) => {
                warnings.push(format!("수정 후보 검증 또는 저장 실패 · {e}"));
                None
            }
        }
    } else {
        None
    };
    details["fix"] = fix
        .as_ref()
        .map(|f| f.report.clone())
        .unwrap_or(Value::Null);
    let solution = Replay {
        steps: base,
        expect: vec![],
        phase: baseline.phase.clone(),
    };
    store.write("solution.json", &solution)?;
    let failures = store.record(
        game,
        &suite,
        &before,
        fix.as_ref().map(|f| f.after.as_slice()),
        &options,
        &mut warnings,
    )?;
    if !project::load(root).is_ok_and(|(current, _)| current == id) {
        warnings
            .push("실행 중 프로젝트가 변경됐습니다. 결과는 시작 시 리비전에 해당합니다.".into());
    }
    details["warnings"] = json!(warnings);
    details["failures"] = json!(failures);
    details["elapsed_ms"] = json!(started.elapsed().as_millis());
    details["screenshots"] = json!(failures.iter().filter(|f| f["image"].is_string()).count());
    details["confirmed"] = json!(failures.iter().filter(|f| f["confirmed"] == true).count());
    details["first_failure"] = failures.first().cloned().unwrap_or(Value::Null);
    store.write("report.json", &details)?;
    fs::write(store.dir.join("report.html"), report::html(&details)?)?;
    // Keep stdio and MCP responses bounded. Full evidence is linked from the HTML.
    details.as_object_mut().unwrap().remove("failures");
    Ok(details)
}
