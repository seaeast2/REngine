//! Local actors own their last observation and route. A sound carries a fixed
//! source position, never a handle for querying the player's next position.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Default, Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
enum Goal {
    #[default]
    Wander,
    Investigate,
    Pursue,
    Search,
    Flee,
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Brain {
    pub(super) id: String,
    pub(super) walking: bool,
    // None owns a detailed local simulation. Some owns one sector record
    // instead, while the authored actor stores its last valid crossing point.
    sector: Option<[i32; 2]>,
    rng: u64,
    goal: Goal,
    at: [f32; 3],
    until: u32,
    last_heard: u32,
    route: Vec<[f32; 3]>,
    replan: u32,
    stunned: u32,
    contact: u32,
    next_hit: u32,
    pressure: u32,
    grabbed: bool,
}

impl Brain {
    pub(super) fn new(a: &Actor, seed: u64) -> Self {
        let rng =
            a.id.bytes()
                .fold(seed, |x, b| x.wrapping_mul(16777619) ^ b as u64);
        Self {
            id: a.id.clone(),
            rng: rng.max(1),
            at: a.pos,
            until: 30 + (rng % 180) as u32,
            ..Self::default()
        }
    }

    // Independent streams keep a hidden extra actor from perturbing the others.
    fn next(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng as u32
    }

    fn target(&mut self, goal: Goal, point: Vec3, until: u32) {
        if self.goal != goal || Vec3::from_array(self.at).distance_squared(point) > 1. {
            self.route.clear();
            self.replan = 0;
            self.pressure = 0;
        }
        self.at = point.to_array();
        self.goal = goal;
        self.until = until;
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Noise {
    tick: u32,
    at: [f32; 3],
    cue: String,
    heard: BTreeMap<String, u16>,
}

const RANGES: [f32; 5] = [0., 3., 8., 16., 32.];
const CONTACT: f32 = 0.8;
const BODY: f32 = 0.28;
const SECTOR_WIDTH: f32 = 6.;

fn sector_of(p: Vec3) -> [i32; 2] {
    (p.xz() / SECTOR_WIDTH).floor().as_ivec2().to_array()
}

impl State {
    pub(super) fn agents_invalid(&self, sim: &Simulation) -> bool {
        let mut ids = BTreeSet::new();
        let valid = |p: &[f32; 3]| p.iter().all(|x| x.is_finite() && x.abs() < 10000.);
        self.agents.iter().any(|b| {
            !ids.insert(&b.id)
                || !sim.has_actor(&b.id)
                || b.sector.is_some_and(|zone| {
                    self.settings.days == 1
                        || !sim.state.hidden.contains(&b.id)
                        || b.walking
                        || b.contact != 0
                        || sector_of(pos(sim.actor(&b.id))) != zone
                })
                || !valid(&b.at)
                || b.rng == 0
                || b.route.len() > 2048
                || b.route.iter().any(|q| !valid(q))
                || b.last_heard > self.ticks
                || b.contact > self.ticks
                || b.pressure > 3 * HZ
                || (b.grabbed && b.contact == 0)
        }) || self.noise.len() > 128
            || self.noise.iter().any(|n| {
                n.tick > self.ticks
                    || !valid(&n.at)
                    || n.cue.len() > 128
                    || n.heard.iter().any(|(id, v)| !ids.contains(id) || *v > 3200)
            })
    }

    /// Compare the straight sound path with paths through nearby doorways.
    /// Crossing a pane and crossing an open gap have different costs.
    fn sound_path(&self, sim: &Simulation, p: Vec3, q: Vec3, range: f32) -> f32 {
        let mut cost = self.scene.sound_cost(p, q);
        if cost <= p.distance(q) + 0.001 {
            return cost;
        }
        for &i in &self.scene.interact {
            let a = &sim.game.actors[i];
            let penalty = match kind(a) {
                "A04" | "A05" | "A16" => 5.,
                "A06" | "A07" => 3.,
                "A10" => 0.,
                _ => continue,
            };
            let mid = pos(a);
            if p.distance(mid) + q.distance(mid) > cost.min(range) {
                continue;
            }
            let axis = if a.size[0] < a.size[2] { 0 } else { 2 };
            if (p[axis] - mid[axis]) * (q[axis] - mid[axis]) >= 0. {
                continue;
            }
            let mut offset = Vec3::ZERO;
            offset[axis] = (p[axis] - mid[axis]).signum() * (a.size[axis] * 0.5 + 0.025);
            let through = self.scene.sound_cost(p, mid + offset)
                + self.scene.sound_cost(mid - offset, q)
                + 2. * offset.length()
                + if self.open.contains(&a.id) {
                    0.
                } else {
                    penalty
                };
            cost = cost.min(through);
        }
        cost
    }

    pub(super) fn hears_stationary(&self, sim: &Simulation, p: Vec3, level: u8) -> bool {
        let listener = pos(sim.actor(&sim.player));
        let range = RANGES[level.min(4) as usize];
        p.distance_squared(listener) <= range * range
            && self.sound_path(sim, p, listener, range) <= range
    }

    pub(super) fn sound(&mut self, sim: &mut Simulation, p: Vec3, level: u8, cue: &str) {
        let range = RANGES[level.min(4) as usize];
        if range == 0. {
            return;
        }
        self.inventory.noise(level);
        let listener = pos(sim.actor(&sim.player));
        if p.distance_squared(listener) < 0.1
            || (cue == "radio" && self.bulletin_time())
            || (matches!(cue, "alarm" | "receiver") && self.hears_stationary(sim, p, level))
            || (listener.distance_squared(p) <= range * range
                && self.cone(sim).sees(&self.scene, p, ""))
        {
            sim.cue(if cue == "receiver" { "radio" } else { cue });
        }
        let mut heard = BTreeMap::new();
        for b in &self.agents {
            if b.id.is_empty() || b.sector.is_some() {
                continue;
            }
            let q = pos(sim.actor(&b.id));
            if p.distance_squared(q) <= range * range {
                let cost = self.sound_path(sim, p, q, range);
                if cost <= range {
                    heard.insert(b.id.clone(), ((range - cost) * 100.).round() as u16);
                }
            }
        }
        if !heard.is_empty() {
            if self.noise.len() == 128 {
                self.noise.remove(0);
            }
            self.noise.push(Noise {
                tick: self.ticks,
                at: p.to_array(),
                cue: cue.into(),
                heard,
            });
        }
    }

    /// A fixed-width step checks the whole swept path, including thin panels.
    fn can_step(&self, p: Vec3, q: Vec3) -> bool {
        q.xz().abs().max_element() <= self.settings.half_extent - BODY
            && (q.y <= 3. || self.scene.bridge(q))
            && !(self.depth() > 0.45
                && self.scene.low(q)
                && (!self.scene.low(p) || q.x.abs() < p.x.abs()))
            && !self.scene.blocked(q, BODY, 1.42, "")
    }

    /// Bounded half-metre A* only runs when direct progress is blocked.
    /// Cardinal neighbours have overlapping body footprints. Save the reverse
    /// route so following a waypoint is O(1) and resuming makes the same choice.
    fn route(&self, p: Vec3, dest: Vec3, radius: f32) -> Vec<[f32; 3]> {
        let goal = ((dest.xz() - p.xz()) * 2.).round().as_ivec2();
        let h = |x: i32, z: i32| (goal.x - x).abs() + (goal.y - z).abs();
        let point = |x: i32, z: i32| p + Vec3::new(x as f32 * 0.5, 0., z as f32 * 0.5);
        let mut open = BinaryHeap::from([Reverse((h(0, 0), 0, 0, 0))]);
        let mut visited = BTreeMap::from([((0, 0), (0, (0, 0)))]);
        while let Some(Reverse((_, d, x, z))) = open.pop() {
            if visited.len() > 2048 {
                break;
            }
            if visited[&(x, z)].0 != d {
                continue;
            }
            if point(x, z).xz().distance_squared(dest.xz()) < radius * radius {
                let mut path = Vec::new();
                let mut at = (x, z);
                while at != (0, 0) {
                    path.push(point(at.0, at.1).to_array());
                    at = visited[&at].1;
                }
                return path;
            }
            for (u, v) in [(x + 1, z), (x, z + 1), (x - 1, z), (x, z - 1)] {
                if visited.get(&(u, v)).is_some_and(|(g, _)| *g <= d + 1) {
                    continue;
                }
                if self.can_step(point(x, z), point(u, v)) {
                    visited.insert((u, v), (d + 1, (x, z)));
                    open.push(Reverse((d + 1 + h(u, v), d + 1, u, v)));
                }
            }
        }
        Vec::new()
    }

    // If there is no open route, approach a real portal whose opposite side
    // leads into the target space. A wall next to it cannot take door damage.
    fn approach_gate(&self, sim: &Simulation, p: Vec3, dest: Vec3) -> Vec<[f32; 3]> {
        let mut candidates = Vec::new();
        for &i in &self.scene.interact {
            let a = &sim.game.actors[i];
            if self.open.contains(&a.id)
                || !matches!(
                    kind(a),
                    "A04" | "A05" | "A06" | "A07" | "A10" | "A16" | "A17"
                )
            {
                continue;
            }
            let axis = if a.size[0] < a.size[2] { 0 } else { 2 };
            let mut center = pos(a);
            if (p[axis] - center[axis]) * (dest[axis] - center[axis]) >= 0.
                || (center.y - p.y).abs() > 1.5
            {
                continue;
            }
            center.y = p.y;
            let mut normal = Vec3::ZERO;
            normal[axis] = (p[axis] - center[axis]).signum() * (a.size[axis] * 0.5 + 0.65);
            let near = center + normal;
            if !self.scene.clear(center - normal, dest, &a.id, false) || !self.can_step(p, near) {
                continue;
            }
            candidates.push((
                p.distance(near) + center.distance(dest),
                &a.id,
                near,
                center,
            ));
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
        for (_, _, near, center) in candidates.into_iter().take(2) {
            if p.distance_squared(near) < 0.5 * 0.5 {
                return vec![center.to_array()];
            }
            let mut path = self.route(p, near, 0.45);
            if !path.is_empty() {
                path.insert(0, center.to_array());
                return path;
            }
        }
        Vec::new()
    }

    fn clear_body(&self, sim: &Simulation, id: &str, old: Vec3, next: Vec3) -> bool {
        if !self.can_step(old, next) || self.cabin_at(sim, next) {
            return false;
        }
        let closer = |p: Vec3| {
            (p.y - next.y).abs() < 1.1
                && p.xz().distance_squared(next.xz()) < 0.6 * 0.6
                && p.xz().distance_squared(next.xz()) < p.xz().distance_squared(old.xz())
        };
        !closer(pos(sim.actor(&sim.player)))
            && !self.agents.iter().any(|b| {
                b.sector.is_none()
                    && !b.id.is_empty()
                    && b.id != id
                    && closer(pos(sim.actor(&b.id)))
            })
    }

    pub(super) fn push(&mut self, sim: &mut Simulation) {
        if self.grapple {
            if self.stamina < 25. {
                self.tip("이탈하려면 기력이 25 필요합니다");
                return;
            }
            for b in self.agents.iter_mut().filter(|b| b.grabbed) {
                b.stunned = self.ticks + 45;
                b.contact = 0;
                b.grabbed = false;
            }
            self.grapple = false;
            self.stamina -= 25.;
            self.tip("붙잡힘에서 벗어났습니다");
            return;
        }
        let p = pos(sim.actor(&sim.player));
        let selected = self
            .agents
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let a = sim.actor(&b.id);
                let q = pos(a);
                let d = q.distance_squared(p);
                (d <= CONTACT * CONTACT
                    && matches!(kind(a), "L01" | "L02" | "L03")
                    && self.has_geometry(a, &self.sight.cone)
                    && self.scene.clear(p, q, "", true))
                .then_some((i, d))
            })
            .min_by(|(i, d), (j, e)| {
                d.total_cmp(e)
                    .then(self.agents[*i].id.cmp(&self.agents[*j].id))
            });
        let Some((i, _)) = selected else {
            return;
        };
        if self.inventory.held().is_some() {
            self.tip("먼저 양손 짐을 내려놓으세요");
            return;
        }
        if self.stamina < 18. {
            self.tip("밀어내려면 기력이 18 필요합니다");
            return;
        }
        let id = &self.agents[i].id;
        let mut q = pos(sim.actor(id));
        let step = flat((q - p).xz().normalize_or_zero()) * 0.1;
        for _ in 0..9 {
            if !self.clear_body(sim, id, q, q + step) {
                break;
            }
            q += step;
        }
        sim.change(id, |a| a.pos = q.to_array());
        self.agents[i].stunned = self.ticks + 40;
        self.agents[i].contact = 0;
        self.stamina -= 18.;
        self.sound(sim, p, 2, "action");
    }

    fn pressure(&mut self, sim: &Simulation, brain: &mut Brain, p: Vec3, aim: Vec2) {
        // Only a panel within arm's reach, on the attempted route, can change.
        let next = p + flat(aim) * 0.35;
        let gate = self
            .scene
            .interact
            .iter()
            .map(|i| &sim.game.actors[*i])
            .find(|a| {
                if !matches!(
                    kind(a),
                    "A04" | "A05" | "A06" | "A07" | "A10" | "A16" | "A17"
                ) || self.open.contains(&a.id)
                {
                    return false;
                }
                let half = Vec3::from_array(a.size) * 0.5;
                let hit = next.clamp(pos(a) - half, pos(a) + half);
                (hit.y - p.y).abs() < 1.
                    && hit.xz().distance_squared(next.xz()) < BODY * BODY
                    && self.scene.clear(p, hit, &a.id, true)
            });
        let Some(a) = gate else {
            brain.pressure = 0;
            return;
        };
        brain.pressure += 1;
        let interval = if kind(sim.actor(&brain.id)) == "L03" {
            HZ * 2
        } else {
            HZ * 3
        };
        if brain.pressure < interval {
            return;
        }
        brain.pressure = 0;
        let hp = self
            .door_hp
            .entry(a.id.clone())
            .or_insert(if kind(a) == "A07" { 2 } else { 4 });
        *hp = hp.saturating_sub(1);
        if *hp == 0 {
            self.locked.remove(&a.id);
            self.open.insert(a.id.clone());
            brain.route.clear();
            brain.replan = 0;
            self.rebuild(sim);
        }
    }

    fn follow(&mut self, sim: &mut Simulation, b: &mut Brain, p: Vec3, animal: bool) {
        let destination = Vec3::from_array(b.at);
        let mut speed = match b.goal {
            Goal::Pursue => 1.9,
            Goal::Flee => 2.5,
            Goal::Investigate => 1.1,
            _ => 0.65,
        };
        if self.depth() >= 0.15 && self.scene.low(p) {
            speed *= 0.55;
        }
        while b
            .route
            .last()
            .is_some_and(|q| Vec3::from_array(*q).distance_squared(p) < 0.0025)
        {
            b.route.pop();
        }
        let target = b
            .route
            .last()
            .map(|q| Vec3::from_array(*q))
            .unwrap_or(destination);
        let offset = target.xz() - p.xz();
        if offset.length_squared() < 0.0001 {
            return;
        }
        let dir = offset.normalize_or_zero();
        let travel = speed / HZ as f32;
        let mut step = p + flat(offset.clamp_length_max(travel));
        let active = matches!(b.goal, Goal::Pursue | Goal::Investigate);
        if !self.can_step(p, step) {
            if active && self.ticks >= b.replan {
                let radius = if b.goal == Goal::Investigate {
                    1.1
                } else {
                    0.48
                };
                b.route = self.route(p, destination, radius);
                if b.route.is_empty() {
                    b.route = self.approach_gate(sim, p, destination);
                }
                b.replan = self.ticks + 2 * HZ;
            }
            if active && b.route.len() <= 1 {
                self.pressure(sim, b, p, dir);
            } else if b.goal == Goal::Search {
                b.at = p.to_array();
            } else if !active {
                b.until = self.ticks;
            }
            return;
        }
        b.pressure = 0;
        if !self.clear_body(sim, &b.id, p, step) {
            // Queue around another actor without stacking identical positions.
            let tangent = flat(Vec2::new(-dir.y, dir.x)) * travel;
            step = [p + tangent, p - tangent]
                .into_iter()
                .find(|q| self.clear_body(sim, &b.id, p, *q))
                .unwrap_or(p);
        }
        if animal {
            let home = sim.game.actor(&b.id).map_or(p, pos);
            let limit = match kind(sim.actor(&b.id)) {
                "L08" => 2.5,
                "L10" => 1.,
                _ => 6.,
            };
            if step.distance_squared(home) > limit * limit {
                b.target(Goal::Wander, home, self.ticks + 5 * HZ);
                return;
            }
        }
        b.walking = step != p;
        sim.change(&b.id, |a| {
            a.pos = step.to_array();
            a.yaw = bearing(dir);
        });
    }

    fn contact(&mut self, sim: &mut Simulation, b: &mut Brain) {
        if b.contact == 0 {
            b.contact = self.ticks;
        }
        if self.ticks - b.contact + 1 < 36 {
            return;
        }
        if self.ticks >= b.next_hit
            && (self.last_hit == 0 || self.ticks.saturating_sub(self.last_hit) >= 30)
        {
            self.last_hit = self.ticks;
            b.next_hit = self.ticks + 90;
            sim.state.health -= 15;
            self.incident();
            self.stop(sim);
            self.tip("접촉 피해 −15  ·  Space로 거리 확보");
            sim.cue("hit");
        }
        let a = sim.actor(&b.id);
        let player = pos(sim.actor(&sim.player));
        b.grabbed |= dir(sim.state.yaw).dot((pos(a) - player).xz()) < 0.;
        self.grapple |= b.grabbed;
    }

    fn agent_step(&mut self, sim: &mut Simulation, b: &mut Brain, player: Vec3) {
        b.walking = false;
        if b.stunned > self.ticks {
            return;
        }
        let actor = sim.actor(&b.id);
        let p = pos(actor);
        let animal = matches!(kind(actor), "L08" | "L09" | "L10");
        if animal && !self.inventory.available(&b.id) {
            return;
        }
        let v = player - p;
        let close = v.length_squared() <= CONTACT * CONTACT;
        let touch = !animal && close && self.scene.clear(p, player, "", true);
        let eye = p + Vec3::Y * if kind(actor) == "L02" { 0.15 } else { 0.65 };
        let sees = !animal
            && v.length_squared() <= if self.dark() { 36. } else { 196. }
            && dir(actor.yaw).dot(v.xz()) >= v.xz().length() * 50f32.to_radians().cos()
            && self.scene.clear(
                eye,
                player + Vec3::Y * if self.low { 0.1 } else { 0.50 },
                "",
                false,
            );
        let old = b.goal;
        if sees || touch {
            b.target(Goal::Pursue, player, self.ticks + 14 * HZ);
            b.last_heard = self.ticks;
        } else if let Some((_, n)) = self
            .noise
            .iter()
            .filter_map(|n| {
                n.heard
                    .get(&b.id)
                    .map(|strength| ((*strength, n.tick, Reverse(n.cue.as_str())), n))
            })
            .max_by_key(|pair| pair.0)
            .filter(|(_, n)| n.tick > b.last_heard)
        {
            b.last_heard = n.tick;
            let mut at = Vec3::from_array(n.at);
            at.y = p.y;
            if animal {
                b.target(
                    Goal::Flee,
                    p + (p - at).normalize_or_zero() * 3.,
                    self.ticks + 2 * HZ,
                );
            } else {
                b.target(Goal::Investigate, at, self.ticks + 32 * HZ);
            }
        }
        if touch {
            self.contact(sim, b);
            return;
        }
        b.contact = 0;
        b.grabbed = false;
        let radius = if b.goal == Goal::Investigate {
            1.1
        } else {
            0.18
        };
        let arrived = (Vec3::from_array(b.at) - p).xz().length_squared() < radius * radius;
        if !sees
            && matches!(b.goal, Goal::Pursue | Goal::Investigate)
            && (arrived || self.ticks >= b.until)
        {
            b.target(Goal::Search, p, self.ticks + 8 * HZ);
        }
        if self.ticks >= b.until {
            let direction = dir((b.next() % 360) as f32);
            let delay = 4 * HZ + b.next() % (5 * HZ);
            let home = sim.game.actor(&b.id).map_or(p, pos);
            let goal = if p.distance_squared(home) > 36. {
                home
            } else {
                p + flat(direction) * 1.9
            };
            b.target(Goal::Wander, goal, self.ticks + delay);
        }
        if b.goal == Goal::Search {
            // Two four-second sweeps around the last confirmed location.
            let left = b.until - self.ticks;
            if left == 8 * HZ || left == 4 * HZ {
                let side = if left == 8 * HZ { 90. } else { -180. };
                let look = delta(sim.actor(&b.id).yaw + side);
                b.at = (p + flat(dir(look)) * 1.3).to_array();
                sim.change(&b.id, |a| a.yaw = look);
            }
        }
        self.follow(sim, b, p, animal);
        if old != Goal::Pursue
            && b.goal == Goal::Pursue
            && self.has_geometry(sim.actor(&b.id), &self.cone(sim))
        {
            sim.cue("growl");
        }
    }

    // The switch is outside the largest sight and hearing radii. Inactive
    // records may cross at most one neighbouring 6 m district per 10 game
    // minutes (0.6 m/s), and never bypass a wall or occupy a blocked exit.
    fn districts(&mut self, sim: &mut Simulation, player: Vec3) {
        if self.settings.days == 1 {
            return;
        }
        let transfer = self.ticks.is_multiple_of(10 * HZ);
        let mut changed = false;
        for i in 0..self.agents.len() {
            let b = &self.agents[i];
            let a = sim.actor(&b.id);
            if !matches!(kind(a), "L01" | "L02" | "L03") {
                continue;
            }
            let p = pos(a);
            let far = player.xz().distance_squared(p.xz());
            if b.sector.is_none() {
                if !transfer
                    || far <= 48. * 48.
                    || b.contact != 0
                    || sim.state.hidden.contains(&b.id)
                {
                    continue;
                }
                sim.state.hidden.insert(b.id.clone());
                let b = &mut self.agents[i];
                b.sector = Some(sector_of(p));
                b.walking = false;
                b.route.clear();
                b.pressure = 0;
                b.target(Goal::Wander, p, 0);
                changed = true;
            } else if far < 44. * 44. {
                if self.has_geometry(a, &self.cone(sim))
                    || !self.clear_body(sim, &b.id, p, p)
                    || self.agents.iter().any(|other| {
                        other.id != b.id
                            && other.sector.is_none()
                            && pos(sim.actor(&other.id)).distance_squared(p) < 0.6 * 0.6
                    })
                    || player.distance_squared(p) < 0.62 * 0.62
                {
                    continue;
                }
                sim.state.hidden.remove(&b.id);
                let b = &mut self.agents[i];
                b.sector = None;
                b.target(Goal::Wander, p, self.ticks + 30);
                changed = true;
            } else if transfer {
                let roll = self.agents[i].next();
                let step = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z][(roll % 4) as usize];
                let q = p + step * SECTOR_WIDTH;
                if q.xz().distance_squared(player.xz()) < 42. * 42. {
                    continue;
                }
                let b = &self.agents[i];
                if self.agents.iter().any(|other| {
                    other.id != b.id && pos(sim.actor(&other.id)).distance_squared(q) < 0.6 * 0.6
                }) || !(1..=24).all(|n| self.can_step(p, p + step * (n as f32 * 0.25)))
                {
                    continue;
                }
                sim.change(&b.id, |a| a.pos = q.to_array());
                self.agents[i].sector = Some(sector_of(q));
            }
        }
        if changed {
            self.rebuild(sim);
        }
    }

    pub(super) fn update_agents(&mut self, sim: &mut Simulation) {
        self.noise
            .retain(|n| self.ticks.saturating_sub(n.tick) < 2 * HZ);
        let player = pos(sim.actor(&sim.player));
        self.districts(sim, player);
        if self.ticks.is_multiple_of(HZ) {
            for index in 0..self.scene.interact.len() {
                let i = self.scene.interact[index];
                let a = &sim.game.actors[i];
                let (level, cue) = match kind(a) {
                    "W08" if self.pump > 0 => (4, "pump"),
                    "E06" if self.bulletin_time() => (3, "radio"),
                    _ => continue,
                };
                let source = pos(a);
                self.sound(sim, source, level, cue);
            }
        }
        self.grapple = false;
        for i in 0..self.agents.len() {
            if self.agents[i].sector.is_some() || sim.state.hidden.contains(&self.agents[i].id) {
                continue;
            }
            let mut b = std::mem::take(&mut self.agents[i]);
            self.agent_step(sim, &mut b, player);
            self.agents[i] = b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(at: [f32; 3], extra: Vec<Actor>) -> (Simulation, Box<State>) {
        let mut actors = vec![
            Actor {
                id: "me".into(),
                kind: "player".into(),
                pos: [0., 0.9, 0.],
                size: [0.65, 1.8, 0.65],
                ..Default::default()
            },
            Actor {
                id: "walker".into(),
                kind: "npc".into(),
                tags: vec!["L01".into()],
                pos: at,
                size: [0.65, 1.8, 0.65],
                ..Default::default()
            },
        ];
        actors.extend(extra);
        let mut sim = Simulation::new(&Game {
            mode: "third_person".into(),
            mechanic: "survival".into(),
            health: 100,
            survival: Some(Settings {
                objective_ml: 0,
                ..Settings::default()
            }),
            actors,
            ..Game::default()
        });
        let state = sim.state.survival.take().unwrap();
        (sim, state)
    }

    fn advance(s: &mut State, sim: &mut Simulation, n: usize) {
        for _ in 0..n {
            s.ticks += 1;
            s.update_agents(sim);
        }
    }

    #[test]
    fn rear_contact_is_delayed_and_escape_does_not_turn_the_observer() {
        let (mut sim, mut s) = world([0., 0.9, 0.7], vec![]);
        advance(&mut s, &mut sim, 35);
        assert_eq!(sim.state.health, 100);
        advance(&mut s, &mut sim, 1);
        assert_eq!(sim.state.health, 85);
        assert!(s.grapple);
        advance(&mut s, &mut sim, 89);
        assert_eq!(sim.state.health, 85);
        advance(&mut s, &mut sim, 1);
        assert_eq!(sim.state.health, 70);
        s.push(&mut sim);
        assert!(!s.grapple);
        assert_eq!(sim.state.yaw, 0.);
        assert_eq!(s.stamina, 75.);
        assert!(sim.state.events.is_empty());
    }

    #[test]
    fn glass_blocks_contact_and_attenuates_sound_without_blocking_sight() {
        let pane = Actor {
            id: "pane".into(),
            kind: "solid".into(),
            pos: [0., 1., 0.35],
            size: [4., 2., 0.05],
            tags: vec!["A07".into(), "interactive".into()],
            ..Default::default()
        };
        let (mut sim, mut s) = world([0., 0.9, 0.7], vec![pane]);
        let p = pos(sim.actor("me"));
        s.sound(&mut sim, p, 1, "footstep");
        assert!(s.noise.is_empty());
        advance(&mut s, &mut sim, 40);
        assert_eq!(sim.state.health, 100);
        assert_eq!(s.agents[0].goal, Goal::Pursue);
        assert!(pos(sim.actor("walker")).z > 0.6);
    }

    #[test]
    fn sound_keeps_a_fixed_location_after_the_player_leaves() {
        let (mut sim, mut s) = world([0., 0.9, -3.], vec![]);
        s.ticks = 1;
        s.sound(&mut sim, Vec3::new(3., 0.9, -3.), 3, "pump");
        sim.change("me", |a| a.pos = [0., 0.9, 20.]);
        advance(&mut s, &mut sim, 1);
        assert_eq!(s.agents[0].goal, Goal::Investigate);
        assert_eq!(s.agents[0].at, [3., 0.9, -3.]);
        advance(&mut s, &mut sim, 119);
        assert!(s.noise.is_empty());
        assert!(pos(sim.actor("walker")).x > 1.);
        assert!(!s.agents_invalid(&sim));
    }

    #[test]
    fn far_district_is_the_only_owner_until_safe_reentry() {
        let (mut sim, mut s) = world([34., 0.9, 36.], vec![]);
        s.settings.days = 7;
        s.ticks = 599;
        advance(&mut s, &mut sim, 1);
        assert!(s.agents[0].sector.is_some());
        assert!(sim.state.hidden.contains("walker"));
        assert!(!s.agents_invalid(&sim));
        let before = pos(sim.actor("walker"));
        s.ticks = 1199;
        advance(&mut s, &mut sim, 1);
        let after = pos(sim.actor("walker"));
        assert!(before.distance(after) <= 6.);
        assert!(!s.agents_invalid(&sim));
        sim.change("me", |a| a.pos = [20., 0.9, 23.]);
        advance(&mut s, &mut sim, 1);
        assert!(s.agents[0].sector.is_none());
        assert!(!sim.state.hidden.contains("walker"));
        assert_eq!(s.agents.len(), 1);
    }

    #[test]
    fn an_open_detour_is_preferred_over_pressure() {
        let panel = Actor {
            id: "panel".into(),
            kind: "solid".into(),
            pos: [0., 1., 1.5],
            size: [1.2, 2., 0.08],
            tags: vec!["A04".into(), "interactive".into()],
            ..Default::default()
        };
        let (sim, s) = world([0., 0.9, 3.], vec![panel]);
        let route = s.route(pos(sim.actor("walker")), pos(sim.actor("me")), 0.48);
        assert!(route.iter().any(|p| p[0].abs() >= 1.));
        assert!(
            route
                .iter()
                .all(|p| !s.scene.blocked(Vec3::from_array(*p), BODY, 1.42, ""))
        );
    }
}
