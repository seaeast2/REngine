//! Close a confirmed open end of an otherwise fenced, level walkway.
//! Never infer a perimeter for a streamed map, vehicle route or unbounded field.
use super::*;
use crate::model::Actor;

fn fixed(a: &Actor) -> bool {
    a.shape == "box"
        && a.yaw == 0.
        && a.parent.is_empty()
        && a.path.is_empty()
        && !a.tags.iter().any(|tag| tag == "hidden")
}

pub(super) fn guards(game: &Game, before: &[Outcome]) -> Option<Vec<Value>> {
    if game.mode != "first_person"
        || !game.mechanic.is_empty()
        || game.stream_radius > 0.
        || game
            .actors
            .iter()
            .any(|a| a.kind == "vehicle" || a.id.starts_with("ap-"))
        || game
            .rules
            .iter()
            .flat_map(|r| &r.actions)
            .any(|op| matches!(op, Action::Move { .. }))
    {
        return None;
    }
    let escapes: Vec<_> = before
        .iter()
        .flat_map(|o| &o.issues)
        .filter(|i| i.kind == "out_of_bounds")
        .collect();
    if escapes.is_empty() {
        return None;
    }
    let mut floors = game.actors.iter().filter(|a| {
        a.kind == "prop"
            && fixed(a)
            && (a.pos[1] + a.size[1] * 0.5).abs() < 0.01
            && a.size[0].min(a.size[2]) > 4.
    });
    let floor = floors.next()?;
    if floors.next().is_some() {
        return None;
    }
    // Require all observations to agree on which open end was crossed.
    for (axis, cross) in [(2usize, 0usize), (0, 2)] {
        for sign in [-1., 1.] {
            let end = floor.pos[axis] * sign + floor.size[axis] * 0.5;
            if escapes.iter().all(|i| {
                i.position[axis] * sign > end
                    && (i.position[cross] - floor.pos[cross]).abs() < floor.size[cross] * 0.5
            }) && let Some(ops) = fit(game, floor, axis, cross, sign, end)
            {
                return Some(ops);
            }
        }
    }
    None
}

fn fit(
    game: &Game,
    floor: &Actor,
    axis: usize,
    cross: usize,
    sign: f32,
    end: f32,
) -> Option<Vec<Value>> {
    let solids = game.actors.iter().filter(|a| {
        a.kind == "solid"
            && fixed(a)
            && a.pos[1] - a.size[1] * 0.5 <= 0.01
            && a.pos[1] + a.size[1] * 0.5 >= 0.8
    });
    let center = floor.pos[cross];
    let wall = |side: f32| {
        solids.clone().find(|a| {
            a.size[cross] < 1.
                && a.size[axis] >= floor.size[axis] * 0.8
                && ((a.pos[cross] - center) * side - floor.size[cross] * 0.5).abs() <= 1.
                && (0.0..=2.).contains(&(end - a.pos[axis] * sign - a.size[axis] * 0.5))
        })
    };
    let (left, right) = (wall(-1.)?, wall(1.)?);
    let edge = |a: &Actor| a.pos[axis] * sign + a.size[axis] * 0.5;
    if (edge(left) - edge(right)).abs() > 0.2 {
        return None;
    }
    let limit = edge(left).min(edge(right));
    let thickness = 0.3;
    // Keep every authored destination, spawn and moving path on the playable side.
    let needed = game
        .actors
        .iter()
        .filter(|a| !matches!(a.kind.as_str(), "prop" | "solid") || !a.path.is_empty())
        .flat_map(|a| {
            std::iter::once(&a.pos)
                .chain(a.path.iter())
                .map(move |p| p[axis] * sign + a.size[axis] * 0.5)
        })
        .max_by(f32::total_cmp)?;
    if needed >= limit - thickness {
        return None;
    }
    let barrier = |id: &str, lo: f32, hi: f32, start: f32, finish: f32| {
        let mut pos = [0., 1.6, 0.];
        let mut size = [0., 3.2, 0.];
        pos[axis] = sign * (start + finish) * 0.5;
        size[axis] = finish - start;
        pos[cross] = (lo + hi) * 0.5;
        size[cross] = hi - lo;
        json!({"op":"add","collection":"actors","value":{"id":id,"kind":"solid","pos":pos,"size":size,"color":"#395474"}})
    };
    let low = left.pos[cross] - left.size[cross] * 0.5;
    let high = right.pos[cross] + right.size[cross] * 0.5;
    let mut edits = vec![barrier("ap-boundary", low, high, limit - thickness, limit)];
    // Fill narrow pockets between the new cap and the first post on either
    // side. A flat inner face lets the player slide back toward the entrance.
    for (side, id, outer) in [(-1., "ap-rail-left", low), (1., "ap-rail-right", high)] {
        let post = solids
            .clone()
            .filter(|a| {
                a.size[axis] <= 2.
                    && a.size[cross] <= 2.
                    && a.pos[axis] * sign > needed + 1.
                    && edge(a) < limit - thickness
                    && (outer - a.pos[cross]) * side > 0.
                    && (outer - a.pos[cross]) * side < 2.
            })
            .max_by(|a, b| edge(a).total_cmp(&edge(b)));
        if let Some(post) = post {
            let inner = post.pos[cross] - side * (post.size[cross] * 0.5 + 0.1);
            if (inner - center) * side < 1.5 {
                return None;
            }
            edits.push(barrier(
                id,
                outer.min(inner),
                outer.max(inner),
                post.pos[axis] * sign,
                limit,
            ));
        }
    }
    Some(edits)
}

#[test]
fn return_from_open_end_preserves_goals_and_avoids_corner_blockage() {
    use crate::sim::Controls;
    let game = crate::template::create("first_person", 3).unwrap();
    let travel = |ticks, x, y| Step {
        ticks,
        input: Controls {
            x,
            y,
            ..Default::default()
        },
    };
    let input = [
        Step {
            ticks: 1,
            input: Controls {
                start: true,
                ..Default::default()
            },
        },
        travel(290, 0., -1.),
        travel(90, 1., -1.),
        travel(290, 0., 1.),
    ];
    let original = probe::run(&game, &input);
    assert!(original.issues.iter().any(|i| i.kind == "out_of_bounds"));
    let observations = [original];
    let ops = guards(&game, &observations).unwrap();
    let candidate = crate::edit::apply(Path::new("."), &game, &json!(ops)).unwrap();
    let after = probe::run(&candidate, &input);
    assert!(after.issues.is_empty(), "{:?}", after.issues);
    assert!(after.player[2] < 0.);
    assert!(guards(&candidate, &observations).is_none());
    let mut expanded = game.clone();
    expanded
        .actors
        .iter_mut()
        .find(|a| a.kind == "exit")
        .unwrap()
        .pos[2] = 13.;
    assert!(guards(&expanded, &observations).is_none());
}
