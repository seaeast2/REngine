use super::*;

const EPS: f32 = 0.0001;
const DT: f32 = 1.0 / HZ as f32;

// Collision shapes are axis-aligned even for rotated visuals. In 2D, Z only
// controls drawing order. A wall touching the player's feet must not prevent X.
fn overlap_except(a: &Actor, b: &Actor, skip: usize, dimensions: usize) -> bool {
    (0..dimensions)
        .all(|i| i == skip || (a.pos[i] - b.pos[i]).abs() < (a.size[i] + b.size[i]) * 0.5 - EPS)
}

fn distance_squared(a: &Actor, b: &Actor, dimensions: usize) -> f32 {
    (0..dimensions)
        .map(|i| {
            let d = (a.pos[i] - b.pos[i]).abs() - (a.size[i] + b.size[i]) * 0.5;
            d.max(0.).powi(2)
        })
        .sum()
}

fn occludes(from: &Actor, to: &Actor, obstacle: &Actor, dimensions: usize) -> bool {
    let (mut near, mut far) = (0.0_f32, 1.0_f32);
    for i in 0..dimensions {
        let delta = to.pos[i] - from.pos[i];
        let min = obstacle.pos[i] - obstacle.size[i] * 0.5 - from.pos[i];
        let max = min + obstacle.size[i];
        if delta.abs() < EPS {
            if min >= 0. || max <= 0. {
                return false;
            }
        } else {
            near = near.max((min / delta).min(max / delta));
            far = far.min((min / delta).max(max / delta));
            if near >= far {
                return false;
            }
        }
    }
    true
}

/// A conservative bound for each group skips dormant actors in distant zones.
/// Paths and authored teleport destinations extend the bounds at load time.
/// A vehicle or player can move anywhere, so their groups always use the
/// second stage (actual member bounds) to decide whether to load.
pub(super) struct Zone {
    min: [f32; 3],
    max: [f32; 3],
    members: Vec<usize>,
    mobile: bool,
}

impl Zone {
    pub(super) fn index(game: &Game) -> BTreeMap<String, Self> {
        let mut groups = BTreeMap::<String, Self>::new();
        let mut destinations = BTreeMap::<&str, Vec<[f32; 3]>>::new();
        for action in game.rules.iter().flat_map(|r| &r.actions) {
            if let Action::Move { target, pos } = action {
                destinations.entry(target).or_default().push(*pos);
            }
        }
        for (idx, actor) in game.actors.iter().enumerate() {
            if actor.zone.is_empty() {
                continue;
            }
            let zone = groups.entry(actor.zone.clone()).or_insert_with(|| Self {
                min: [f32::INFINITY; 3],
                max: [f32::NEG_INFINITY; 3],
                members: vec![],
                mobile: false,
            });
            zone.members.push(idx);
            zone.mobile |= matches!(actor.kind.as_str(), "player" | "vehicle");
            for p in std::iter::once(&actor.pos)
                .chain(&actor.path)
                .chain(destinations.get(actor.id.as_str()).into_iter().flatten())
            {
                for (i, x) in p.iter().enumerate() {
                    zone.min[i] = zone.min[i].min(x - actor.size[i] * 0.5);
                    zone.max[i] = zone.max[i].max(x + actor.size[i] * 0.5);
                }
            }
        }
        groups
    }

    fn near(&self, sim: &Simulation, player: &Actor) -> bool {
        let radius = sim.game.stream_radius;
        let dimensions = sim.dimensions();
        if !self.mobile
            && (0..dimensions).any(|i| {
                let margin = radius + player.size[i] * 0.5 + EPS;
                player.pos[i] < self.min[i] - margin || player.pos[i] > self.max[i] + margin
            })
        {
            return false;
        }
        self.members.iter().any(|idx| {
            let body = sim.actor(&sim.game.actors[*idx].id);
            body.id == sim.state.vehicle
                || distance_squared(player, body, dimensions) <= radius * radius
        })
    }
}

impl Simulation {
    /// Empty zone ids are global. A whole named zone is paged into the ECS
    /// when any of its members is near. Dormant state retains id and changes.
    pub(super) fn stream(&mut self) {
        if self.active.is_empty() {
            for actor in self.game.actors.iter().filter(|a| a.zone.is_empty()) {
                if let Some(body) = self.dormant.remove(&actor.id) {
                    self.active
                        .insert(actor.id.clone(), self.world.spawn(body).id());
                }
            }
        }
        if self.index.is_empty()
            || self.game.stream_radius <= 0. && self.zones.len() == self.index.len()
        {
            return;
        }
        let player = (!self.player.is_empty()).then(|| self.actor(&self.player));
        let zones: BTreeSet<_> = self
            .index
            .iter()
            .filter(|(_, zone)| {
                self.game.stream_radius <= 0. || player.is_some_and(|p| zone.near(self, p))
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in self.zones.symmetric_difference(&zones) {
            let entering = zones.contains(name);
            for idx in &self.index[name].members {
                let id = &self.game.actors[*idx].id;
                if entering {
                    if let Some(body) = self.dormant.remove(id) {
                        self.active.insert(id.clone(), self.world.spawn(body).id());
                    }
                } else if let Some(entity) = self.active.remove(id) {
                    self.dormant
                        .insert(id.clone(), self.world.get::<Actor>(entity).unwrap().clone());
                    self.world.despawn(entity);
                }
            }
        }
        self.zones = zones;
    }

    fn dimensions(&self) -> usize {
        if self.game.is_3d() { 3 } else { 2 }
    }

    // Ping-pong from the authored origin through ordered absolute waypoints.
    // Walking platforms transport a passenger by their actual per-tick delta.
    fn patrol(&mut self, player: &mut Actor) -> Vec<String> {
        let mut arrivals = Vec::new();
        let dimensions = self.dimensions();
        let moving: Vec<_> = self
            .visible()
            .filter(|a| !a.path.is_empty() && a.id != self.state.vehicle)
            .map(|a| a.id.clone())
            .collect();
        for id in moving {
            let n = self.actor(&id).path.len();
            let cursor = self.state.waypoints.get(&id).copied().unwrap_or(0);
            let index = if cursor < n {
                cursor + 1
            } else {
                2 * n - 1 - cursor
            };
            let body = self.actor(&id);
            let carrying = body.kind == "solid"
                && self.game.mode != "topdown"
                && overlap_except(player, body, 1, dimensions)
                && (player.pos[1] - body.pos[1] - (player.size[1] + body.size[1]) * 0.5).abs()
                    < EPS;
            let next = if index == 0 {
                self.game.actor(&id).unwrap().pos
            } else {
                body.path[index - 1]
            };
            let remaining: f32 = (0..3)
                .map(|i| (next[i] - body.pos[i]).powi(2))
                .sum::<f32>()
                .sqrt();
            let arrived = remaining <= body.speed * DT + EPS;
            let ratio = if arrived {
                1.
            } else {
                body.speed * DT / remaining
            };
            self.change(&id, |actor| {
                for (i, target) in next.iter().enumerate() {
                    let delta = (target - actor.pos[i]) * ratio;
                    actor.pos[i] += delta;
                    if carrying {
                        player.pos[i] += delta;
                    }
                }
            });
            if arrived {
                self.state
                    .waypoints
                    .insert(id.clone(), (cursor + 1) % (2 * n));
                arrivals.push(id);
            }
        }
        arrivals
    }

    fn sweep(&self, player: &mut Actor, axis: usize, movement: f32) -> Option<String> {
        if movement == 0. {
            return None;
        }
        let mut result = None;
        let sign = movement.signum();
        let mut travel = movement.abs();
        for wall in self.visible().filter(|a| a.kind == "solid") {
            if !overlap_except(player, wall, axis, self.dimensions()) {
                continue;
            }
            let gap = (wall.pos[axis] - player.pos[axis]) * sign
                - (wall.size[axis] + player.size[axis]) * 0.5;
            if gap >= -EPS && gap <= travel + EPS {
                travel = gap.max(0.).min(travel);
                result = Some(wall.id.clone());
            }
        }
        player.pos[axis] += travel * sign;
        result
    }

    pub(super) fn advance(&mut self, input: &Controls) {
        let mut player = self.actor(&self.player).clone();
        let arrivals = self.patrol(&mut player);
        let driving = !self.state.vehicle.is_empty();
        let speed = if driving {
            let custom = self.actor(&self.state.vehicle).speed;
            if custom > 0. {
                custom
            } else {
                self.game.speed * 3.
            }
        } else {
            self.game.speed
        };
        let mut x = input.x.clamp(-1., 1.);
        let mut y = if self.game.mode == "platformer" {
            0.
        } else {
            input.y.clamp(-1., 1.)
        };
        let scale = speed * DT / x.hypot(y).max(1.);
        x *= scale;
        y *= scale;
        let mut blocked = BTreeSet::new();
        let horizontal = if self.game.is_3d() {
            self.state.yaw = (self.state.yaw + input.turn).rem_euclid(360.);
            self.state.pitch = (self.state.pitch + input.look).clamp(-85., 85.);
            player.yaw = self.state.yaw;
            let (s, c) = self.state.yaw.to_radians().sin_cos();
            [(0, x * c + y * s), (2, x * s - y * c)]
        } else {
            [(0, x), (1, y)]
        };
        for (axis, movement) in horizontal {
            let origin = player.pos;
            if let Some(id) = self.sweep(&mut player, axis, movement) {
                let wall = self.actor(&id);
                let rise =
                    wall.pos[1] + wall.size[1] * 0.5 - (player.pos[1] - player.size[1] * 0.5);
                if self.game.is_3d()
                    && self.state.grounded
                    && wall.tags.iter().any(|t| t == "terrain")
                    && rise > EPS
                    && rise <= 0.25 + EPS
                {
                    // Step only onto terrain. Sweep headroom, then try the unconsumed movement.
                    let mut raised = player.clone();
                    let remainder = movement - (player.pos[axis] - origin[axis]);
                    if self.sweep(&mut raised, 1, rise).is_none()
                        && self.sweep(&mut raised, axis, remainder).is_none()
                    {
                        player = raised;
                        continue;
                    }
                }
                blocked.insert(id);
            }
        }
        if self.game.mode != "topdown" {
            if !driving && (input.jump || input.button == "jump") && self.state.grounded {
                self.state.vertical_speed = 9.;
            }
            self.state.vertical_speed -= 24. * DT;
            let delta = self.state.vertical_speed * DT;
            let contact = self.sweep(&mut player, 1, delta).is_some();
            self.state.grounded = delta < 0. && contact;
            if contact {
                self.state.vertical_speed = 0.;
            }
            if self.game.is_3d() && player.pos[1] <= player.size[1] * 0.5 {
                player.pos[1] = player.size[1] * 0.5;
                self.state.grounded = true;
                self.state.vertical_speed = 0.;
            }
        }
        let id = player.id.clone();
        self.change(&id, |a| {
            a.pos = player.pos;
            a.yaw = player.yaw;
        });
        if driving {
            let vehicle = self.state.vehicle.clone();
            let is_3d = self.game.is_3d();
            self.change(&vehicle, |v| {
                v.pos = player.pos;
                v.yaw = player.yaw;
                if is_3d {
                    v.pos[1] += (v.size[1] - player.size[1]) * 0.5;
                }
            });
        }
        for id in arrivals {
            self.emit("arrive", &id);
        }
        let hits: Vec<_> = blocked.difference(&self.state.blocked).cloned().collect();
        self.state.blocked = blocked;
        for id in hits {
            self.emit("blocked", &id);
        }
        self.stream();
    }

    pub(super) fn interact(&mut self) {
        if !self.state.vehicle.is_empty() {
            let vehicle = std::mem::take(&mut self.state.vehicle);
            self.emit("dismount", &vehicle);
            return;
        }
        let player = self.actor(&self.player);
        let dimensions = self.dimensions();
        let (sin, cos) = self.state.yaw.to_radians().sin_cos();
        let nearest = self
            .visible()
            .filter(|a| {
                matches!(a.kind.as_str(), "npc" | "vehicle")
                    || a.tags.iter().any(|tag| tag == "interactive")
                    || self
                        .game
                        .rules
                        .iter()
                        .any(|r| r.on == "interact" && r.source == a.id)
            })
            .filter(|a| {
                a.id != self.player
                    && (self.game.mode != "first_person"
                        || (a.pos[0] - player.pos[0]) * sin - (a.pos[2] - player.pos[2]) * cos
                            >= -EPS)
            })
            .map(|a| (a, distance_squared(player, a, dimensions)))
            .filter(|(a, d)| {
                *d <= 2.25
                    && !self.visible().any(|wall| {
                        wall.kind == "solid"
                            && wall.id != a.id
                            && occludes(player, a, wall, dimensions)
                    })
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(a, _)| (a.id.clone(), a.kind == "vehicle"));
        if let Some((id, ride)) = nearest {
            if ride {
                self.state.vehicle.clone_from(&id);
                self.emit("mount", &id);
            }
            self.emit("interact", &id);
        }
    }

    pub(super) fn contacts(&mut self) {
        let player = self.actor(&self.player);
        let touching: BTreeSet<_> = self
            .visible()
            .filter(|a| a.id != self.player && overlap_except(player, a, 3, self.dimensions()))
            .map(|a| a.id.clone())
            .collect();
        let previous = std::mem::replace(&mut self.state.touching, touching.clone());
        for id in previous.difference(&touching) {
            self.emit("leave", id);
        }
        for id in touching.difference(&previous) {
            self.emit("enter", id);
        }
        // Apply collections and hazards before checking exits at the same tick.
        for id in &touching {
            if self.state.hidden.contains(id) {
                continue;
            }
            match self.actor(id).kind.as_str() {
                "goal" | "pickup" => {
                    let goal = self.actor(id).kind == "goal";
                    self.state.hidden.insert(id.clone());
                    self.state.score = self.state.score.saturating_add(1);
                    self.emit("collect", id);
                    if goal && self.state.collected.insert(id.clone()) {
                        self.emit("goal", id);
                    }
                }
                "hazard" if self.state.tick >= self.state.immune_until => {
                    self.state.health = self.state.health.saturating_sub(1);
                    self.state.immune_until = self.state.tick.saturating_add(HZ);
                    self.emit("damage", id);
                }
                _ => {}
            }
        }
        if self.state.health <= 0 {
            self.finish("lost");
            return;
        }
        if self.game.mode == "platformer"
            && self.actor(&self.player).pos[1]
                < self
                    .game
                    .actors
                    .iter()
                    .map(|a| a.pos[1] - a.size[1] * 0.5)
                    .fold(f32::INFINITY, f32::min)
                    - 12.
        {
            self.finish("lost");
            return;
        }
        for id in &touching {
            let a = self.actor(id);
            if a.kind == "exit"
                && !self.state.hidden.contains(id)
                && self.state.collected.len() == self.total as usize
                && (!a.tags.iter().any(|tag| tag == "locked") || self.state.flags.contains(id))
            {
                self.emit("exit", id);
                self.finish("won");
                break;
            }
        }
    }
}
