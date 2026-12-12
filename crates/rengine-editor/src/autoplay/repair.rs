//! Bounded, reversible edits. Never change win/lose actions, damage, score,
//! required events, recorded input or any authored regression scenario.
use super::*;
use crate::sim::Action;
use suite::passed;
mod boundary;

pub(super) struct Suggestion {
    pub report: Value,
    pub after: Vec<Outcome>,
}

fn propose(game: &Game, before: &[Outcome]) -> Option<(String, Vec<Value>)> {
    let player = game.actors.iter().find(|a| a.kind == "player")?;
    let axes = if game.is_3d() { [0, 2] } else { [0, 1] };
    // Only move the spawn when it is *already inside* a static solid.
    // Ignore distant collision probes and do not edit level geometry.
    for issue in before
        .iter()
        .flat_map(|o| &o.issues)
        .filter(|i| i.kind == "collision")
    {
        let Some(wall) = game.actor(&issue.actor) else {
            continue;
        };
        if wall.kind != "solid" || !wall.path.is_empty() || wall.tags.iter().any(|t| t == "hidden")
        {
            continue;
        }
        let gap =
            |a: usize| (wall.size[a] + player.size[a]) * 0.5 - (player.pos[a] - wall.pos[a]).abs();
        if !(0..if game.is_3d() { 3 } else { 2 }).all(|a| gap(a) > 0.0001) {
            continue;
        }
        let axis = axes
            .into_iter()
            .min_by(|a, b| gap(*a).total_cmp(&gap(*b)))?;
        if gap(axis) > 1. {
            continue;
        }
        let mut pos = player.pos;
        pos[axis] += (gap(axis) + 0.005)
            * if player.pos[axis] >= wall.pos[axis] {
                1.
            } else {
                -1.
            };
        return Some((
            format!("시작 위치를 {} 경계 밖으로 이동", wall.id),
            vec![
                json!({"op":"set","collection":"actors","id":player.id,"path":"/pos","value":pos}),
            ],
        ));
    }
    // Let a gated button respond up to 100 ms earlier without accepting wrong
    // answers, changing the time limit or skipping the observation sequence.
    for (i, rule) in game.rules.iter().enumerate() {
        if rule.on=="tick" && rule.once && rule.after>12 && rule.every==0
            && rule.actions.iter().any(|op|matches!(op,Action::Set{flag} if game.rules.iter().any(|r|r.on=="button" && r.requires==*flag)))
            && rule.actions.iter().all(|a|matches!(a,Action::Set{..}|Action::Message{..})){
            let previous=game.rules.iter().filter(|r|r.on=="tick" && r.after<rule.after)
                .map(|r|r.after).max().unwrap_or(0);
            let earlier=(rule.after-6).max(previous+1);
            if earlier<rule.after{
                return Some((format!("버튼 입력 시작을 {}틱 앞당김",rule.after-earlier),
                    vec![json!({"op":"set","path":format!("/rules/{i}/after"),"value":earlier})]));
            }
        }
    }
    if !game.mechanic.is_empty() {
        return None;
    }
    let mut edits = vec![];
    let interact = game.rules.iter().any(|r| r.on == "interact");
    for a in &game.actors {
        if a.kind != "exit"
            && !(interact
                && a.kind == "npc"
                && game
                    .rules
                    .iter()
                    .any(|r| r.on == "interact" && r.source == a.id))
        {
            continue;
        }
        // Actor extent is also the interaction volume and visual scale.
        let mut size = a.size;
        for axis in axes {
            // Thin triggers need at least one simulation step of margin on each
            // side. Cap extra reach so a distant exit cannot be activated early.
            let minimum = if a.kind == "exit" {
                2. * game.speed / sim::HZ as f32
            } else {
                0.
            };
            size[axis] += (size[axis] * 0.2).max(minimum).min(0.5);
        }
        edits.push(json!({"op":"set","collection":"actors","id":a.id,"path":"/size","value":size}));
    }
    let boundary = boundary::guards(game, before);
    let name = if let Some(guards) = boundary {
        let name = if edits.is_empty() {
            "이탈 지점에 안전벽 추가"
        } else {
            "이탈 지점에 안전벽 추가 및 상호작용 범위 조정"
        };
        edits.extend(guards);
        name
    } else if interact {
        "의뢰인과 출구의 수평 크기 확대 (축당 최대 0.5)"
    } else {
        "출구에 이동 한 틱의 여유 추가 (축당 최대 0.5)"
    };
    if edits.is_empty() || edits.len() > 8 {
        return None;
    }
    Some((name.into(), edits))
}

pub(super) fn suggest(
    root: &Path,
    id: &str,
    game: &Game,
    base: &[Step],
    cases: &[Trial],
    before: &[Outcome],
    warnings: &mut Vec<String>,
) -> Result<Option<Suggestion>> {
    if before.iter().all(passed) {
        return Ok(None);
    }
    let Some((name, ops)) = propose(game, before) else {
        return Ok(None);
    };
    let candidate = crate::edit::apply(root, game, &json!(ops))?;
    let checks = validate::check(root, &candidate);
    if !checks.is_empty() {
        warnings.push(format!("수정안 유효성 검사 실패 · {}", checks.join(" / ")));
        return Ok(None);
    }
    let regression = validate::complete(root, &candidate);
    let base_won = passed(&probe::run(&candidate, base));
    let after = suite::evaluate(&candidate, cases)?;
    let mut gains = 0;
    let mut losses = 0;
    let mut new_issues = 0;
    let mut prevented_escapes = 0;
    for ((t, b), a) in cases.iter().zip(before).zip(&after) {
        if b.issues.iter().any(|i| i.kind == "out_of_bounds") && a.issues.is_empty() {
            prevented_escapes += 1;
        }
        if !t.exploration && !passed(b) && passed(a) {
            gains += 1;
        }
        if passed(b) && !passed(a) {
            losses += 1;
        }
        if a.issues.iter().any(|issue| {
            !b.issues
                .iter()
                .any(|old| old.kind == issue.kind && old.actor == issue.actor)
        }) {
            new_issues += 1;
        }
    }
    let reason = if let Err(e) = &regression {
        format!("기존 회귀 테스트 실패 · {e}")
    } else if !base_won {
        "기준 경로 완주 실패".into()
    } else if losses > 0 || new_issues > 0 {
        format!("기존 성공 중 {losses}건 실패, 새 이상 징후 {new_issues}건")
    } else if gains == 0 && prevented_escapes == 0 {
        "변형 입력의 통과 횟수가 늘지 않았습니다.".into()
    } else {
        format!(
            "동일 입력에서 추가로 {gains}건 통과했습니다. 맵 이탈 {prevented_escapes}건을 해소하고 기존 성공과 회귀 검사를 유지했습니다."
        )
    };
    let accepted = base_won
        && losses == 0
        && new_issues == 0
        && (gains > 0 || prevented_escapes > 0)
        && regression.is_ok();
    // Only publish a passing candidate for review. No active revision is changed.
    let hash = if accepted {
        let plan = project::plan(root, &json!({"base_revision":id,"operations":ops}))?;
        if plan["valid"] != true {
            return Err("candidate validation changed".into());
        }
        plan["candidate"].clone()
    } else {
        Value::Null
    };
    let report = json!({"name":name,"summary":suite::summary(cases,&after),"timings":suite::timings(cases,&after),
        "candidate":hash,"accepted":accepted,"applied":false,"operations":ops,"reason":reason,
        "gains":gains,"regressions":losses,"new_issues":new_issues,"prevented_escapes":prevented_escapes,"runs":cases.len()});
    Ok(Some(Suggestion { report, after }))
}
