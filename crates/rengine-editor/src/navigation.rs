//! Bounded editor A* over the authored movement plane. The solver uses the same
//! full-size actor boxes and axis-aligned contacts as the fixed-step simulation.
use crate::{
    Result,
    model::{Actor, Game},
    sim::{self, Controls, Replay, Step},
};
use bevy::math::Vec2;
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap, HashMap},
};

const MAX_PROBES: usize = 4_000_000;
type Node = (i32, i32);
type SearchResult<T> = std::result::Result<T, &'static str>;

struct Wall<'a> {
    id: &'a str,
    lo: Vec2,
    hi: Vec2,
}
struct Map<'a> {
    walls: Vec<Wall<'a>>,
    blockers: BTreeSet<&'a str>,
    probes: usize,
    expanded: usize,
}

impl<'a> Map<'a> {
    // A swept rectangle is exact for axis-aligned edges, and conservative
    // for shortcuts. A clear shortcut is safe in either axis update order.
    fn clear(&mut self, a: Vec2, b: Vec2) -> SearchResult<bool> {
        let lo = a.min(b);
        let hi = a.max(b);
        for wall in &self.walls {
            if self.probes >= MAX_PROBES {
                return Err("probe_limit");
            }
            self.probes += 1;
            if lo.cmplt(wall.hi).all() && hi.cmpgt(wall.lo).all() {
                if self.blockers.len() < 32 {
                    self.blockers.insert(wall.id);
                }
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn route(
        &mut self,
        start: Vec2,
        end: Vec2,
        cell: f32,
        limit: usize,
    ) -> SearchResult<Vec<Vec2>> {
        if !self.clear(start, start)? {
            return Err("start_inside_solid");
        }
        if !self.clear(end, end)? {
            return Err("destination_inside_solid");
        }
        let point = |(x, y): Node| start + Vec2::new(x as f32, y as f32) * cell;
        let estimate = |node: Node| ((point(node) - end).abs().element_sum() / cell).floor() as u64;
        // Queue tie-breaks include coordinates to make equal-cost choices reproducible.
        let mut open = BinaryHeap::new();
        let mut best = HashMap::new();
        let origin = (0, 0);
        open.push(Reverse((estimate(origin), estimate(origin), origin, 0_u64)));
        best.insert(origin, (0, origin));
        while let Some(Reverse((_, _, node, g))) = open.pop() {
            if best[&node].0 != g {
                continue;
            }
            if self.expanded >= limit {
                return Err("node_limit");
            }
            self.expanded += 1;
            let pos = point(node);
            let corner_x = Vec2::new(end.x, pos.y);
            let corner_y = Vec2::new(pos.x, end.y);
            // Finish analytically at the exact destination, even off the grid.
            let finish = if self.clear(pos, end)? {
                Some(end)
            } else if self.clear(pos, corner_x)? && self.clear(corner_x, end)? {
                Some(corner_x)
            } else if self.clear(pos, corner_y)? && self.clear(corner_y, end)? {
                Some(corner_y)
            } else {
                None
            };
            if let Some(corner) = finish {
                let mut cursor = node;
                let mut path = vec![end, corner, pos];
                while cursor != origin {
                    cursor = best[&cursor].1;
                    path.push(point(cursor));
                }
                path.reverse();
                path.dedup();
                let mut out: Vec<Vec2> = Vec::new();
                for p in path {
                    if out.len() >= 2 && self.clear(out[out.len() - 2], p)? {
                        out.pop();
                    }
                    out.push(p);
                }
                return Ok(out);
            }
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let next = (node.0 + dx, node.1 + dy);
                if best.get(&next).is_some_and(|&(cost, _)| cost <= g + 1) {
                    continue;
                }
                let n = point(next);
                if n == pos || n.abs().max_element() > 1e6 || !self.clear(pos, n)? {
                    continue;
                }
                let h = estimate(next);
                best.insert(next, (g + 1, node));
                open.push(Reverse((g + 1 + h, h, next, g + 1)));
            }
        }
        Err("unreachable_on_grid")
    }
}

fn vector(args: &Value, key: &str, default: [f32; 3]) -> Result<[f32; 3]> {
    let v = match args.get(key) {
        Some(value) => serde_json::from_value(value.clone())?,
        None => default,
    };
    if v.iter().any(|x| !x.is_finite() || x.abs() > 1e6) {
        return Err(format!("invalid {key}").into());
    }
    Ok(v)
}

pub fn find_route(game: &Game, args: &Value) -> Result<Value> {
    if !args.is_object()
        || !matches!(
            game.mode.as_str(),
            "topdown" | "first_person" | "third_person"
        )
    {
        return Err(
            "find_route requires a flat topdown, first_person or third_person scene".into(),
        );
    }
    let player = game
        .actors
        .iter()
        .find(|a| a.kind == "player")
        .ok_or("no player")?;
    let start = vector(args, "from", player.pos)?;
    let size = vector(args, "size", player.size)?;
    if size.iter().any(|x| *x <= 0.) {
        return Err("all size components must be positive".into());
    }
    let target = match (args.get("target"), args.get("to")) {
        (Some(Value::String(id)), None) => Some(
            game.actor(id)
                .ok_or_else(|| format!("missing target {id}"))?,
        ),
        (None, Some(_)) => None,
        _ => return Err("choose one target actor id or to [x,y,z]".into()),
    };
    let end = vector(args, "to", target.map_or(start, |a| a.pos))?;
    let cell = match args.get("cell") {
        Some(v) => serde_json::from_value::<f32>(v.clone())?,
        None => 0.5,
    };
    let limit = match args.get("max_nodes") {
        Some(v) => serde_json::from_value::<usize>(v.clone())?,
        None => 12000,
    };
    if !(0.01..=1000.).contains(&cell) || !(1..=50000).contains(&limit) {
        return Err("expected 0.01 <= cell <= 1000 and 1 <= max_nodes <= 50000".into());
    }
    if args.get("replay").is_some_and(|v| !v.is_boolean()) {
        return Err("replay must be boolean".into());
    }
    let spatial = game.is_3d();
    let axis = if spatial { 2 } else { 1 };
    let flat = |p: [f32; 3]| Vec2::new(p[0], p[axis]);
    let expand = |v: Vec2| {
        let mut p = start;
        p[0] = v.x;
        p[axis] = v.y;
        p
    };
    let mut map = Map {
        walls: vec![],
        blockers: BTreeSet::new(),
        probes: 0,
        expanded: 0,
    };
    for a in game
        .actors
        .iter()
        .filter(|a| a.kind == "solid" && !a.tags.iter().any(|t| t == "hidden"))
    {
        if spatial && (start[1] - a.pos[1]).abs() >= (a.size[1] + size[1]) * 0.5 - 0.0001 {
            continue;
        }
        let half = (flat(a.size) + flat(size)) * 0.5;
        map.walls.push(Wall {
            id: &a.id,
            lo: flat(a.pos) - half,
            hi: flat(a.pos) + half,
        });
    }
    let path = map.route(flat(start), flat(end), cell, limit);
    let mut response = json!({
        "plane":if spatial {"XZ"}else{"XY"},"cell":cell,"from":start,"to":expand(flat(end)),
        "size":size,"expanded":map.expanded,"probes":map.probes,"blockers":map.blockers,
        "found":path.is_ok(),"diagnostic":path.as_ref().err(),"waypoints":[],"distance":null
    });
    if let Ok(path) = path {
        response["waypoints"] = json!(path.iter().copied().map(expand).collect::<Vec<_>>());
        response["distance"] = json!(path.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>());
        if args["replay"] == true {
            if start != player.pos || size != player.size {
                response["verification"] =
                    json!({"status":"skipped","reason":"custom_start_or_size"});
            } else {
                add_replay(&mut response, game, player, target, &path, axis);
            }
        }
    }
    Ok(response)
}

fn add_replay(
    out: &mut Value,
    game: &Game,
    player: &Actor,
    target: Option<&Actor>,
    points: &[Vec2],
    axis: usize,
) {
    let stride = game.speed / sim::HZ as f32;
    let mut steps = vec![Step {
        ticks: 1,
        input: Controls {
            start: true,
            ..Default::default()
        },
    }];
    let mut ticks = 1_u32;
    for segment in points.windows(2) {
        let delta = segment[1] - segment[0];
        let duration = (delta.length() / stride).ceil().max(1.) as u32;
        if !stride.is_finite()
            || stride <= 0.
            || duration > 10800 - ticks
            || (ticks + duration) as usize > 5_000_000 / game.actors.len().max(1)
        {
            out["verification"] = json!({"status":"skipped","reason":"replay_budget_or_speed"});
            return;
        }
        ticks += duration;
        let v = delta / (stride * duration as f32);
        let (x, y) = if game.is_3d() {
            let (s, c) = player.yaw.to_radians().sin_cos();
            (v.x * c + v.y * s, v.x * s - v.y * c)
        } else {
            (v.x, v.y)
        };
        steps.push(Step {
            ticks: duration,
            input: Controls {
                x: x.clamp(-1., 1.),
                y: y.clamp(-1., 1.),
                ..Default::default()
            },
        });
    }
    let mut scene = game.clone();
    scene.replay = Replay {
        steps,
        phase: "playing".into(),
        expect: vec![],
    };
    match sim::replay_at(&scene, ticks) {
        Err(error) => out["verification"] = json!({"status":"failed","reason":error}),
        Ok(s) => {
            let actual = s.actors.iter().find(|a| a.id == player.id).map(|a| a.pos);
            let arrived = actual.is_some_and(|p| {
                Vec2::new(p[0], p[axis]).distance(*points.last().unwrap()) <= 0.03
                    && (!game.is_3d() || (p[1] - player.pos[1]).abs() <= 0.03)
            });
            let event = s.events.iter().find(|e| {
                target.is_some_and(|a| e.source == a.id)
                    && matches!(e.name.as_str(), "goal" | "exit" | "collect")
            });
            let passed = (arrived || event.is_some()) && s.phase != "lost";
            if passed {
                scene.replay.phase = s.phase.clone();
                if let Some(e) = event {
                    scene.replay.expect.push(format!("{}:{}", e.name, e.source));
                }
            }
            out["verification"] = json!({"status":if passed{"passed"}else{"failed"},
                "tick":s.tick,"phase":s.phase,"actual":actual,"at_destination":arrived,"target_event":event,
                "last_blocker":s.events.iter().rev().find(|e|e.name=="blocked")});
        }
    }
    out["replay"] = json!(scene.replay);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stage() -> Game {
        let mut g = crate::template::create("topdown", 1).unwrap();
        g.actors
            .retain(|a| matches!(a.kind.as_str(), "player" | "goal" | "exit"));
        g.actors.push(Actor {
            id: "barrier".into(),
            kind: "solid".into(),
            pos: [4., 0., 0.],
            size: [1., 3., 1.],
            ..Default::default()
        });
        g
    }
    #[test]
    fn routes_around_inflated_wall_and_plays_from_spawn() {
        let game = stage();
        let r = find_route(&game, &json!({"target":"relay-1","replay":true})).unwrap();
        assert_eq!(r["found"], true);
        assert_eq!(r["verification"]["status"], "passed", "{r}");
        assert_eq!(r["verification"]["target_event"]["source"], "relay-1");
        assert!(r["distance"].as_f64().unwrap() > 9.);
        assert!(
            r["waypoints"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p[1].as_f64().unwrap().abs() >= 2.)
        );
        assert_eq!(
            r,
            find_route(&game, &json!({"target":"relay-1","replay":true})).unwrap()
        );
    }
    #[test]
    fn blocked_target_and_expansion_budget_report_diagnostics() {
        let game = stage();
        let r = find_route(&game, &json!({"to":[4.,0.,0.]})).unwrap();
        assert_eq!(r["diagnostic"], "destination_inside_solid");
        assert_eq!(r["blockers"][0], "barrier");
        let r = find_route(&game, &json!({"to":[8.,0.,0.],"max_nodes":1})).unwrap();
        assert_eq!(r["diagnostic"], "node_limit");
        assert!(find_route(&game, &json!({"to":[1,2,3],"cell":0})).is_err());
    }
    #[test]
    fn rotated_3d_actor_reaches_exact_off_grid_point() {
        let mut g = crate::template::create("first_person", 1).unwrap();
        let hero = g.actors.iter_mut().find(|a| a.kind == "player").unwrap();
        hero.yaw = 90.;
        let r = find_route(&g, &json!({"to":[0.27,0.8,-2.13],"replay":true})).unwrap();
        assert_eq!(r["expanded"], 1);
        assert_eq!(r["verification"]["status"], "passed", "{r}");
        let end = r["waypoints"][1][2].as_f64().unwrap();
        assert!((end + 2.13).abs() < 0.00001);
    }
    #[test]
    fn thin_closed_room_cannot_be_tunnelled_through_by_a_large_cell() {
        let mut g = stage();
        for (id, x, y, w, h) in [
            ("left", -1., 0., 0.01, 3.),
            ("right", 1., 0., 0.01, 3.),
            ("top", 0., 1., 3., 0.01),
            ("bottom", 0., -1., 3., 0.01),
        ] {
            g.actors.push(Actor {
                id: id.into(),
                kind: "solid".into(),
                pos: [x, y, 0.],
                size: [w, h, 1.],
                ..Default::default()
            });
        }
        let r = find_route(&g, &json!({"to":[2., 0., 0.], "cell": 3.})).unwrap();
        assert_eq!(r["diagnostic"], "unreachable_on_grid");
        assert_eq!(r["expanded"], 1);
    }

    #[test]
    fn custom_start_does_not_teleport_the_simulated_player() {
        let r = find_route(
            &stage(),
            &json!({"from":[5., 0., 0.], "target":"relay-1", "replay":true}),
        )
        .unwrap();
        assert_eq!(r["found"], true);
        assert_eq!(r["verification"]["status"], "skipped");
        assert!(r.get("replay").is_none());
    }

    #[test]
    fn simulated_loss_is_not_a_verified_route() {
        let mut game = stage();
        game.time_limit = 0.1;
        let r = find_route(&game, &json!({"to":[2.,0.,0.],"replay":true})).unwrap();
        assert_eq!(r["found"], true);
        assert_eq!(r["verification"]["status"], "failed");
    }
}
