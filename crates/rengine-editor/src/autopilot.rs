//! Bounded, opt-in autonomous editing. The coordinator owns the revision
//! and cancellation checks. External providers never receive a write handle.
mod cli;
mod journal;
mod live;
mod protocol;
mod report;
#[cfg(test)]
mod tests;

use crate::{
    Result, autoplay, design,
    model::Game,
    project,
    provider::{Mode, Provider, Settings},
    required, sim,
};
pub use cli::cli;
use journal::Journal;
pub use journal::{cancel, status};
use protocol::{Choice, Diagnosis, Proposal, Review, explanation, request};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

type Ask<'a> = dyn FnMut(Provider, &str, &[PathBuf], &dyn Fn() -> bool) -> Result<String> + 'a;

pub fn run(root: &Path, design: Option<&Path>, settings: Settings) -> Result<Value> {
    run_with(
        root,
        design,
        settings,
        &mut |provider, prompt, frames, stop| provider.ask(prompt, frames, stop),
    )
}

fn run_with(
    root: &Path,
    design: Option<&Path>,
    settings: Settings,
    ask: &mut Ask<'_>,
) -> Result<Value> {
    settings.validate()?;
    let root = std::path::absolute(root)?;
    if design.is_some() {
        if root.join("game.json").try_exists()? {
            return Err("select a new project folder for --design".into());
        }
        fs::create_dir_all(&root)?;
    } else if !root.join("game.json").is_file() {
        return Err("open a game or specify --design".into());
    }
    let mut log = Journal::open(&root, settings)?;
    let result = execute(&root, design, settings, &mut log, ask);
    match result {
        Ok(reason) => log.finish("completed", &reason),
        Err(_) if log.cancelled() => log.finish(
            "stopped",
            "사용자가 중단했습니다. 이미 검증하고 적용한 변경은 유지됩니다.",
        ),
        Err(error) => {
            let info = error.to_string().chars().take(2000).collect::<String>();
            log.finish("failed", &info)?;
            Err(error)
        }
    }
}

struct Snapshot {
    active: String,
    docs: Value,
    original: Game,
}
impl Snapshot {
    fn check(&self, root: &Path, log: &Journal) -> Result<()> {
        log.check()?;
        if project::load(root)?.0 != self.active || project::docs(root)? != self.docs {
            return Err("게임 또는 기획서가 실행 중 변경되었습니다. 새로 검사하세요.".into());
        }
        Ok(())
    }
    // Per-run bounds prevent a succession of small edits drifting too far
    // from the authored level, even when every single step passes replay.
    fn within_limits(&self, candidate: &Game) -> bool {
        let map: std::collections::BTreeMap<_, _> =
            candidate.actors.iter().map(|a| (&a.id, a)).collect();
        self.original.actors.iter().all(|a| {
            map.get(&a.id).is_some_and(|b| {
                (0..3).all(|i| {
                    (b.size[i] - a.size[i]).abs() <= 0.5001 && (b.pos[i] - a.pos[i]).abs() <= 1.006
                })
            })
        }) && self
            .original
            .rules
            .iter()
            .zip(&candidate.rules)
            .all(|(a, b)| a.after.abs_diff(b.after) <= 6)
    }
}

fn meets(summary: &Value, target: u32) -> bool {
    let n = summary["variants"].as_u64().unwrap_or(0);
    n > 0
        && summary["passed"].as_u64().unwrap_or_default() * 100 >= n * u64::from(target)
        && ["invalid", "collision", "out_of_bounds", "stuck", "blocked"]
            .iter()
            .all(|k| summary[*k] == 0)
}
fn propose(
    root: &Path,
    base: &Snapshot,
    game: &Game,
    ai: &Proposal,
    local: &Value,
) -> Result<(String, Value)> {
    let ops = if ai.choice == Choice::Layout
        && ai.operations.is_empty()
        && local["layout"]
            .as_array()
            .is_some_and(|ops| !ops.is_empty())
    {
        local["layout"].clone()
    } else {
        protocol::operations(ai, game, local)?
    };
    let proposed = crate::edit::apply(root, game, &ops)?;
    if !base.within_limits(&proposed) {
        return Err("실행 시작 시점과 비교해 자동 수정 허용 범위를 초과합니다.".into());
    }
    let plan = project::plan(root, &json!({"base_revision":base.active,"operations":ops}))?;
    if plan["valid"] != true {
        return Err(format!("invalid candidate: {}", plan["diagnostics"]).into());
    }
    let id = required(&plan, "candidate")?;
    if ai.choice == Choice::Local && local["candidate"] != id {
        return Err("local proposal changed".into());
    }
    Ok((id.to_owned(), ops))
}

fn execute(
    root: &Path,
    design: Option<&Path>,
    s: Settings,
    log: &mut Journal,
    ask: &mut Ask<'_>,
) -> Result<String> {
    let mut created = None;
    if let Some(path) = design {
        log.stage(
            "create",
            "기획서를 바탕으로 게임을 제작하고 회귀 조건을 확인합니다.",
        )?;
        let built = design::create_with_provider(path, root, false, s.create, &|| log.cancelled())?;
        let id = required(&built, "revision")?.to_owned();
        created = Some(id.clone());
        let local = built["attempts"] == 0 || built["provider"] == "embedded";
        log.state["unmet"] = built["plan"]["unmet"]
            .as_array()
            .map_or(json!(0), |v| json!(v.len()));
        log.record(if local{None}else{Some(s.create)},"게임을 생성하고 원본 리플레이를 검증했습니다.",
            json!({"revision":id,"provider":built["provider"],"attempts":built["attempts"],"unmet":built["plan"]["unmet"]}))?;
    }
    let (active, initial) = project::load(root)?;
    if created.as_ref().is_some_and(|id| *id != active) {
        return Err("new game changed before testing".into());
    }
    log.state["initial_revision"] = json!(active);
    log.state["revision"] = json!(active);
    let mut base = Snapshot {
        active,
        docs: project::docs(root)?,
        original: initial.game,
    };
    let mut feedback = Value::Null;
    for round in 1..=s.rounds {
        base.check(root, log)?;
        log.state["round"] = json!(round);
        log.state["candidate"] = Value::Null;
        log.state["accepted"] = json!(false);
        let (_, rev) = project::select(root, &json!({"revision":base.active}))?;
        let game = &rev.game;
        let mut episode = if s.live {
            log.state["latest_frame"] = Value::Null;
            log.state["mode"] = json!(s.mode);
            log.state["turns"] = json!(s.turns);
            crate::validate::ensure(root, game)?;
            let result = live::play(root, &base, game, s, log, ask)?;
            base.check(root, log)?;
            Some(result)
        } else {
            None
        };
        log.stage("test", "AutoPlay가 독립 경로를 탐색하고 입력을 변형합니다.")?;
        let run = autoplay::call(
            root,
            "autoplay",
            &json!({"runs":s.runs,"seed":42,"capture":false,"fix":true,"revision":base.active}),
        )?;
        base.check(root, log)?;
        let id = required(&run, "run_id")?;
        log.state["autoplay_report"] = run["report"].clone();
        log.state["summary"] = run["summary"].clone();
        let mut proof = json!({"autoplay":id,"summary":run["summary"],"search":run["search"],"regression":run["regression"],
            "confirmed":run["confirmed"],"unique_inputs":run["unique_inputs"],"target":s.target,"seed":42,
            "timings":run["timings"].as_array().map(|t|t.iter().filter(|v|v["tight"]==true).take(12).collect::<Vec<_>>()),
            "samples":protocol::samples(root,id)?});
        log.record(
            None,
            "원본 테스트 및 실패 재현을 마쳤습니다.",
            proof.clone(),
        )?;
        if run["confirmed"] != run["summary"]["failed"] {
            return Err("일부 실패 입력을 재현하지 못해 자동 수정을 중단했습니다.".into());
        }
        let scene = protocol::game_context(game);
        let frames = episode
            .as_ref()
            .map(|e| e.frames.as_slice())
            .unwrap_or_default();
        let test: Diagnosis = if let Some(e) = &episode {
            proof["live"] = e.summary();
            Diagnosis {
                diagnosis: e.diagnosis.diagnosis.clone(),
                probe: vec![],
            }
        } else {
            log.stage(
                "test",
                "테스트 담당 AI가 실패 원인을 분석하고 추가 입력을 설계합니다.",
            )?;
            request(
                "test",
                &json!({"game":scene,"tests":proof,"feedback":feedback}),
                s.test,
                &[],
                log,
                ask,
            )?
        };
        base.check(root, log)?;
        let diagnosis = explanation(&test.diagnosis)?;
        autoplay::check_probe(&test.probe)?;
        let probe = if test.probe.is_empty() {
            Value::Null
        } else {
            autoplay::probe_test(root, &base.active, &test.probe)?
        };
        proof["diagnosis"] = json!(test);
        proof["probe"] = probe.clone();
        if episode.is_none() {
            log.record(
                Some(s.test),
                diagnosis,
                json!({"input":test.probe,"result":probe}),
            )?;
        }
        let probe_ok = !probe["outcome"]["issues"]
            .as_array()
            .is_some_and(|v| !v.is_empty());
        let original_pass = (run["search"]["won"] == true
            || proof["live"]["outcome"]["phase"] == "won")
            && run["regression"] == true;
        if !original_pass {
            return Ok(
                "기존 회귀 검사나 독립 공략 검증에 실패했습니다. 기준 경로를 검토하세요.".into(),
            );
        }
        if meets(&run["summary"], s.target) && probe_ok && episode.as_ref().is_none_or(|e| e.ok()) {
            log.stage(
                "verify",
                "검증 담당 AI가 목표 달성 여부와 검사 근거를 확인합니다.",
            )?;
            let review: Review = request(
                "verify",
                &json!({"game":scene,"tests":proof,"candidate":null}),
                s.verify,
                frames,
                log,
                ask,
            )?;
            base.check(root, log)?;
            log.record(
                Some(s.verify),
                explanation(&review.reason)?,
                json!({"approved":review.approve}),
            )?;
            if review.approve {
                log.state["goal_met"] = json!(true);
                return Ok("현재 게임이 통과율 목표와 재검증 기준을 충족했습니다.".into());
            }
            feedback = json!({"review":review});
        }
        log.stage(
            "repair",
            "수정 담당 AI가 진단과 이전 검토 의견으로 변경을 제안합니다.",
        )?;
        let mut local = run["fix"].clone();
        if s.live {
            if local.is_null() {
                local = json!({});
            }
            local["layout"] = proof["live"]["layout_operations"].clone();
        }
        let repair: Proposal = request(
            "repair",
            &json!({"game":scene,"tests":proof,"feedback":feedback,
            "local":{"accepted":local["accepted"],"operations":local["operations"],"reason":local["reason"],"summary":local["summary"]}}),
            s.repair,
            frames,
            log,
            ask,
        )?;
        base.check(root, log)?;
        let reason = explanation(&repair.reason)?;
        if repair.choice == Choice::Stop {
            if !repair.operations.is_empty() {
                return Err("stop cannot contain edits".into());
            }
            log.record(Some(s.repair), reason, json!({"choice":"stop"}))?;
            return Ok(format!("수정 제안 종료 · {reason}"));
        }
        let (candidate, ops) = match propose(root, &base, game, &repair, &local) {
            Ok(value) => value,
            Err(e) => {
                base.check(root, log)?;
                let error = e.to_string().chars().take(1000).collect::<String>();
                feedback = json!({"rejected":error,"reason":reason});
                log.record(
                    Some(s.repair),
                    "허용 범위 밖의 변경을 반려했습니다.",
                    feedback.clone(),
                )?;
                continue;
            }
        };
        log.state["candidate"] = json!(candidate);
        log.record(
            Some(s.repair),
            reason,
            json!({"choice":repair.choice,"candidate":candidate,"operations":ops}),
        )?;
        log.stage(
            "verify",
            "동일 입력과 추가 검사로 원본과 수정 후보를 비교합니다.",
        )?;
        let mut comparison = autoplay::compare(root, id, &candidate, &test.probe)?;
        let images = if let Some(e) = &mut episode {
            e.compare(root, log, &candidate, s.mode, &mut comparison)?;
            e.verifier_images()
        } else {
            vec![]
        };
        base.check(root, log)?;
        if comparison["before"] != run["summary"] {
            return Err("original test data changed".into());
        }
        log.record(
            None,
            required(&comparison, "reason")?,
            json!({"comparison":comparison}),
        )?;
        log.stage("verify", "검증 담당 AI가 실제 전후 결과를 검토합니다.")?;
        let review: Review = request(
            "verify",
            &json!({"game":scene,"tests":proof,"candidate":{"operations":ops,"reason":reason},"comparison":comparison}),
            s.verify,
            &images,
            log,
            ask,
        )?;
        base.check(root, log)?;
        let accepted = review.approve && comparison["accepted"] == true;
        log.state["accepted"] = json!(accepted);
        log.record(
            Some(s.verify),
            explanation(&review.reason)?,
            json!({"approved":review.approve,"accepted":accepted}),
        )?;
        feedback = json!({"previous_operations":ops,"engine":comparison["reason"],"review":review,"applied":accepted && s.apply});
        if !accepted {
            continue;
        }
        if !s.apply {
            return Ok("재검증을 통과한 후보를 저장했습니다. 현재 게임은 유지했습니다.".into());
        }
        log.stage("apply", "검증을 통과한 후보를 현재 프로젝트에 적용합니다.")?;
        base.check(root, log)?;
        let published = project::commit(root, &json!({"candidate":candidate}))?;
        base.active = candidate;
        log.state["applied"] = json!(log.state["applied"].as_u64().unwrap_or_default() + 1);
        log.state["revision"] = json!(base.active);
        log.state["summary"] = comparison["after"].clone();
        log.record(
            None,
            "검증된 변경을 적용하고 이전 리비전을 보존했습니다.",
            published,
        )?;
        base.check(root, log)?;
        let clean_probe = !comparison["probe"]["after"]["issues"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        let live_ok = !s.live
            || (comparison["live"]["after"]["phase"] == "won"
                && comparison["live"]["after"]["issues"] == json!([])
                && comparison["live"]["ui_after"] == json!([]));
        if meets(&comparison["after"], s.target) && clean_probe && live_ok {
            log.state["goal_met"] = json!(true);
            return Ok("수정한 게임이 통과율 목표와 재검증 기준을 충족했습니다.".into());
        }
    }
    Ok("라운드 한도에 도달했습니다. 목표 달성 여부와 마지막 검증 결과를 확인하세요.".into())
}
