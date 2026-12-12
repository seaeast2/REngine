//! Local-space rigid parts and deterministic particles shared by inspection and rendering.
use crate::model::{Actor, Game};
use bevy::math::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

mod glb;
pub use glb::{extract_rig, inspect_glb};

type Point = [f32; 3];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rig {
    pub id: String,
    pub bones: Vec<Bone>,
    pub clips: Vec<Clip>,
    pub ik: Vec<TwoBone>,
    pub sockets: Vec<Socket>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bone {
    pub id: String,
    pub parent: String,
    /// Stable node index in the source GLB, independent of the display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_node: Option<usize>,
    /// Rest transform relative to the parent joint. XYZ angles are in degrees.
    pub offset: Point,
    pub rot: Point,
    /// Box center measured from this joint. Zero size hides a control joint.
    pub center: Point,
    pub size: Point,
    pub color: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub id: String,
    pub duration: u32,
    #[serde(default)]
    pub looping: bool,
    pub tracks: BTreeMap<String, Vec<Key>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Key {
    pub tick: u32,
    pub offset: Point,
    pub rot: Point,
    pub hold: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwoBone {
    /// The parent and grandparent of tip are the elbow and shoulder.
    pub tip: String,
    pub target: Point,
    pub hint: Point,
    #[serde(default)]
    pub target_bone: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Socket {
    pub id: String,
    pub bone: String,
    pub offset: Point,
    pub effect: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effect {
    pub id: String,
    pub seed: u32,
    pub count: u32,
    pub lifetime: u32,
    /// Tick interval between bursts for a persistent emitter.
    pub period: u32,
    pub velocity: Point,
    pub spread: Point,
    pub gravity: Point,
    pub size: f32,
    pub end_size: f32,
    pub color: String,
    pub end_color: String,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            id: String::new(),
            seed: 1,
            count: 12,
            lifetime: 42,
            period: 48,
            velocity: [0., 1.8, 0.],
            spread: [1.5, 1., 1.5],
            gravity: [0., -3., 0.],
            size: 0.12,
            end_size: 0.015,
            color: "#FFF6A0".into(),
            end_color: "#FF803800".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Part {
    pub id: String,
    pub pos: Point,
    pub rotation: [f32; 4],
    pub size: Point,
    pub color: String,
}

pub fn example_effect() -> Effect {
    Effect {
        id: "sparks".into(),
        ..Default::default()
    }
}

pub fn example_rig() -> Rig {
    let mut bones = vec![
        Bone {
            id: "arm".into(),
            offset: [0., 0.4, 0.],
            center: [0., 0.32, 0.],
            size: [0.09, 0.64, 0.09],
            color: "#73CFCE".into(),
            ..Default::default()
        },
        Bone {
            id: "lamp".into(),
            parent: "arm".into(),
            offset: [0., 0.64, 0.],
            size: [0.22; 3],
            color: "#FFE277".into(),
            ..Default::default()
        },
        Bone {
            id: "orbit".into(),
            ..Default::default()
        },
    ];
    for i in 0..4 {
        bones.push(Bone {
            id: format!("light{i}"),
            parent: "orbit".into(),
            rot: [0., 0., i as f32 * 90.],
            center: [0.86, 0., 0.],
            size: [0.08, 0.22, 0.08],
            color: "#A6FFF9".into(),
            ..Default::default()
        });
    }
    let turn = |tick, z| Key {
        tick,
        rot: [0., 0., z],
        ..Default::default()
    };
    Rig {
        id: "beacon".into(),
        bones,
        clips: vec![Clip {
            id: "sway".into(),
            duration: 120,
            looping: true,
            tracks: BTreeMap::from([
                (
                    "arm".into(),
                    vec![turn(0, -26.), turn(60, 26.), turn(120, -26.)],
                ),
                (
                    "orbit".into(),
                    (0..=4).map(|i| turn(i * 30, 90. * i as f32)).collect(),
                ),
            ]),
        }],
        sockets: vec![Socket {
            id: "signal".into(),
            bone: "lamp".into(),
            offset: [0., 0.12, 0.],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn rgba(hex: &str) -> Option<[u8; 4]> {
    let digits = hex.strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut result = [255; 4];
    for i in 0..digits.len() / 2 {
        result[i] = u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(result)
}

fn in_range(p: Point) -> bool {
    p.iter().all(|n| n.abs() <= 1_000_000.)
}

fn check_ids<'a>(scope: &str, ids: impl Iterator<Item = &'a str>, issues: &mut Vec<String>) {
    let mut seen = HashSet::new();
    for id in ids {
        if id.trim().is_empty() || !seen.insert(id) {
            issues.push(format!("{scope}: empty or duplicate ID {id:?}"));
        }
    }
}

fn effect_by_id<'a>(game: &'a Game, id: &str) -> Option<&'a Effect> {
    game.effects.iter().find(|e| e.id == id)
}

fn rig_by_id<'a>(game: &'a Game, id: &str) -> Option<&'a Rig> {
    game.rigs.iter().find(|r| r.id == id)
}

fn validate_rig(game: &Game, rig: &Rig, issues: &mut Vec<String>) {
    let scope = format!("rig {}", rig.id);
    if !(1..=512).contains(&rig.bones.len()) || rig.ik.len() > 32 || rig.sockets.len() > 64 {
        issues.push(format!(
            "{scope}: expected 1..512 bones, <=32 IK constraints and <=64 sockets"
        ));
        return;
    }
    check_ids(
        &format!("{scope}.bones"),
        rig.bones.iter().map(|b| b.id.as_str()),
        issues,
    );
    check_ids(
        &format!("{scope}.clips"),
        rig.clips.iter().map(|c| c.id.as_str()),
        issues,
    );
    check_ids(
        &format!("{scope}.sockets"),
        rig.sockets.iter().map(|s| s.id.as_str()),
        issues,
    );
    let mut seen = BTreeMap::new();
    let mut bound = HashSet::new();
    for bone in &rig.bones {
        if bone.source_node.is_some_and(|node| !bound.insert(node)) {
            issues.push(format!("{scope}.{}: duplicate GLB node binding", bone.id));
        }
        if !bone.parent.is_empty() && !seen.contains_key(&bone.parent) {
            issues.push(format!(
                "{scope}.{}: parent {} must exist before child",
                bone.id, bone.parent
            ));
        }
        if ![bone.rot, bone.offset, bone.center, bone.size]
            .into_iter()
            .all(in_range)
            || (bone.size != [0.; 3]
                && (bone.size.iter().any(|&v| v <= 0.) || rgba(&bone.color).is_none()))
        {
            issues.push(format!(
                "{scope}.{}: invalid transform, size or color",
                bone.id
            ));
        }
        seen.insert(&bone.id, bone);
    }
    for clip in &rig.clips {
        if clip.duration == 0 || clip.tracks.is_empty() {
            issues.push(format!(
                "{scope}.{}: clip requires duration > 0 and tracks",
                clip.id
            ));
        }
        for (id, keys) in &clip.tracks {
            if !seen.contains_key(id)
                || keys.is_empty()
                || keys.windows(2).any(|pair| pair[1].tick <= pair[0].tick)
                || keys
                    .iter()
                    .any(|k| k.tick > clip.duration || !in_range(k.rot) || !in_range(k.offset))
            {
                issues.push(format!(
                    "{scope}.{}.{}: expected a known bone and ordered keys within duration",
                    clip.id, id
                ));
            }
        }
    }
    for chain in &rig.ik {
        let tip = seen.get(&chain.tip);
        let mid = tip.and_then(|t| seen.get(&t.parent));
        let root = mid.and_then(|m| seen.get(&m.parent));
        if root.is_none()
            || [tip, mid]
                .iter()
                .flatten()
                .any(|b| Vec3::from(b.offset).length() < 0.0001)
            || !in_range(chain.target)
            || !in_range(chain.hint)
            || (!chain.target_bone.is_empty() && !seen.contains_key(&chain.target_bone))
        {
            issues.push(format!(
                "{scope}.ik.{}: need two nonzero segments and a valid target/hint",
                chain.tip
            ));
        }
    }
    let mut count = 0;
    for socket in &rig.sockets {
        if !seen.contains_key(&socket.bone) || !in_range(socket.offset) {
            issues.push(format!(
                "{scope}.{}: invalid socket offset or bone {}",
                socket.id, socket.bone
            ));
        }
        if !socket.effect.is_empty() {
            if let Some(effect) = effect_by_id(game, &socket.effect) {
                count += u64::from(effect.count);
            } else {
                issues.push(format!(
                    "{scope}.{}: missing effect {}",
                    socket.id, socket.effect
                ));
            }
        }
    }
    if count > 1024 {
        issues.push(format!("{scope}: socket emitters exceed 1024 particles"));
    }
}

pub fn validate(game: &Game) -> Vec<String> {
    let mut issues = Vec::new();
    check_ids("rigs", game.rigs.iter().map(|r| r.id.as_str()), &mut issues);
    check_ids(
        "effects",
        game.effects.iter().map(|e| e.id.as_str()),
        &mut issues,
    );
    for fx in &game.effects {
        if !(1..=256).contains(&fx.count)
            || !(1..=36_000).contains(&fx.lifetime)
            || fx.period < fx.lifetime
            || ![
                fx.velocity,
                fx.spread,
                fx.gravity,
                [fx.size, fx.end_size, 0.],
            ]
            .into_iter()
            .all(in_range)
            || fx.spread.iter().any(|&v| v < 0.)
            || fx.size <= 0.
            || fx.end_size < 0.
            || rgba(&fx.color).is_none()
            || rgba(&fx.end_color).is_none()
        {
            issues.push(format!("effect {}: check count 1..256, lifetime 1..36000 <= period, motion, sizes and #RRGGBB[AA] colors", fx.id));
        }
    }
    for rig in &game.rigs {
        validate_rig(game, rig, &mut issues);
    }
    for actor in game.actors.iter().chain(&game.prefabs) {
        if !actor.effect.is_empty() && effect_by_id(game, &actor.effect).is_none() {
            issues.push(format!(
                "actor {}: missing effect {}",
                actor.id, actor.effect
            ));
        }
        let rig = rig_by_id(game, &actor.rig);
        if !actor.rig.is_empty() && rig.is_none() {
            issues.push(format!("actor {}: missing rig {}", actor.id, actor.rig));
        }
        if !actor.clip.is_empty()
            && !rig.is_some_and(|r| r.clips.iter().any(|clip| clip.id == actor.clip))
        {
            issues.push(format!(
                "actor {}: missing clip {} on rig {}",
                actor.id, actor.clip, actor.rig
            ));
        }
    }
    issues
}

#[derive(Clone, Copy, Default)]
struct Pose {
    pos: Vec3,
    rot: Quat,
}

fn rotation(xyz: Point) -> Quat {
    let [x, y, z] = xyz.map(f32::to_radians);
    Quat::from_euler(EulerRot::XYZ, x, y, z)
}

impl Pose {
    fn point(self, point: Point) -> Vec3 {
        self.pos + self.rot * Vec3::from(point)
    }
    fn child(self, local: Pose) -> Pose {
        Pose {
            pos: self.pos + self.rot * local.pos,
            rot: (self.rot * local.rot).normalize(),
        }
    }
}

fn interpolate(keys: &[Key], tick: u32) -> Pose {
    let i = keys.partition_point(|key| key.tick <= tick);
    let a = &keys[i.saturating_sub(1)];
    let b = keys.get(i).unwrap_or(a);
    let t = if a.hold || b.tick <= a.tick {
        0.
    } else {
        (tick - a.tick) as f32 / (b.tick - a.tick) as f32
    };
    Pose {
        pos: Vec3::from(a.offset).lerp(Vec3::from(b.offset), t),
        rot: rotation(a.rot).slerp(rotation(b.rot), t),
    }
}

struct Skeleton<'a> {
    indices: BTreeMap<&'a str, usize>,
    parents: Vec<Option<usize>>,
    local: Vec<Pose>,
    model: Vec<Pose>,
}

impl<'a> Skeleton<'a> {
    fn pose(rig: &'a Rig, clip_id: &str, tick: u64) -> Self {
        let clip = rig.clips.iter().find(|c| c.id == clip_id);
        let time = clip.map_or(0, |clip| {
            let duration = u64::from(clip.duration.max(1));
            if clip.looping {
                (tick % duration) as u32
            } else {
                tick.min(duration) as u32
            }
        });
        let mut indices = BTreeMap::new();
        let mut parents = Vec::with_capacity(rig.bones.len());
        let mut local = Vec::with_capacity(rig.bones.len());
        for (i, bone) in rig.bones.iter().enumerate() {
            parents.push(indices.get(bone.parent.as_str()).copied());
            indices.insert(bone.id.as_str(), i);
            let delta = clip
                .and_then(|c| c.tracks.get(&bone.id))
                .filter(|keys| !keys.is_empty())
                .map_or_else(Pose::default, |keys| interpolate(keys, time));
            local.push(Pose {
                pos: Vec3::from(bone.offset) + delta.pos,
                rot: rotation(bone.rot) * delta.rot,
            });
        }
        let mut skel = Self {
            indices,
            parents,
            local,
            model: vec![Pose::default(); rig.bones.len()],
        };
        skel.propagate();
        for chain in &rig.ik {
            skel.solve(chain);
        }
        skel
    }

    fn parent_pose(&self, i: usize) -> Pose {
        self.parents[i].map_or_else(Pose::default, |parent| self.model[parent])
    }

    // Authored and imported bones are parent-first, so propagation needs no recursion.
    fn propagate(&mut self) {
        for (i, &local) in self.local.iter().enumerate() {
            self.model[i] = self.parent_pose(i).child(local);
        }
    }

    fn aim(&mut self, joint: usize, child: usize, to: Vec3) {
        let current = self.model[joint];
        let Some(axis) = (self.model[child].pos - current.pos).try_normalize() else {
            return;
        };
        let Some(target) = (to - current.pos).try_normalize() else {
            return;
        };
        let turn = Quat::from_rotation_arc(axis, target);
        self.local[joint].rot = self.parent_pose(joint).rot.inverse() * turn * current.rot;
        self.propagate();
    }

    fn solve(&mut self, chain: &TwoBone) {
        let Some(&tip) = self.indices.get(chain.tip.as_str()) else {
            return;
        };
        let Some(mid) = self.parents[tip] else { return };
        let Some(root) = self.parents[mid] else {
            return;
        };
        let target = self.indices.get(chain.target_bone.as_str()).map_or_else(
            || Vec3::from(chain.target),
            |&i| self.model[i].point(chain.target),
        );
        let origin = self.model[root].pos;
        let first = self.model[mid].pos - origin;
        let a = first.length();
        let b = (self.model[tip].pos - self.model[mid].pos).length();
        if a < 1e-5 || b < 1e-5 {
            return;
        }
        // Project hint onto the bend plane, then solve the triangle by cosine rule.
        let direction = (target - origin).try_normalize().unwrap_or(first / a);
        let hint = Vec3::from(chain.hint) - origin;
        let bend = (hint - direction * hint.dot(direction))
            .try_normalize()
            .unwrap_or_else(|| direction.any_orthonormal_vector());
        let d = (target - origin)
            .length()
            .clamp((a - b).abs().max(1e-5), a + b);
        let along = ((d * d + a * a - b * b) / (2. * d)).clamp(-a, a);
        let height = (a * a - along * along).max(0.).sqrt();
        self.aim(root, mid, origin + direction * along + bend * height);
        self.aim(mid, tip, origin + direction * d);
    }
}

fn tint(start: [u8; 4], end: [u8; 4], t: f32) -> String {
    let [r, g, b, a] =
        std::array::from_fn(|i| (start[i] as f32 * (1. - t) + end[i] as f32 * t).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

/// A single burst. Age is relative to the event, in 60 Hz ticks.
pub fn particles(effect: &Effect, origin: Point, age: u64) -> Vec<Part> {
    if age >= u64::from(effect.lifetime) {
        return vec![];
    }
    let t = age as f32 / 60.;
    let f = age as f32 / effect.lifetime as f32;
    let color = tint(
        rgba(&effect.color).unwrap_or([255; 4]),
        rgba(&effect.end_color).unwrap_or([0; 4]),
        f,
    );
    let size = effect.size * (1. - f) + effect.end_size * f;
    let mut state = effect.seed;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        ((state >> 8) as f32 / 8388608.) - 1.
    };
    let center = Vec3::from(origin)
        + Vec3::from(effect.velocity) * t
        + Vec3::from(effect.gravity) * (0.5 * t * t);
    (0..effect.count.min(256))
        .map(|i| {
            let spread = Vec3::new(random(), random(), random()) * Vec3::from(effect.spread);
            Part {
                id: format!("fx/{i}"),
                pos: (center + spread * t).to_array(),
                rotation: Quat::from_rotation_z(random() * 6. * t).to_array(),
                size: [size; 3],
                color: color.clone(),
            }
        })
        .collect()
}

#[derive(Default, Serialize)]
struct Sample {
    tick: u64,
    bones: BTreeMap<String, Value>,
    sockets: BTreeMap<String, Value>,
    parts: Vec<Part>,
}

fn evaluate(game: &Game, actor: &Actor, tick: u64, inspect: bool) -> Sample {
    let mut out = Sample {
        tick,
        ..Default::default()
    };
    if let Some(fx) = effect_by_id(game, &actor.effect) {
        out.parts
            .extend(particles(fx, actor.pos, tick % u64::from(fx.period.max(1))));
    }
    let Some(rig) = rig_by_id(game, &actor.rig) else {
        return out;
    };
    let skeleton = Skeleton::pose(rig, &actor.clip, tick);
    let yaw = actor.yaw.to_radians();
    let root = Pose {
        pos: Vec3::from(actor.pos),
        rot: if game.is_3d() {
            Quat::from_rotation_y(-yaw)
        } else {
            Quat::from_rotation_z(yaw)
        },
    };
    // A GLB instance scales the whole model before the actor rotates it.
    // Authored box rigs use absolute world units, independent of collider size.
    let scale = if game.is_3d() && rig.bones.iter().any(|b| b.source_node.is_some()) {
        Vec3::from(actor.size)
    } else {
        Vec3::ONE
    };
    let world_point = |p: Vec3| (root.pos + root.rot * (scale * p)).to_array();
    for (bone, &model) in rig.bones.iter().zip(&skeleton.model) {
        let rotation = (root.rot * model.rot).to_array();
        if inspect {
            out.bones.insert(
                bone.id.clone(),
                json!({"pos":world_point(model.pos),"rotation":rotation}),
            );
        }
        if bone.size != [0.; 3] {
            out.parts.push(Part {
                id: format!("bone/{}", bone.id),
                pos: world_point(model.point(bone.center)),
                size: (Vec3::from(bone.size) * scale).to_array(),
                rotation,
                color: bone.color.clone(),
            });
        }
    }
    for socket in &rig.sockets {
        let Some(&i) = skeleton.indices.get(socket.bone.as_str()) else {
            continue;
        };
        let model = skeleton.model[i];
        let point = world_point(model.point(socket.offset));
        if inspect {
            out.sockets.insert(
                socket.id.clone(),
                json!({"pos":point,"rotation":(root.rot*model.rot).to_array()}),
            );
        }
        if let Some(fx) = effect_by_id(game, &socket.effect) {
            for mut p in particles(fx, point, tick % u64::from(fx.period.max(1))) {
                p.id = format!("socket/{}/{}", socket.id, p.id);
                out.parts.push(p);
            }
        }
    }
    out
}

#[cfg(feature = "render")]
pub fn draw(game: &Game, actor: &Actor, tick: u64) -> Vec<Part> {
    if actor.rig.is_empty() && actor.effect.is_empty() {
        return vec![];
    }
    evaluate(game, actor, tick, false).parts
}

/// Local transforms of imported joints after animation and IK. A procedurally
/// authored rig with no GLB bindings leaves the model hierarchy unchanged.
pub fn skin_pose(game: &Game, actor: &Actor, tick: u64) -> BTreeMap<usize, (Point, [f32; 4])> {
    let Some(rig) = rig_by_id(game, &actor.rig) else {
        return BTreeMap::new();
    };
    let skeleton = Skeleton::pose(rig, &actor.clip, tick);
    rig.bones
        .iter()
        .zip(skeleton.local)
        .filter_map(|(bone, local)| {
            Some((
                bone.source_node?,
                (local.pos.to_array(), local.rot.to_array()),
            ))
        })
        .collect()
}

/// Accept a scene actor, an isolated rig (optionally a clip), or one effect burst.
pub fn sample(game: &Game, request: &Value) -> Result<Value, String> {
    if let Some(issue) = validate(game).into_iter().next() {
        return Err(issue);
    }
    let tick = match request.get("tick") {
        None => 0,
        Some(t) => t.as_u64().ok_or("tick must be a nonnegative integer")?,
    };
    if ["actor", "rig", "effect"]
        .iter()
        .filter(|&&k| request.get(k).is_some())
        .count()
        != 1
    {
        return Err("expected exactly one of actor, rig or effect".into());
    }
    if let Some(id) = request["effect"].as_str() {
        let fx = effect_by_id(game, id).ok_or_else(|| format!("missing effect {id}"))?;
        return Ok(json!({"tick":tick,"effect":id,"parts":particles(fx,[0.;3],tick)}));
    }
    let mut actor = if let Some(id) = request["actor"].as_str() {
        game.actor(id)
            .ok_or_else(|| format!("missing actor {id}"))?
            .clone()
    } else {
        let rig = request["rig"].as_str().ok_or("expected string ID")?;
        rig_by_id(game, rig).ok_or_else(|| format!("missing rig {rig}"))?;
        Actor {
            rig: rig.into(),
            ..Default::default()
        }
    };
    if let Some(clip) = request.get("clip") {
        let id = clip.as_str().ok_or("expected string clip ID")?;
        if !id.is_empty()
            && !rig_by_id(game, &actor.rig).is_some_and(|r| r.clips.iter().any(|c| c.id == id))
        {
            return Err(format!("missing clip {id} on rig {}", actor.rig));
        }
        actor.clip = id.into();
    }
    serde_json::to_value(evaluate(game, &actor, tick, true)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Game {
        let mut rig = example_rig();
        rig.sockets[0].effect = "sparks".into();
        Game {
            actors: vec![Actor {
                id: "unit".into(),
                rig: "beacon".into(),
                clip: "sway".into(),
                pos: [2., 1., 0.],
                ..Default::default()
            }],
            rigs: vec![rig],
            effects: vec![example_effect()],
            ..Default::default()
        }
    }

    #[test]
    fn playback_and_sample_share_world_space_joints_and_emitters() {
        let game = scene();
        let query = |tick| sample(&game, &json!({"actor":"unit","tick":tick})).unwrap();
        let mid = query(30);
        let tip = &mid["sockets"]["signal"]["pos"];
        assert!((tip[0].as_f64().unwrap() - 2.).abs() < 0.001);
        assert!((tip[1].as_f64().unwrap() - 2.16).abs() < 0.001);
        assert_eq!(mid["parts"], query(270)["parts"]);
        assert_ne!(mid["bones"], query(60)["bones"]);
        assert_eq!(mid["parts"].as_array().unwrap().len(), 18);
        #[cfg(feature = "render")]
        assert_eq!(mid["parts"], json!(draw(&game, &game.actors[0], 30)));
        assert!(sample(&game, &json!({"actor":"unit","clip":"missing"})).is_err());
        assert!(sample(&game, &json!({"effect":"sparks","tick":-1})).is_err());
    }

    #[test]
    fn inverse_kinematics_solves_in_parent_space_and_preserves_length() {
        let mut rig: Rig = serde_json::from_value(json!({
            "id":"arm",
            "bones":[
                {"id":"parent","rot":[15,20,55]},
                {"id":"shoulder","parent":"parent"},
                {"id":"elbow","parent":"shoulder","offset":[0,1,0]},
                {"id":"hand","parent":"elbow","offset":[0,1,0]},
                {"id":"marker","parent":"hand","offset":[0,0.5,0]}
            ],
            "ik":[{"tip":"hand","target":[1,0,1],"hint":[0,1,0]}]
        }))
        .unwrap();
        let skel = Skeleton::pose(&rig, "", 0);
        assert!(skel.model[3].pos.abs_diff_eq(Vec3::new(1., 0., 1.), 0.001));
        assert!(skel.model[2].pos.y > 0.);
        assert!((skel.model[4].pos.distance(skel.model[3].pos) - 0.5).abs() < 0.001);
        rig.ik[0].target = [0., 10., 0.];
        let extended = Skeleton::pose(&rig, "", 0);
        assert!(extended.model[3].pos.abs_diff_eq(Vec3::Y * 2., 0.001));
    }

    #[test]
    fn extracted_socket_matches_scaled_and_turned_glb() {
        let mut game = scene();
        game.mode = "third_person".into();
        game.actors[0].yaw = 90.;
        game.actors[0].size = [1., 2., 3.];
        game.actors[0].clip.clear();
        game.rigs[0].bones[0].source_node = Some(0);
        game.rigs[0].bones[0].offset = [0.; 3];
        game.rigs[0].bones[1].offset = [0., 0., -1.];
        game.rigs[0].sockets[0].offset = [0., 0., -0.5];
        let result = sample(&game, &json!({"actor":"unit"})).unwrap();
        let actual: Point =
            serde_json::from_value(result["sockets"]["signal"]["pos"].clone()).unwrap();
        assert!(Vec3::from(actual).abs_diff_eq(Vec3::new(6.5, 1., 0.), 0.00001));
    }

    #[test]
    fn no_drift_across_effect_replays() {
        let mut e = example_effect();
        let p = particles(&e, [1., 0., 0.], 15);
        assert_eq!(p, particles(&e, [1., 0., 0.], 15));
        assert!(particles(&e, [0.; 3], 42).is_empty());
        e.seed += 1;
        assert_ne!(p, particles(&e, [1., 0., 0.], 15));
        e.spread = [0.; 3];
        assert!((particles(&e, [0.; 3], 30)[0].pos[1] - 0.525).abs() < 0.00001);
    }

    #[test]
    fn refuses_invalid_references_cycles_key_order_and_color() {
        let mut game = scene();
        assert!(validate(&game).is_empty());
        game.rigs[0].bones[0].parent = "lamp".into();
        game.rigs[0].clips[0].tracks.get_mut("arm").unwrap()[1].tick = 0;
        game.rigs[0].sockets[0].effect = "absent".into();
        game.effects[0].color = "#☀☀".into();
        game.actors[0].clip = "missing".into();
        let issues = validate(&game).join(" ");
        for expected in ["parent", "ordered", "absent", "sparks", "missing"] {
            assert!(issues.contains(expected), "{issues}");
        }
    }
}
