//! Read-only, paired comparisons. Only the original revision generates input.
//! A provider may request a diagnostic, never supply a score or an expected result.
use super::*;
use crate::{assets, hash, sim::Action};
use serde::Deserialize;
use std::collections::BTreeMap;

/// An empty list means the provider did not ask for an additional test.
pub fn check_probe(extra: &[Step]) -> Result<()> {
    if extra.len() > 128 || extra.iter().map(|s| u64::from(s.ticks)).sum::<u64>() > 1800 {
        return Err("probe exceeds 128 segments or 1800 ticks".into());
    }
    for (index, step) in extra.iter().enumerate() {
        let c = &step.input;
        if step.ticks == 0
            || !(-1.0..=1.0).contains(&c.x)
            || !(-1.0..=1.0).contains(&c.y)
            || !(-360.0..=360.0).contains(&c.turn)
            || !(-180.0..=180.0).contains(&c.look)
            || c.aim_yaw.is_some_and(|yaw| !(-360.0..=360.).contains(&yaw))
            || !(-1..=1).contains(&c.rotate)
            || !(-1..=1).contains(&c.zoom)
            || c.button.len() > 128
            || c.button.chars().any(char::is_control)
            || c.retry
            || matches!(c.button.as_str(), "retry" | "retry_seed")
            || (c.start || c.button == "start") != (index == 0)
        {
            return Err(format!(
                "invalid probe segment {index}: begin with start, use bounded controls and no retry"
            )
            .into());
        }
    }
    Ok(())
}

fn check_buttons(game: &Game, steps: &[Step]) -> Result<()> {
    for step in steps {
        let action = &step.input.button;
        if !action.is_empty()
            && !game.ui.iter().any(|w| w.action == *action)
            && !(game.mechanic == "survival" && crate::sim::survival::button(action))
        {
            return Err(format!("unknown probe button {action:?}").into());
        }
    }
    Ok(())
}

pub fn probe_test(root: &Path, revision: &str, extra: &[Step]) -> Result<Value> {
    check_probe(extra)?;
    if extra.is_empty() {
        return Err("probe requires an input".into());
    }
    let pin = json!({"revision":revision});
    let (_, original) = project::select(root, &pin)?;
    validate::ensure(root, &original.game)?;
    check_buttons(&original.game, extra)?;
    let out = probe::run(&original.game, extra);
    project::select(root, &pin)?;
    Ok(
        json!({"revision":revision, "steps":extra.len(), "ticks":out.tick,
        "input_hash":hash(&serde_json::to_vec(extra)?),"passed":suite::passed(&out), "outcome":out}),
    )
}

#[derive(Deserialize)]
struct Record {
    index: usize,
    mutation: String,
    site: usize,
    offset: i32,
    exploration: bool,
    input_hash: String,
    before: Outcome,
}

struct Evidence {
    solution: Replay,
    baseline: Outcome,
    independent: bool,
    cases: Vec<Trial>,
    before: Vec<Outcome>,
    summary: Value,
}

impl Evidence {
    fn load(root: &Path, run: &str, revision: &str, game: &Game) -> Result<Self> {
        if run.len() != 32 || !run.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid AutoPlay run id".into());
        }
        let read = |file: &str| -> Result<Vec<u8>> {
            let path =
                assets::local_file(root, &format!(".rengine/autoplay/{run}/{file}"), ".rengine")?;
            Ok(fs::read(path)?)
        };
        let manifest: Value = serde_json::from_slice(&read("manifest.json")?)?;
        let report: Value = serde_json::from_slice(&read("report.json")?)?;
        let trials = read("trials.json")?;
        if manifest["run_id"] != run
            || manifest["revision"] != revision
            || manifest["trials"] != hash(&trials)
            || hash(&read("source.json")?) != revision
            || report["run_id"] != run
            || report["revision"] != revision
            || report["schema"] != 1
        {
            return Err("AutoPlay evidence changed or belongs to another revision".into());
        }
        let options = Options::read(&json!({"seed":report["seed"],"runs":report["runs"],
            "budget":report["search"]["budget"], "capture":false,"fix":false}))?;
        let solution: Replay = serde_json::from_slice(&read("solution.json")?)?;
        if solution.steps.is_empty() || !solution.expect.is_empty() {
            return Err("invalid AutoPlay solution".into());
        }
        let baseline = probe::run(game, &solution.steps);
        let search = &report["search"];
        if baseline.phase != solution.phase
            || search["phase"] != baseline.phase
            || search["digest"] != baseline.digest
            || search["ticks"] != baseline.tick
        {
            return Err("original solution outcome drift".into());
        }
        let independent =
            search["source"] == "search" && search["won"] == true && baseline.phase == "won";
        if independent {
            // An altered report cannot promote the authored fallback to an
            // independent victory, even when both runs end on the same screen.
            let found = independent_search(game, options.budget);
            if !found.won
                || serde_json::to_vec(&found.steps)? != serde_json::to_vec(&solution.steps)?
            {
                return Err("independent AutoPlay solution drift".into());
            }
        }
        let records: Vec<Record> = serde_json::from_slice(&trials)?;
        let cases = suite::generate(game, &solution.steps, &options)?;
        if records.len() != cases.len() {
            return Err("stored AutoPlay trial count mismatch".into());
        }
        for (i, (t, r)) in cases.iter().zip(&records).enumerate() {
            if r.index != i + 1
                || r.input_hash != hash(&serde_json::to_vec(&t.steps)?)
                || r.site != t.site + 1
                || r.mutation != t.mutation
                || r.offset != t.offset
                || r.exploration != t.exploration
            {
                return Err(format!("AutoPlay input drift at test {}", i + 1).into());
            }
        }
        let before = suite::evaluate(game, &cases)?;
        for (o, r) in before.iter().zip(records) {
            if r.before != *o {
                return Err(format!("AutoPlay outcome drift at test {}", r.index).into());
            }
        }
        let summary = suite::summary(&cases, &before);
        if report["summary"] != summary {
            return Err("AutoPlay summary drift".into());
        }
        Ok(Self {
            solution,
            baseline,
            independent,
            cases,
            before,
            summary,
        })
    }
}

// The orchestration layer separately checks each requested edit. Here we
// verify the resulting data, including edits from the built-in local repair.
fn preserves_objectives(source: &Game, candidate: &Game) -> bool {
    if candidate.mode != source.mode
        || candidate.mechanic != source.mechanic
        || candidate.time_limit != source.time_limit
        || candidate.health != source.health
        || candidate.speed != source.speed
        || candidate.stream_radius != source.stream_radius
        || json!(source.replay) != json!(candidate.replay)
        || json!(source.scenarios) != json!(candidate.scenarios)
        || source.rules.len() != candidate.rules.len()
    {
        return false;
    }
    let mut rules = candidate.rules.clone();
    for (old, new) in source.rules.iter().zip(&mut rules) {
        if old.after != new.after {
            let gate = old.on == "tick"
                && old.once
                && old.every == 0
                && old
                    .actions
                    .iter()
                    .all(|a| matches!(a, Action::Set { .. } | Action::Message { .. }))
                && old.actions.iter().any(|a| {
                    matches!(a,Action::Set{flag}
                    if source.rules.iter().any(|r|r.on=="button" && r.requires==*flag))
                });
            if !gate || new.after > old.after || old.after - new.after > 6 {
                return false;
            }
            new.after = old.after;
        }
    }
    if json!(source.rules) != json!(rules) {
        return false;
    }
    let mut actors: BTreeMap<_, _> = candidate
        .actors
        .iter()
        .map(|a| (a.id.as_str(), a))
        .collect();
    for old in &source.actors {
        let Some(a) = actors.remove(old.id.as_str()) else {
            return false;
        };
        if a.kind != old.kind
            || a.tags != old.tags
            || a.zone != old.zone
            || a.path != old.path
            || a.speed != old.speed
            || (a.pos != old.pos && !matches!(a.kind.as_str(), "player" | "solid"))
            || (a.size != old.size && !matches!(a.kind.as_str(), "exit" | "npc"))
        {
            return false;
        }
    }
    actors.values().all(|a| a.kind == "solid")
}

#[derive(Default)]
struct Changes {
    gains: usize,
    regressions: usize,
    new_issues: usize,
    resolved: usize,
    additional_defeats: usize,
}
impl Changes {
    fn add(&mut self, before: &Outcome, after: &Outcome, eligible: bool) {
        let passed = suite::passed;
        if eligible && !passed(before) && passed(after) {
            self.gains += 1;
        }
        // An incomplete attempt may now produce an explicit defeat rather
        // than silently ignoring an incorrect button. Report it separately.
        // An early defeat must not "resolve" an issue by ending a test.
        let new_defeat = before.phase != "lost" && after.phase == "lost";
        self.additional_defeats += usize::from(new_defeat);
        let regression = (passed(before) && !passed(after))
            || (before.phase == "won" && after.phase != "won")
            || (new_defeat && !before.issues.is_empty());
        self.regressions += usize::from(regression);
        let new = after.issues.iter().any(|issue| {
            !before.issues.iter().any(|old| {
                old.kind == issue.kind
                    && old.actor == issue.actor
                    && (!issue.actor.is_empty()
                        || old.position.map(|x| (x / 2.).round() as i32)
                            == issue.position.map(|x| (x / 2.).round() as i32))
            })
        });
        self.new_issues += usize::from(new);
        if !regression
            && !before.issues.is_empty()
            && after.issues.is_empty()
            && (before.phase == after.phase || passed(after))
        {
            self.resolved += 1;
        }
    }
}

/// Compare a saved run and a child revision without modifying either. Engine
/// drift is an error, a faithfully measured but unsafe/no-op edit a rejection.
pub fn compare(root: &Path, run_id: &str, candidate: &str, extra: &[Step]) -> Result<Value> {
    check_probe(extra)?;
    let (id, original) = project::load(root)?;
    let pinned = json!({"candidate":candidate});
    let (_, proposed) = project::select(root, &pinned)?;
    if proposed.previous != id || original.number.checked_add(1) != Some(proposed.number) {
        return Err("comparison requires a candidate derived from the active source".into());
    }
    let a = &original.game;
    let b = &proposed.game;
    validate::ensure(root, a)?;
    validate::ensure(root, b)?;
    check_buttons(a, extra)?;
    check_buttons(b, extra)?;
    let evidence = Evidence::load(root, run_id, &id, a)?;
    let after = suite::evaluate(b, &evidence.cases)?;
    let mut changes = Changes::default();
    for ((test, old), new) in evidence.cases.iter().zip(&evidence.before).zip(&after) {
        changes.add(old, new, !test.exploration);
    }
    // Provider-selected samples must not change the denominator of a run.
    let probe = if extra.is_empty() {
        Value::Null
    } else {
        let old = probe::run(a, extra);
        let new = probe::run(b, extra);
        changes.add(&old, &new, true);
        json!({"input_hash":hash(&serde_json::to_vec(extra)?),"before":old,"after":new})
    };
    let baseline = probe::run(b, &evidence.solution.steps);
    let baseline_won = evidence.independent && suite::passed(&baseline);
    let preserved = preserves_objectives(a, b);
    let original_checks = validate::complete(root, a);
    let candidate_checks = validate::complete(root, b);
    let regression = original_checks.is_ok() && candidate_checks.is_ok();
    let improved = changes.gains > 0 || changes.resolved > 0;
    let accepted = preserved
        && regression
        && baseline_won
        && changes.regressions == 0
        && changes.new_issues == 0
        && improved;
    let reason = if !preserved {
        "원본의 필수 목표, 규칙, 정답 입력 또는 회귀 조건이 바뀌었습니다.".into()
    } else if let Err(e) = original_checks {
        format!("원본 회귀 검증 실패 · {e}")
    } else if let Err(e) = candidate_checks {
        format!("후보 회귀 검증 실패 · {e}")
    } else if !evidence.independent {
        "원본의 독립 완주 경로가 없어 개선을 판정할 수 없습니다.".into()
    } else if !baseline_won {
        "후보가 원본의 독립 완주 입력을 문제 없이 통과하지 못했습니다.".into()
    } else if changes.regressions > 0 || changes.new_issues > 0 {
        format!(
            "성공 경로 손실 또는 추가 패배 {}건, 새 이상 징후 {}건",
            changes.regressions, changes.new_issues
        )
    } else if !improved {
        "같은 입력에서 추가 성공이나 해소된 이상 징후가 없습니다.".into()
    } else {
        format!(
            "동일 입력에서 추가 성공 {}건, 이상 징후 해소 {}건",
            changes.gains, changes.resolved
        )
    };
    // Recheck both handles after running potentially long simulations.
    project::select(root, &json!({"revision":id}))?;
    project::select(root, &pinned)?;
    Ok(json!({"revision":id,"candidate":candidate,"run_id":run_id,
        "accepted":accepted,"reason":reason,"runs":evidence.cases.len(),
        "before":evidence.summary,"after":suite::summary(&evidence.cases,&after),
        "gains":changes.gains,"regressions":changes.regressions,"new_issues":changes.new_issues,
        "resolved":changes.resolved,"additional_defeats":changes.additional_defeats,
        "probe":probe,"regression":regression,
        "preserved":preserved,"independent":evidence.independent,"baseline_won":baseline_won,
        "baseline":{"before":evidence.baseline.phase,"after":baseline.phase}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root =
                std::env::temp_dir().join(format!("re-paired-{}-{nonce}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn start() -> Step {
        Step {
            input: sim::Controls {
                start: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn survival_probe_replays_the_default_hud_and_bounds_camera_controls() {
        let game = crate::template::create("survival", 1).unwrap();
        let steps = &game.replay.steps;
        check_probe(steps).unwrap();
        check_buttons(&game, steps).unwrap();
        assert!(check_buttons(&Game::default(), steps).is_err());
        for input in [
            sim::Controls {
                aim_yaw: Some(f32::NAN),
                ..Default::default()
            },
            sim::Controls {
                aim_yaw: Some(361.),
                ..Default::default()
            },
            sim::Controls {
                rotate: 2,
                ..Default::default()
            },
            sim::Controls {
                zoom: -2,
                ..Default::default()
            },
        ] {
            assert!(check_probe(&[start(), Step { ticks: 1, input }]).is_err());
        }
        let mut row = Step::default();
        row.input.button = "slot.8".into();
        assert!(check_buttons(&game, &[row]).is_err());
        let temp = Temp::new();
        let revision = project::init(&temp.0, game.clone()).unwrap();
        let replay = probe_test(&temp.0, &revision, steps).unwrap();
        assert_eq!(replay["outcome"]["phase"], "won");
        assert_eq!(replay["outcome"]["score"], 500);
    }

    #[test]
    fn bounded_probes_have_to_replay_against_the_right_source() {
        let temp = Temp::new();
        let root = &temp.0;
        let rev = project::init(root, crate::template::create("topdown", 1).unwrap()).unwrap();
        assert!(check_probe(&[]).is_ok());
        assert!(check_probe(&vec![start(); 129]).is_err());
        let mut step = Step {
            ticks: 1799,
            ..Default::default()
        };
        assert!(check_probe(&[start(), step.clone()]).is_ok());
        step.ticks = u32::MAX;
        assert!(check_probe(&[start(), step.clone()]).is_err());
        step.ticks = 1;
        step.input.x = f32::NAN;
        assert!(check_probe(&[start(), step.clone()]).is_err());
        step.input = sim::Controls {
            button: "missing".into(),
            ..Default::default()
        };
        assert!(probe_test(root, &rev, &[start(), step]).is_err());
        assert!(probe_test(root, "stale", &[start()]).is_err());
        let probe = probe_test(root, &rev, &[start()]).unwrap();
        assert_eq!(probe["outcome"]["phase"], "playing");
        assert_eq!(probe["ticks"], 1);
    }

    #[test]
    fn paired_trials_improve_an_exit_without_publishing_or_changing_inputs() {
        let temp = Temp::new();
        let root = &temp.0;
        let rev = project::init(root, crate::template::create("topdown", 1).unwrap()).unwrap();
        let report = call(
            root,
            "autoplay",
            &json!({"runs":36,"seed":174,"fix":false,"capture":false}),
        )
        .unwrap();
        let run = report["run_id"].as_str().unwrap();
        let candidate = |size: f32| {
            let ops = json!([{"op":"set","collection":"actors","id":"gate","path":"/size","value":[size,3.,1.]}]);
            project::plan(root,&json!({"base_revision":rev,"operations":ops})).unwrap()["candidate"].as_str().unwrap().to_owned()
        };
        let wider = candidate(1.1);
        let test = compare(root, run, &wider, &[start()]).unwrap();
        assert_eq!(test["accepted"], true, "{test}");
        assert_eq!(test["before"], report["summary"]);
        assert_eq!(test["runs"], 36);
        assert!(test["gains"].as_u64().unwrap() > 0);
        assert_eq!(test["probe"]["before"]["phase"], "playing");
        assert_eq!(test["probe"]["after"]["phase"], "playing");
        assert_eq!(test["probe"]["after"]["tick"], 1);
        assert_ne!(
            test["probe"]["before"]["digest"],
            test["probe"]["after"]["digest"]
        );
        let smaller = compare(root, run, &candidate(0.12), &[]).unwrap();
        assert_eq!(smaller["accepted"], false);
        assert!(!smaller["baseline_won"].as_bool().unwrap());
        assert_eq!(project::load(root).unwrap().0, rev);
        project::commit(root, &json!({"candidate":wider})).unwrap();
        assert!(compare(root, run, &wider, &[]).is_err());
    }

    #[test]
    fn rejects_modified_inputs_and_weakened_regression_conditions() {
        let temp = Temp::new();
        let root = &temp.0;
        let rev = project::init(root, crate::template::create("topdown", 1).unwrap()).unwrap();
        let result = call(
            root,
            "autoplay",
            &json!({"runs":12,"capture":false,"fix":false}),
        )
        .unwrap();
        let run = result["run_id"].as_str().unwrap();
        let plan = project::plan(
            root,
            &json!({"base_revision":rev,"operations":[
                {"op":"set","path":"/replay/expect","value":[]}
            ]}),
        )
        .unwrap();
        let candidate = plan["candidate"].as_str().unwrap();
        let result = compare(root, run, candidate, &[]).unwrap();
        assert_eq!(result["preserved"], false);
        assert_eq!(result["accepted"], false);
        let dir = root.join(".rengine/autoplay").join(run);
        // A self-consistent but stale cache must also match regenerated
        // controls and actual outcomes, not just the enclosing file hash.
        let mut records: Value =
            serde_json::from_slice(&fs::read(dir.join("trials.json")).unwrap()).unwrap();
        let mut manifest: Value =
            serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        let mut replace_records = |data: &Value| {
            let bytes = serde_json::to_vec(data).unwrap();
            manifest["trials"] = json!(hash(&bytes));
            fs::write(dir.join("trials.json"), bytes).unwrap();
            fs::write(
                dir.join("manifest.json"),
                serde_json::to_vec(&manifest).unwrap(),
            )
            .unwrap();
        };
        let original = records[0].clone();
        records[0]["before"]["digest"] = json!("stale");
        replace_records(&records);
        assert!(
            compare(root, run, candidate, &[])
                .unwrap_err()
                .to_string()
                .contains("outcome drift")
        );
        records[0]["input_hash"] = json!("stale");
        replace_records(&records);
        assert!(
            compare(root, run, candidate, &[])
                .unwrap_err()
                .to_string()
                .contains("input drift")
        );
        records[0] = original;
        replace_records(&records);
        let path = dir.join("solution.json");
        let mut replay: Replay = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        replay.steps[0].input.fire = true;
        fs::write(path, serde_json::to_vec(&replay).unwrap()).unwrap();
        assert!(compare(root, run, candidate, &[]).is_err());
    }

    #[test]
    fn a_defeat_cannot_hide_a_collision() {
        let mut g = crate::template::create("topdown", 1).unwrap();
        g.actors.push(crate::model::Actor {
            id: "crate".into(),
            kind: "solid".into(),
            ..Default::default()
        });
        let collision = probe::run(&g, &[start()]);
        assert!(!collision.issues.is_empty());
        g.actors.pop();
        let fixed = probe::run(&g, &[start()]);
        let mut paired = Changes::default();
        paired.add(&collision, &fixed, false);
        assert_eq!(paired.resolved, 1);
        let mut lost = fixed.clone();
        lost.phase = "lost".into();
        paired.add(&collision, &lost, false);
        assert_eq!(paired.resolved, 1);
        assert_eq!(paired.regressions, 1);
        paired.add(&fixed, &collision, false);
        assert_eq!(paired.new_issues, 1);
    }
}
