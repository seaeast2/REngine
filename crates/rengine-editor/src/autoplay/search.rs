//! Bounded best-first search over executable *inputs*. Authored entities and
//! rules propose actions, but only real fixed-step observations award progress.
use crate::{
    model::{Actor, Game},
    navigation,
    sim::{Action, Controls, HZ, Observation, Rule, Simulation, Step},
};
use bevy::math::Vec2;
use serde::Serialize;
use serde_json::json;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
};

#[derive(Serialize)]
pub(super) struct Search {
    pub steps: Vec<Step>,
    pub evaluations: u32,
    pub objective: String,
    pub method: String,
    pub won: bool,
}

// Additional bounds apply even to a huge caller budget or a broken level.
// Re-simulating prefixes avoids retaining a Bevy World per open branch.
const MAX_FRONTIER: usize = 96;
const MAX_STEPS: usize = 128;
const MAX_TICKS: u32 = HZ * 360;
const MAX_WORK: u32 = HZ * 2400;

type Progress = (u32, usize, i32, usize, i32, bool);
type Choice = (u8, Vec<Step>);

fn describe(game: &Game) -> String {
    let count = game.actors.iter().filter(|a| a.kind == "goal").count();
    let mut parts = Vec::new();
    if count > 0 {
        parts.push(format!("목표 {count}개 수집"));
    }
    if game.rules.iter().any(|r| r.on == "interact") {
        parts.push("상호작용 조건 충족".into());
    }
    if game.rules.iter().any(|r| r.on == "button") {
        parts.push("입력 시점과 버튼 순서 탐색".into());
    }
    if game.actors.iter().any(|a| a.kind == "exit") {
        parts.push(
            if game
                .actors
                .iter()
                .any(|a| a.kind == "exit" && a.tags.iter().any(|t| t == "locked"))
            {
                "잠긴 출구를 열고 도착"
            } else {
                "출구 도착"
            }
            .into(),
        );
    } else {
        parts.push("승리 조건 충족".into());
    }
    parts.join(" → ")
}

fn press(input: Controls) -> Step {
    Step { ticks: 1, input }
}

fn ready(r: &Rule, o: &Observation<'_>) -> bool {
    let t = o.elapsed.saturating_add(1);
    (r.requires.is_empty() || o.flags.contains(&r.requires))
        && (r.unless.is_empty() || !o.flags.contains(&r.unless))
        && o.score >= r.min_score
        && t >= r.after
        && (r.every == 0 || (t - r.after).is_multiple_of(r.every))
}

fn events(game: &Game, o: &Observation<'_>, choices: &mut Vec<Choice>) {
    // Wait directly until a rule can change a precondition. Decorative audio
    // and animation cues do not require a separate decision at every tick.
    let mut deadlines = BTreeSet::new();
    for r in &game.rules {
        let important = r.actions.iter().any(|a| match a {
            Action::Set { .. }
            | Action::Clear { .. }
            | Action::Emit { .. }
            | Action::Score { .. }
            | Action::Win
            | Action::Move { .. } => true,
            Action::Hide { target } | Action::Show { target } => {
                game.actor(target).is_some_and(|a| a.kind != "prop")
            }
            _ => false,
        });
        if !important {
            continue;
        }
        if r.on == "timer" {
            let end = (game.time_limit * HZ as f32).ceil() as u32;
            if end > o.elapsed && end <= MAX_TICKS {
                deadlines.insert(end - o.elapsed);
            }
            continue;
        }
        let wait = if r.after > o.elapsed {
            r.after - o.elapsed
        } else if r.every > 0 {
            r.every - (o.elapsed - r.after) % r.every
        } else {
            continue;
        };
        let wait = wait.saturating_sub(u32::from(r.on != "tick"));
        if wait > 0 && wait <= MAX_TICKS {
            deadlines.insert(wait);
        }
    }
    for ticks in deadlines.into_iter().take(3) {
        choices.push((
            78,
            vec![Step {
                ticks,
                ..Default::default()
            }],
        ));
    }
    let buttons: BTreeSet<_> = game
        .ui
        .iter()
        .filter(|w| matches!(w.phase.as_str(), "all" | "playing"))
        .map(|w| w.action.as_str())
        .filter(|s| !matches!(*s, "" | "retry" | "start"))
        .collect();
    let active: BTreeSet<_> = game
        .rules
        .iter()
        .filter(|r| r.on == "button" && ready(r, o))
        .map(|r| r.source.as_str())
        .collect();
    let mut buttons: Vec<_> = buttons.into_iter().collect();
    buttons.sort_by_key(|b| !active.contains(b));
    for button in buttons.into_iter().take(MAX_FRONTIER) {
        let priority = if active.contains(button) {
            96
        } else if active.contains("") {
            90
        } else {
            18
        };
        choices.push((
            priority,
            vec![press(Controls {
                button: button.into(),
                ..Default::default()
            })],
        ));
    }
}

struct Target<'a> {
    actor: &'a Actor,
    priority: u8,
    interact: bool,
    delta: Vec2,
}

fn planar(game: &Game, p: [f32; 3]) -> Vec2 {
    Vec2::new(
        p[0],
        if game.is_3d() {
            p[2]
        } else if game.mode == "platformer" {
            0.
        } else {
            p[1]
        },
    )
}

fn targets<'a>(
    game: &'a Game,
    sim: &'a Simulation,
    o: &Observation<'_>,
    total: u32,
) -> Vec<Target<'a>> {
    // Authored positions give us destinations in unloaded zones. Prefer live
    // positions for moving objects. Do not re-target collected or hidden items.
    let live: BTreeMap<_, _> = sim.visible().map(|a| (a.id.as_str(), a)).collect();
    let mut wanted = BTreeMap::new();
    for r in game
        .rules
        .iter()
        .filter(|r| ready(r, o) && !r.source.is_empty())
    {
        if !matches!(r.on.as_str(), "interact" | "enter" | "mount" | "collect") {
            continue;
        }
        if r.once
            && o.events
                .iter()
                .any(|e| e.name == r.on && e.source == r.source)
        {
            continue;
        }
        let useful = r.actions.iter().any(|a| match a {
            Action::Set { flag } => !o.flags.contains(flag),
            Action::Clear { flag } => o.flags.contains(flag),
            Action::Hide { target } => !o.hidden.contains(target),
            Action::Show { target } => o.hidden.contains(target),
            Action::Win | Action::Emit { .. } => true,
            Action::Score { value } => *value > 0,
            _ => false,
        });
        if useful {
            wanted.insert(
                r.source.as_str(),
                matches!(r.on.as_str(), "interact" | "mount"),
            );
        }
    }
    let mut out = Vec::new();
    for authored in &game.actors {
        if o.hidden.contains(&authored.id) || authored.kind == "player" || authored.id == o.vehicle
        {
            continue;
        }
        let actor = live.get(authored.id.as_str()).copied().unwrap_or(authored);
        let (priority, interact) = match actor.kind.as_str() {
            "exit"
                if o.goals == total
                    && (!actor.tags.iter().any(|t| t == "locked")
                        || o.flags.contains(&actor.id)) =>
            {
                (98, false)
            }
            "goal" => (85, false),
            _ if wanted.contains_key(actor.id.as_str()) => (91, wanted[actor.id.as_str()]),
            "vehicle" if o.vehicle.is_empty() => (38, true),
            "pickup" => (55, false),
            "npc" => (25, true),
            _ if actor.tags.iter().any(|t| t == "interactive") => (25, true),
            _ => continue,
        };
        out.push(Target {
            actor,
            priority,
            interact,
            delta: planar(game, actor.pos) - planar(game, o.player.pos),
        });
    }
    // Consider a nearby vehicle when it shortens a long leg. Retain the
    // direct walking branch in case the chosen vehicle is inaccessible.
    let trip = out
        .iter()
        .filter(|t| t.priority >= 85)
        .map(|t| t.delta.length())
        .fold(f32::INFINITY, f32::min);
    if trip.is_finite() && trip > 10. && o.vehicle.is_empty() {
        for t in &mut out {
            if t.actor.kind == "vehicle"
                && t.delta.length() < trip * 0.4
                && (t.actor.speed == 0. || t.actor.speed > game.speed)
            {
                t.priority = 99;
            }
        }
    }
    out.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| {
                a.delta
                    .length_squared()
                    .total_cmp(&b.delta.length_squared())
            })
            .then_with(|| a.actor.id.cmp(&b.actor.id))
    });
    out.truncate(8);
    out
}

fn travel(game: &Game, o: &Observation<'_>, delta: Vec2) -> Step {
    let speed = if o.vehicle.is_empty() {
        game.speed
    } else {
        game.actor(o.vehicle)
            .map(|a| a.speed)
            .filter(|v| *v > 0.)
            .unwrap_or(game.speed * 3.)
    };
    let ticks = ((delta.length() * HZ as f32 / speed).ceil() as u32).clamp(1, MAX_TICKS);
    let movement = delta * (HZ as f32 / (speed * ticks as f32));
    let (x, y) = if game.is_3d() {
        let (s, c) = o.player.yaw.to_radians().sin_cos();
        (
            movement.x * c + movement.y * s,
            movement.x * s - movement.y * c,
        )
    } else {
        (movement.x, movement.y)
    };
    Step {
        ticks,
        input: Controls {
            x: x.clamp(-1., 1.),
            y: y.clamp(-1., 1.),
            ..Default::default()
        },
    }
}

fn detour(game: &Game, o: &Observation<'_>, destination: [f32; 3]) -> Option<Vec<Step>> {
    if game.mode == "platformer" {
        return None;
    }
    let mut map = Game {
        mode: game.mode.clone(),
        actors: vec![o.player.clone()],
        ..Default::default()
    };
    for a in &game.actors {
        if !matches!(a.kind.as_str(), "solid" | "hazard") || o.hidden.contains(&a.id) {
            continue;
        }
        if map.actors.len() > 256 {
            return None;
        }
        let mut wall = a.clone();
        wall.kind = "solid".into();
        wall.tags.clear();
        map.actors.push(wall);
    }
    if map.actors.len() == 1 {
        return None;
    }
    let answer = navigation::find_route(&map, &json!({"to":destination,"max_nodes":256})).ok()?;
    let points: Vec<[f32; 3]> = serde_json::from_value(answer["waypoints"].clone()).ok()?;
    if !(3..=16).contains(&points.len()) {
        return None;
    }
    Some(
        points
            .windows(2)
            .map(|p| travel(game, o, planar(game, p[1]) - planar(game, p[0])))
            .collect(),
    )
}

fn approaches(game: &Game, o: &Observation<'_>, targets: &[Target<'_>], choices: &mut Vec<Choice>) {
    let interact = press(Controls {
        interact: true,
        ..Default::default()
    });
    for (index, t) in targets.iter().enumerate() {
        let mut direct = Vec::new();
        let mut delta = t.delta;
        if t.interact {
            // Park outside the vehicle's interaction radius before walking to
            // the next character, otherwise E will usually mount it again.
            let gap = if !o.vehicle.is_empty() {
                4.5
            } else if delta.length() <= 1.8 {
                1.8
            } else {
                0.55
            };
            delta = delta.normalize_or_zero() * (delta.length() - gap).max(0.);
        }
        if delta.length() > 0.01 {
            direct.push(travel(game, o, delta));
        }
        if t.interact {
            let mut use_target = interact.clone();
            if game.mode == "first_person" && t.delta.length() > 0.01 {
                use_target.input.turn = t.delta.x.atan2(-t.delta.y).to_degrees() - o.player.yaw;
            }
            direct.push(use_target);
        }
        if !direct.is_empty() {
            choices.push((t.priority, direct));
        }
        if index == 0
            && let Some(path) = detour(game, o, t.actor.pos)
        {
            choices.push((t.priority.saturating_add(1), path));
        }
        if game.mode == "platformer" && o.grounded {
            let mut jump = travel(game, o, t.delta);
            jump.ticks = jump.ticks.min(45);
            jump.input.jump = true;
            choices.push((t.priority.saturating_sub(1), vec![jump]));
        }
    }
    if !o.vehicle.is_empty()
        || game
            .actors
            .iter()
            .any(|a| matches!(a.kind.as_str(), "npc" | "vehicle"))
    {
        choices.push((45, vec![interact]));
    }
}

fn signature(o: &Observation<'_>, game: &Game) -> u64 {
    let mut h = DefaultHasher::new();
    o.player.pos.map(|v| (v * 8.).round() as i32).hash(&mut h);
    (o.player.yaw.round() as i32).hash(&mut h);
    (
        o.flags, o.hidden, o.goals, o.vehicle, o.grounded, o.health, o.score,
    )
        .hash(&mut h);
    // Waiting can matter even at the same location, but idling forever
    // without any timed rule should not continually create new states.
    for r in &game.rules {
        // A click dispatched on the next tick may only become available
        // one tick before its threshold. Keep that decision point distinct.
        (o.elapsed.saturating_add(u32::from(r.on != "tick")) >= r.after).hash(&mut h);
        if r.every > 0 {
            (o.elapsed % r.every).hash(&mut h);
        }
    }
    h.finish()
}

pub(super) fn discover(game: &Game, budget: u32) -> Search {
    let mut result = Search {
        steps: vec![],
        evaluations: 0,
        won: false,
        objective: describe(game),
        method: "결정적 최우선 탐색 · 이벤트 조건과 A* 이동 후보를 60 Hz로 검증".into(),
    };
    if budget == 0
        || !game.actors.iter().any(|a| a.kind == "player")
        || !game.speed.is_finite()
        || game.speed <= 0.
    {
        return result;
    }
    let total = game.actors.iter().filter(|a| a.kind == "goal").count() as u32;
    let locks: BTreeSet<_> = game
        .actors
        .iter()
        .filter(|a| a.kind == "exit")
        .map(|a| a.id.as_str())
        .collect();
    let start = press(Controls {
        start: true,
        ..Default::default()
    });
    let mut open = vec![((Progress::default(), 0_u8, Reverse(0_u32)), vec![start])];
    let mut visited = BTreeSet::new();
    let mut work = 0_u32;
    let mut best = None;
    while result.evaluations < budget && work < MAX_WORK {
        let Some((_, mut steps)) = open.pop() else {
            break;
        };
        let mut sim = Simulation::new(game);
        result.evaluations += 1;
        'run: for (i, step) in steps.iter().enumerate() {
            for tick in 1..=step.ticks {
                sim.step(&step.input);
                work += 1;
                let state = sim.observe();
                if state.phase != "playing" || !state.fault.is_empty() {
                    if state.phase == "won" && state.fault.is_empty() {
                        steps.truncate(i + 1);
                        steps[i].ticks = tick;
                        result.steps = steps;
                        result.won = true;
                        return result;
                    }
                    break 'run;
                }
                if work == MAX_WORK {
                    break 'run;
                }
            }
        }
        let o = sim.observe();
        if work == MAX_WORK
            || o.phase != "playing"
            || !o.fault.is_empty()
            || !visited.insert(signature(&o, game))
        {
            continue;
        }
        let targets = targets(game, &sim, &o, total);
        let unlocked = o
            .flags
            .iter()
            .filter(|s| locks.contains(s.as_str()))
            .count();
        let progress = (
            o.goals,
            unlocked,
            o.score,
            o.flags.len(),
            o.health,
            !o.vehicle.is_empty(),
        );
        let distance = targets
            .first()
            .map_or(0, |t| (t.delta.length() * 100.) as u32);
        let rank = (progress, Reverse(distance), Reverse(o.elapsed));
        if best.is_none_or(|old| rank > old) {
            result.steps = steps.clone();
            best = Some(rank);
        }
        if steps.len() >= MAX_STEPS {
            continue;
        }
        let mut choices = Vec::new();
        events(game, &o, &mut choices);
        approaches(game, &o, &targets, &mut choices);
        for (priority, actions) in choices.into_iter().rev() {
            let duration = actions.iter().map(|s| s.ticks).sum::<u32>();
            if o.elapsed.saturating_add(duration) > MAX_TICKS
                || steps.len() + actions.len() > MAX_STEPS
            {
                continue;
            }
            let mut next = steps.clone();
            next.extend(actions);
            open.push(((progress, priority, Reverse(duration)), next));
        }
        open.sort_by_key(|item| item.0);
        if open.len() > MAX_FRONTIER {
            open.drain(..open.len() - MAX_FRONTIER);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{design, edit, sim, template};

    #[test]
    fn discovers_solutions_without_recordings() {
        for source in [
            include_str!("../../../../examples/chimes.md"),
            include_str!("../../../../examples/signal.md"),
            include_str!("../../../../examples/courier.md"),
        ] {
            let p = design::embedded(source).unwrap().unwrap();
            let base = template::create(&p.template, p.goals).unwrap();
            let mut g =
                edit::apply(std::path::Path::new("."), &base, &json!(p.operations)).unwrap();
            g.replay = Default::default();
            g.scenarios.clear();
            g.title.clear();
            let answer = discover(&g, 400);
            assert!(
                answer.won,
                "failed {} after {} candidates",
                p.template, answer.evaluations
            );
            assert!(answer.evaluations <= 400);
            g.replay.steps = answer.steps;
            let end = sim::replay(&g).unwrap();
            assert_eq!(end.phase, "won");
            if g.actors.iter().any(|a| a.kind == "vehicle") {
                assert!(end.events.iter().any(|e| e.name == "mount"));
                assert!(end.events.iter().any(|e| e.name == "dismount"));
            }
        }
    }

    #[test]
    fn deterministic_partial_and_budget() {
        let mut g = template::create("topdown", 3).unwrap();
        let first = discover(&g, 2);
        assert_eq!(first.evaluations, 2);
        assert!(!first.won);
        assert!(discover(&g, 0).steps.is_empty());
        g.replay.steps = vec![Step {
            ticks: u32::MAX,
            ..Default::default()
        }];
        assert_eq!(json!(first), json!(discover(&g, 2)));
        g.replay = sim::Replay {
            steps: first.steps,
            phase: "playing".into(),
            ..Default::default()
        };
        assert_eq!(sim::replay(&g).unwrap().goals, 1);
    }

    #[test]
    fn routes_around_an_unfamiliar_wall() {
        let mut g = template::create("topdown", 1).unwrap();
        g.actors.push(Actor {
            id: "detour".into(),
            kind: "solid".into(),
            pos: [4., 0., 0.],
            size: [0.4, 3., 1.],
            ..Default::default()
        });
        g.replay = Default::default();
        let answer = discover(&g, 16);
        assert!(answer.won);
        g.replay.steps = answer.steps;
        assert!(sim::replay(&g).is_ok());
    }

    #[test]
    fn finds_the_first_available_click_without_a_tick_rule() {
        let mut g = Game {
            time_limit: 1.,
            ..Default::default()
        };
        g.actors.push(Actor {
            id: "eye".into(),
            kind: "player".into(),
            ..Default::default()
        });
        g.ui.push(crate::model::Widget {
            id: "key".into(),
            action: "confirm".into(),
            ..Default::default()
        });
        g.rules.push(Rule {
            on: "button".into(),
            source: "confirm".into(),
            after: 60,
            actions: vec![Action::Win],
            ..Default::default()
        });
        let answer = discover(&g, 4);
        assert!(answer.won);
        assert_eq!(answer.steps.iter().map(|s| s.ticks).sum::<u32>(), 60);
    }
}
