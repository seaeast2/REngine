//! Editable square heightfield and road ribbons baked to ordinary gameplay actors.
//! Tags retain tile addresses and road dependencies across saves and scene edits.
use crate::{
    Result,
    model::{Actor, Game},
};
use bevy::math::Vec2;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Point = [f32; 3];
type Cell = (i32, i32);
const SURFACE: f32 = 0.012;
const EPS: f32 = 1e-4;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    TerrainGrid {
        id: String,
        pos: Point,
        count: [u32; 2],
        cell: f32,
        #[serde(default)]
        zone: String,
        color: Option<String>,
    },
    TerrainBrush {
        grid: Option<String>,
        pos: Point,
        radius: f32,
        mode: String,
        amount: Option<f32>,
        #[serde(default)]
        flat: bool,
    },
    RoadSpline {
        id: String,
        points: Vec<Point>,
        width: f32,
        color: Option<String>,
        connect_start: Option<String>,
        connect_end: Option<String>,
    },
}

fn tagged(a: &Actor, tag: &str) -> bool {
    a.tags.iter().any(|v| v == tag)
}
fn field<'a>(a: &'a Actor, key: &str) -> Option<&'a str> {
    a.tags.iter().find_map(|v| v.strip_prefix(key))
}
fn top(a: &Actor) -> f32 {
    a.pos[1] + a.size[1] * 0.5
}
fn xz(p: Point) -> Vec2 {
    Vec2::new(p[0], p[2])
}
fn near_cells((i, j): Cell) -> [Cell; 4] {
    [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)]
}

fn bounds(pos: Point) -> Result<()> {
    if pos.iter().all(|v| v.abs() <= 1e6) {
        Ok(())
    } else {
        Err("coordinate out of range".into())
    }
}

fn generated_id(id: &str) -> Result<()> {
    if id.trim().is_empty() || id.len() > 100 {
        return Err("terrain or road requires an ID of 1..100 bytes".into());
    }
    Ok(())
}

/// One common lattice allows explicit one-cell seam checks across zone boundaries.
struct Grid {
    origin: Vec2,
    pitch: f32,
    tiles: HashMap<Cell, usize>,
}

impl Grid {
    fn index(g: &Game) -> Result<Self> {
        let mut grid = Self {
            origin: Vec2::ZERO,
            pitch: 1.,
            tiles: HashMap::new(),
        };
        for (index, a) in g
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| tagged(a, "terrain"))
        {
            bounds(a.pos)?;
            if a.kind != "solid"
                || a.shape != "box"
                || !(0.1..=10000.).contains(&a.size[0])
                || !(0.0001..=1e6).contains(&a.size[1])
                || (a.size[2] - a.size[0]).abs() > EPS
                || top(a) < 0.
                || field(a, "grid:").is_none()
            {
                return Err(format!("{} is not a valid terrain tile", a.id).into());
            }
            if grid.tiles.is_empty() {
                grid.origin = xz(a.pos);
                grid.pitch = a.size[0];
            }
            let cell = grid
                .aligned(xz(a.pos), a.size[0])
                .map_err(|e| format!("{}: {e}", a.id))?;
            if let Some(other) = grid.tiles.insert(cell, index) {
                return Err(
                    format!("overlapping tiles {} and {}", a.id, g.actors[other].id).into(),
                );
            }
        }
        Ok(grid)
    }

    fn aligned(&self, p: Vec2, pitch: f32) -> Result<Cell> {
        let uv = (p - self.origin) / self.pitch;
        if (self.pitch - pitch).abs() > EPS || !uv.abs_diff_eq(uv.round(), 0.001) {
            return Err(
                format!("expected cell {} aligned to {:?}", self.pitch, self.origin).into(),
            );
        }
        Ok((uv.x.round() as i32, uv.y.round() as i32))
    }

    fn below(&self, p: Vec2) -> Option<usize> {
        let uv = (p - self.origin) / self.pitch;
        // Exact tile edges may have only one of the incident cells loaded.
        for x in [uv.x.floor(), uv.x.ceil()] {
            for z in [uv.y.floor(), uv.y.ceil()] {
                if (x - uv.x).abs() <= 0.5 + EPS
                    && (z - uv.y).abs() <= 0.5 + EPS
                    && let Some(&index) = self.tiles.get(&(x as i32, z as i32))
                {
                    return Some(index);
                }
            }
        }
        None
    }
}

fn tile_height(tile: &mut Actor, height: f32) {
    // Keep the bottom at -1, below the 3D controller's y=0 fallback plane.
    tile.size[1] = height + 1.;
    tile.pos[1] = (height - 1.) * 0.5;
}

pub fn edit(game: &mut Game, cmd: &Value) -> Result<()> {
    if !game.is_3d() {
        return Err("terrain needs a 3D project".into());
    }
    let grid = Grid::index(game)?;
    let operation = serde_json::from_value(cmd.clone())?;
    let mut created = Vec::new();
    let mut replace = None;
    match operation {
        Operation::TerrainGrid {
            id,
            pos,
            count: [w, d],
            cell,
            zone,
            color,
        } => {
            generated_id(&id)?;
            bounds(pos)?;
            if !(0.1..=10000.).contains(&cell)
                || !(0.0..=999999.).contains(&pos[1])
                || !(1..=4096).contains(&(u64::from(w) * u64::from(d)))
            {
                return Err(
                    "terrain_grid needs 1..4096 cells, cell 0.1..10000, top Y 0..999999".into(),
                );
            }
            if game
                .actors
                .iter()
                .any(|a| field(a, "grid:") == Some(id.as_str()))
            {
                return Err(format!("grid {id} already exists").into());
            }
            let color = color.unwrap_or_else(|| "#42816d".into());
            let first = xz(pos);
            let basis = if grid.tiles.is_empty() {
                Grid {
                    origin: first,
                    pitch: cell,
                    tiles: HashMap::new(),
                }
            } else {
                grid
            };
            let start = basis.aligned(first, cell)?;
            for z in 0..d {
                for x in 0..w {
                    let point = [pos[0] + x as f32 * cell, pos[1], pos[2] + z as f32 * cell];
                    bounds(point)?;
                    let key = basis.aligned(xz(point), cell)?;
                    if key != (start.0 + x as i32, start.1 + z as i32)
                        || basis.tiles.contains_key(&key)
                    {
                        return Err(format!(
                            "grid {id} overlaps another tile or lacks precision at {point:?}"
                        )
                        .into());
                    }
                    let mut a = Actor {
                        id: format!("{id}-{x}-{z}"),
                        zone: zone.clone(),
                        kind: "solid".into(),
                        color: color.clone(),
                        size: [cell, 1., cell],
                        pos: point,
                        tags: vec![
                            "terrain".into(),
                            format!("grid:{id}"),
                            format!("tile:{x},{z},{w},{d}"),
                        ],
                        ..Actor::default()
                    };
                    tile_height(&mut a, pos[1]);
                    created.push(a);
                }
            }
        }
        Operation::TerrainBrush {
            grid: filter,
            pos,
            radius,
            mode,
            amount,
            flat,
        } => {
            bounds(pos)?;
            let strength = amount.unwrap_or(1.);
            if radius <= 0.
                || !radius.is_finite()
                || !(0.0..=999999.).contains(&strength)
                || !matches!(mode.as_str(), "raise" | "lower" | "flatten" | "smooth")
                || matches!(mode.as_str(), "flatten" | "smooth") && strength > 1.
            {
                return Err("brush needs positive radius, raise/lower distance or flatten/smooth strength 0..1".into());
            }
            let mut heights = HashMap::new();
            for (&cell, &index) in &grid.tiles {
                let a = &game.actors[index];
                let distance = xz(a.pos).distance(xz(pos));
                if filter
                    .as_deref()
                    .is_some_and(|name| field(a, "grid:") != Some(name))
                    || distance > radius
                {
                    continue;
                }
                let current = top(a);
                let weight = if flat {
                    strength
                } else {
                    strength * (1. - distance / radius)
                };
                let difference = match mode.as_str() {
                    "raise" => 1.,
                    "lower" => -1.,
                    "flatten" => pos[1] - current,
                    _ => {
                        let values = near_cells(cell)
                            .into_iter()
                            .filter_map(|k| grid.tiles.get(&k));
                        let (sum, n) = values.fold((current, 1.), |(sum, n), &i| {
                            (sum + top(&game.actors[i]), n + 1.)
                        });
                        sum / n - current
                    }
                };
                let height = (current + difference * weight).max(0.);
                if height > 999999. {
                    return Err(format!("{} height out of bounds", a.id).into());
                }
                heights.insert(a.id.clone(), height);
            }
            if heights.is_empty() {
                return Err("brush did not cover any terrain centers".into());
            }
            // Calculate before applying so smoothing results never depend on iteration order.
            for a in &mut game.actors {
                if tagged(a, "terrain")
                    && let Some(&y) = heights.get(&a.id)
                {
                    tile_height(a, y);
                } else if tagged(a, "road")
                    && let Some(y) = field(a, "ground:").and_then(|id| heights.get(id))
                {
                    a.pos[1] = y + SURFACE;
                }
            }
            return Ok(());
        }
        Operation::RoadSpline {
            id,
            points,
            width,
            color,
            connect_start,
            connect_end,
        } => {
            generated_id(&id)?;
            let color = color.unwrap_or_else(|| "#414958".into());
            let samples = spline(&points, width, grid.pitch)?;
            let last = samples.len() - 1;
            for (i, &p) in samples.iter().enumerate() {
                let previous = samples[i.saturating_sub(1)];
                let next = samples[(i + 1).min(last)];
                let delta = next - previous;
                if delta.length() < EPS {
                    return Err(format!("road {id} doubles back at {p:?}").into());
                }
                let tile = &game.actors[grid
                    .below(p)
                    .ok_or_else(|| format!("road {id} outside terrain at {p:?}"))?];
                let length = p.distance(previous).max(p.distance(next));
                let mut tags = vec![
                    "road".into(),
                    format!("route:{id}"),
                    format!("segment:{i},{last}"),
                    format!("ground:{}", tile.id),
                ];
                let link = if i == 0 {
                    connect_start.as_ref()
                } else if i == last {
                    connect_end.as_ref()
                } else {
                    None
                };
                if let Some(link) = link {
                    generated_id(link)?;
                    if link == &id {
                        return Err("road endpoint cannot link to itself".into());
                    }
                    tags.push(format!("connect:{link}"))
                }
                created.push(Actor {
                    id: format!("{id}-{i}"),
                    pos: [p.x, top(tile) + SURFACE, p.y],
                    size: [width, 0.02, length * 1.15],
                    yaw: delta.x.atan2(-delta.y).to_degrees(),
                    color: color.clone(),
                    zone: tile.zone.clone(),
                    tags,
                    ..Actor::default()
                });
            }
            replace = Some(id);
        }
    }
    let keep = |a: &Actor| {
        !replace
            .as_deref()
            .is_some_and(|id| tagged(a, "road") && field(a, "route:") == Some(id))
    };
    let ids = game
        .actors
        .iter()
        .filter(|a| keep(a))
        .map(|a| a.id.as_str())
        .collect::<HashSet<_>>();
    if created.len() + ids.len() > 20000 {
        return Err("terrain edit exceeds actor budget".into());
    }
    for a in &created {
        if ids.contains(a.id.as_str()) {
            return Err(format!("duplicate generated actor {}", a.id).into());
        }
    }
    drop(ids);
    game.actors.retain(keep);
    game.actors.extend(created);
    Ok(())
}

fn spline(points: &[Point], width: f32, cell: f32) -> Result<Vec<Vec2>> {
    if !(2..=256).contains(&points.len()) || !(0.1..=10000.).contains(&width) {
        return Err("road_spline needs 2..256 points and width 0.1..10000".into());
    }
    for &p in points {
        bounds(p)?
    }
    let points: Vec<_> = points.iter().copied().map(xz).collect();
    let mut out = vec![points[0]];
    for (i, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        if a.distance(b) < EPS {
            return Err("coincident road control points".into());
        }
        // Uniform Catmull-Rom with clamped endpoints. A derivative bound from
        // the equivalent Bezier curve keeps samples within half a road width.
        let m0 = (b - points[i.saturating_sub(1)]) * 0.5;
        let m1 = (points[(i + 2).min(points.len() - 1)] - a) * 0.5;
        let bound = m0
            .length()
            .max(m1.length())
            .max(((b - a) * 3. - m0 - m1).length());
        let n = (bound / (0.5 * width.min(cell))).ceil() as usize;
        if n > 4096 - out.len() {
            return Err("road exceeds 4096 modules".into());
        }
        for k in 1..=n {
            let t = k as f32 / n as f32;
            let p = a
                + (b - a) * (t * t * (3. - 2. * t))
                + m0 * (t * (t - 1.).powi(2))
                + m1 * (t * t * (t - 1.));
            if p.distance(*out.last().unwrap()) < EPS {
                return Err("degenerate road sample".into());
            }
            out.push(p);
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(default)]
struct Query {
    zone: Option<String>,
    tiles: Vec<String>,
    max_slope: Option<f32>,
    max_step: f32,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            zone: None,
            tiles: vec![],
            max_slope: None,
            max_step: 0.25,
        }
    }
}

fn address<const N: usize>(a: &Actor, key: &str) -> Result<[u32; N]> {
    let values = field(a, key)
        .unwrap_or_default()
        .split(',')
        .map(str::parse)
        .collect::<std::result::Result<Vec<u32>, _>>();
    values
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| format!("{} invalid {key} tag", a.id).into())
}

#[derive(Default)]
struct Report {
    neighbors: BTreeSet<String>,
    connections: BTreeMap<(String, String), [usize; 2]>,
    diagnostics: Vec<Value>,
    errors: usize,
    edges: usize,
    steepest: f32,
    largest_step: f32,
}

impl Report {
    fn issue(&mut self, kind: &str, a: &Actor, target: &str) {
        self.errors += 1;
        if self.diagnostics.len() < 128 {
            self.diagnostics
                .push(json!({"kind":kind,"id":a.id,"target":target,"zone":a.zone}));
        }
    }

    fn edge(&mut self, a: &Actor, b: &Actor, query: &Query) {
        let rise = (top(a) - top(b)).abs();
        let slope = rise.atan2(xz(a.pos).distance(xz(b.pos))).to_degrees();
        self.edges += 1;
        self.largest_step = self.largest_step.max(rise);
        self.steepest = self.steepest.max(slope);
        let failing = rise > query.max_step + EPS || slope > query.max_slope.unwrap_or(30.) + EPS;
        if failing {
            self.errors += 1;
            if self.diagnostics.len() < 128 {
                self.diagnostics.push(json!({"kind":"slope_or_step","id":a.id,"target":b.id,"step":rise,"slope_degrees":slope}));
            }
        }
        if a.zone != b.zone {
            let pair = if a.zone < b.zone {
                (a.zone.clone(), b.zone.clone())
            } else {
                (b.zone.clone(), a.zone.clone())
            };
            self.connections.entry(pair).or_default()[usize::from(failing)] += 1;
        }
    }
}

pub fn check(game: &Game, args: &Value) -> Result<Value> {
    if !game.is_3d() {
        return Err("terrain needs a 3D project".into());
    }
    let q: Query = serde_json::from_value(args.clone())?;
    if !(0.0..=90.).contains(&q.max_slope.unwrap_or(30.)) || !(0.0..=1e6).contains(&q.max_step) {
        return Err("max_slope must be 0..90 degrees and max_step 0..1000000".into());
    }
    let grid = Grid::index(game)?;
    let ids = q.tiles.iter().map(String::as_str).collect::<HashSet<_>>();
    let mut selected = BTreeSet::new();
    let mut zones = BTreeSet::new();
    for (&k, &i) in &grid.tiles {
        let tile = &game.actors[i];
        if q.zone.as_ref().is_none_or(|z| *z == tile.zone)
            && (ids.is_empty() || ids.contains(tile.id.as_str()))
        {
            selected.insert(k);
            zones.insert(tile.zone.as_str());
        }
    }
    if selected.is_empty() || !ids.is_empty() && ids.len() != selected.len() {
        return Err("no terrain or unknown tile in selection".into());
    }
    let mut report = Report::default();
    let mut scope = HashSet::new();
    for &k in &selected {
        let a = &game.actors[grid.tiles[&k]];
        scope.insert(a.id.as_str());
        let [x, z, w, d] = address(a, "tile:")?;
        if x >= w || z >= d || w > 4096 || d > 4096 {
            return Err(format!("{} invalid tile coordinates", a.id).into());
        }
        for neighbor in near_cells(k) {
            let col = i64::from(x) + i64::from(neighbor.0 - k.0);
            let row = i64::from(z) + i64::from(neighbor.1 - k.1);
            let other = grid.tiles.get(&neighbor).map(|&idx| &game.actors[idx]);
            if (0..i64::from(w)).contains(&col) && (0..i64::from(d)).contains(&row) {
                let expected = format!("{}-{col}-{row}", field(a, "grid:").unwrap());
                if other.is_none_or(|b| b.id != expected) {
                    report.issue("missing_neighbor", a, &expected);
                }
            }
            let Some(b) = other else { continue };
            if !zones.contains(b.zone.as_str()) {
                report.neighbors.insert(b.zone.clone());
            }
            scope.insert(b.id.as_str());
            if neighbor > k || !selected.contains(&neighbor) {
                report.edge(a, b, &q)
            }
        }
    }
    let mut roads = BTreeMap::new();
    let mut ends: BTreeMap<&str, Vec<&Actor>> = BTreeMap::new();
    for a in game.actors.iter().filter(|a| tagged(a, "road")) {
        let route = field(a, "route:").ok_or_else(|| format!("{} missing route tag", a.id))?;
        let [index, last] = address(a, "segment:")?;
        if last == 0
            || last >= 4096
            || index > last
            || roads.insert((route, index), (a, last)).is_some()
        {
            return Err(format!("{} invalid road index", a.id).into());
        }
        if index == 0 || index == last {
            ends.entry(route).or_default().push(a);
        }
    }
    let mut road_count = 0;
    for (&(route, index), &(a, last)) in &roads {
        let ground = field(a, "ground:").unwrap_or_default();
        let under = grid.below(xz(a.pos)).map(|i| &game.actors[i]);
        let in_zone = ids.is_empty() && q.zone.as_ref().is_none_or(|z| z == &a.zone);
        let near_tile =
            scope.contains(ground) || under.is_some_and(|tile| scope.contains(tile.id.as_str()));
        if !in_zone && !near_tile {
            continue;
        }
        road_count += 1;
        if !under.is_some_and(|tile| {
            tile.id == ground
                && tile.zone == a.zone
                && (top(tile) + SURFACE - a.pos[1]).abs() <= EPS
        }) {
            report.issue("stale_ground", a, ground);
        }
        for n in [index.checked_sub(1), (index < last).then_some(index + 1)]
            .into_iter()
            .flatten()
        {
            let Some(&(b, end)) = roads.get(&(route, n)) else {
                report.issue("missing_road_segment", a, &format!("{route}-{n}"));
                continue;
            };
            let gap = xz(a.pos).distance(xz(b.pos));
            if last != end || gap > (a.size[2] + b.size[2]) * 0.5 + EPS {
                report.issue("road_gap", a, &b.id);
            }
        }
        if let Some(link) = field(a, "connect:") {
            let linked = ends.get(link).is_some_and(|targets| {
                targets.iter().any(|b| {
                    xz(a.pos).distance(xz(b.pos)) <= (a.size[0] + b.size[0]) * 0.5 + EPS
                        && (a.pos[1] - b.pos[1]).abs() <= q.max_step + EPS
                })
            });
            if !linked {
                report.issue("disconnected_endpoint", a, link)
            }
        }
    }
    let connections = report
        .connections
        .into_iter()
        .map(|((a, b), [open, blocked])| json!({"zones":[a,b],"open":open,"blocked":blocked}))
        .collect::<Vec<_>>();
    Ok(
        json!({"valid":report.errors==0,"diagnostics":report.diagnostics,"error_count":report.errors,
        "tiles":selected.len(),"roads":road_count,"edges":report.edges,"zones":zones,"neighbors":report.neighbors,
        "connections":connections,"steepest_degrees":report.steepest,"largest_step":report.largest_step}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terrain() -> Game {
        let mut game = Game {
            mode: "third_person".into(),
            ..Game::default()
        };
        for (name, x) in [("west", 0.), ("east", 6.)] {
            edit(&mut game,&json!({"op":"terrain_grid","id":name,"zone":name,"pos":[x,0,0],"cell":2,"count":[3,3]})).unwrap();
        }
        game
    }

    #[test]
    fn controller_climbs_a_quarter_unit_but_stops_at_a_larger_step() {
        let mut game = crate::template::create("first_person", 1).unwrap();
        edit(
            &mut game,
            &json!({"op":"terrain_grid","id":"track","pos":[-2,0,-20],
            "count":[3,12],"cell":2,"zone":"test"}),
        )
        .unwrap();
        edit(
            &mut game,
            &json!({"op":"road_spline","id":"lane",
            "points":[[0,0,0],[0,0,-9],[0,0,-18]],"width":1.6}),
        )
        .unwrap();
        let raise = |amount: f32| {
            json!({"op":"terrain_brush","pos":[0,0,-4],
            "radius":0.9,"mode":"raise","amount":amount})
        };
        edit(&mut game, &raise(0.25)).unwrap();
        assert_eq!(check(&game, &json!({})).unwrap()["valid"], true);
        let mid = crate::sim::replay_at(&game, 50).unwrap();
        let player = mid.actors.iter().find(|a| a.kind == "player").unwrap();
        assert!((player.pos[1] - player.size[1] * 0.5 - 0.25).abs() < EPS);
        assert_eq!(crate::sim::replay(&game).unwrap().phase, "won");
        edit(&mut game, &raise(0.01)).unwrap();
        assert_eq!(check(&game, &json!({})).unwrap()["valid"], false);
        assert!(crate::sim::replay(&game).is_err());
    }

    #[test]
    fn sculpt_rebakes_road_and_reports_neighbor_seam() {
        let mut game = terrain();
        edit(
            &mut game,
            &json!({"op":"road_spline","id":"main","points":[[0,0,0],[4,0,2],[10,0,2]],"width":1}),
        )
        .unwrap();
        let zone = json!({"zone":"east"});
        let report = check(&game, &zone).unwrap();
        assert_eq!(report["valid"], true, "{report}");
        assert_eq!(report["tiles"], 9);
        assert_eq!(report["neighbors"], json!(["west"]));
        assert_eq!(report["connections"][0]["open"], 3);
        let source = game
            .actors
            .iter()
            .find(|a| field(a, "ground:") == Some("west-2-1"))
            .unwrap()
            .id
            .clone();
        edit(&mut game,&json!({"op":"terrain_brush","grid":"west","pos":[4,0,2],"mode":"raise","radius":1,"amount":0.5})).unwrap();
        let report = check(&game, &zone).unwrap();
        assert_eq!(report["error_count"], 1, "{report}");
        assert_eq!(report["connections"][0]["blocked"], 1);
        assert_eq!(report["diagnostics"][0]["target"], "west-2-1");
        assert_eq!(game.actor(&source).unwrap().pos[1], 0.5 + SURFACE);
        assert_eq!(
            check(
                &game,
                &json!({"tiles":["west-2-1"],"max_step":0.5,"max_slope":15})
            )
            .unwrap()["valid"],
            true
        );
        assert_eq!(
            check(
                &game,
                &json!({"tiles":["west-2-1"],"max_step":0.5,"max_slope":10})
            )
            .unwrap()["valid"],
            false
        );
        edit(
            &mut game,
            &json!({"op":"terrain_brush","pos":[4,0,2],"mode":"flatten","radius":1}),
        )
        .unwrap();
        assert_eq!(game.actor(&source).unwrap().pos[1], SURFACE);
        assert_eq!(check(&game, &json!({})).unwrap()["valid"], true);
    }

    #[test]
    fn endpoint_relinks_after_replacement_and_missing_segments_are_reported() {
        let mut game = terrain();
        let spline = |name: &str, points: Value| json!({"op":"road_spline","id":name,"points":points,"width":1});
        let mut first = spline("left", json!([[0, 0, 2], [5, 0, 2]]));
        first["connect_end"] = json!("right");
        edit(&mut game, &first).unwrap();
        edit(&mut game, &spline("right", json!([[8, 0, 2], [10, 0, 2]]))).unwrap();
        let query = json!({});
        assert_eq!(
            check(&game, &query).unwrap()["diagnostics"][0]["kind"],
            "disconnected_endpoint"
        );
        edit(&mut game, &spline("right", json!([[5, 0, 2], [10, 0, 2]]))).unwrap();
        assert_eq!(check(&game, &query).unwrap()["valid"], true);
        game.actors
            .retain(|a| a.id != "right-2" && a.id != "west-1-0");
        let issues = check(&game, &query).unwrap()["diagnostics"].to_string();
        assert!(issues.contains("missing_road_segment") && issues.contains("missing_neighbor"));
    }

    #[test]
    fn smoothing_is_order_independent_and_invalid_operations_do_not_mutate() {
        let mut game = terrain();
        let before = serde_json::to_value(&game).unwrap();
        for cmd in [
            json!({"op":"terrain_grid","id":"same","pos":[0,0,0],"cell":2,"count":[2,2]}),
            json!({"op":"terrain_grid","id":"bad","pos":[101,0,0],"cell":2,"count":[1,1]}),
            json!({"op":"terrain_brush","mode":"flatten","pos":[0,0,0],"radius":-1}),
            json!({"op":"road_spline","id":"broken","points":[[2,0,2],[200,0,0]],"width":2}),
        ] {
            assert!(edit(&mut game, &cmd).is_err());
            assert_eq!(before, serde_json::to_value(&game).unwrap());
        }
        edit(
            &mut game,
            &json!({"op":"terrain_brush","pos":[2,0,2],"radius":1,"mode":"raise","amount":1}),
        )
        .unwrap();
        let mut reversed = game.clone();
        reversed.actors.reverse();
        let smooth =
            json!({"op":"terrain_brush","pos":[2,0,2],"radius":4,"mode":"smooth","flat":true});
        edit(&mut game, &smooth).unwrap();
        edit(&mut reversed, &smooth).unwrap();
        for a in &game.actors {
            assert_eq!(a.pos, reversed.actor(&a.id).unwrap().pos);
        }
        assert!((top(game.actor("west-1-1").unwrap()) - 0.2).abs() < EPS);
    }
}
