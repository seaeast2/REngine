//! Survival runs in the same fixed tick world as ordinary REngine games.
//! The authoritative session stays private. Only frame() crosses the player boundary.
use super::*;
use crate::model::Widget;
use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use items::{Choice, Inventory};
use vision::{Memory, Scene, Sight};

mod actions;
mod agents;
mod condition;
mod devices;
mod fixtures;
mod hud;
mod items;
mod presentation;
pub(super) mod setup;
#[cfg(test)]
mod tests;
mod vehicles;
mod vision;
pub(crate) use hud::widgets;

/// A small player-facing alternative to the full editor scene hierarchy.
pub fn observation(frame: &Snapshot) -> serde_json::Value {
    let mut entities = Vec::new();
    let mut memory = 0;
    for a in &frame.actors {
        if tag(a, "ground") || a.id.starts_with("heading") || a.id == "cursor.tip" {
            continue;
        }
        if tag(a, "memory") {
            memory += 1;
            continue;
        }
        if a.kind != "player" && a.kind != "npc" && a.tags.is_empty() {
            continue;
        }
        entities.push(serde_json::json!({"id":a.id,"kind":a.kind}));
    }
    serde_json::json!({"tick":frame.tick,"phase":frame.phase,"yaw":frame.yaw,
        "visible":entities, "remembered_surfaces":memory,"health":frame.health,
        "status":frame.vars,"hud":frame.labels,
        "interaction":frame.labels.get("@survival.prompt")})
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub seed: u64,
    pub days: u32,
    pub objective_ml: u32,
    pub start_minute: u32,
    pub end_minute: u32,
    pub half_extent: f32,
    pub angle: f32,
    pub range: f32,
    pub camera_yaw: i32,
    pub pump_cost: u32,
    pub night: bool,
    pub tide: bool,
    pub weather: String,
    pub profession: String,
    pub district: String,
    pub subtitle: String,
    pub landmarks: Vec<String>,
    /// Optional decorative geometry, isolated from gameplay and player memory.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title_models: Vec<Actor>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 120612,
            days: 1,
            objective_ml: 3000,
            start_minute: 960,
            end_minute: 360,
            half_extent: 48.,
            angle: 110.,
            range: 20.,
            camera_yaw: 45,
            pump_cost: 90,
            night: true,
            tide: true,
            weather: "clear".into(),
            profession: "".into(),
            district: String::new(),
            subtitle: String::new(),
            landmarks: vec![],
            title_models: vec![],
        }
    }
}

pub(super) fn validate(g: &Game, errors: &mut Vec<String>) {
    let c = g.survival.clone().unwrap_or_default();
    if g.mode != "third_person"
        || g.stream_radius != 0.
        || g.time_limit != 0.
        || !(8.0..=256.).contains(&c.half_extent)
        || !(15.0..=175.).contains(&c.angle)
        || !(1.0..=40.).contains(&c.range)
        || c.start_minute >= 1440
        || c.end_minute >= 1440
        || c.days > 365
        || c.objective_ml > 10000
        || c.pump_cost > 90
        || c.landmarks.len() > 6
        || !matches!(
            c.weather.as_str(),
            "clear" | "rain" | "fog" | "wind" | "seasonal"
        )
    {
        errors.push("survival expects third_person, local world, no generic timer, valid bounds, weather and clock".into());
    }
    if c.title_models.len() > 600
        || c.title_models.iter().any(|m| {
            m.pos.iter().any(|v| v.abs() > 80.)
                || m.size.iter().any(|v| !(0.001..=80.).contains(v))
                || !matches!(m.shape.as_str(), "box" | "sphere" | "cylinder")
                || !m.asset.is_empty()
                || !m.color.starts_with('#')
                || m.color.len() != 7
                || !m.color[1..].bytes().all(|b| b.is_ascii_hexdigit())
        })
    {
        errors.push(
            "survival title_models expects up to 600 bounded primitive meshes with RGB colors"
                .into(),
        );
    }
    if c.days != 0 && c.objective_ml > 0 && !g.actors.iter().any(|a| kind(a) == "W02") {
        errors.push("survival objective requires a W02 water storage actor".into());
    }
    for a in &g.actors {
        if a.id.starts_with('@') {
            errors.push(format!("reserved inventory key {}", a.id));
        }
    }
    if let Err(reason) = Inventory::new(&g.actors).validate(&g.actors) {
        errors.push(reason);
    }
}

pub(crate) fn button(s: &str) -> bool {
    matches!(
        s,
        "interact"
            | "inventory"
            | "map"
            | "journal"
            | "flashlight"
            | "drop"
            | "cancel"
            | "pause"
            | "confirm"
            | "next"
            | "prev"
            | "start"
            | "retry"
            | "retry_seed"
            | "world.role"
            | "world.seed"
            | "world.crowd"
            | "world.level"
            | "world.water"
            | "world.default"
            | "seven"
            | "endless"
            | "first"
            | "settings"
            | "rest"
            | "drink"
    ) || s
        .strip_prefix("slot.")
        .is_some_and(|v| v.parse::<usize>().is_ok_and(|n| n < 8))
}

fn kind(a: &Actor) -> &str {
    a.tags.first().map(String::as_str).unwrap_or("")
}
fn tag(a: &Actor, t: &str) -> bool {
    a.tags.iter().any(|v| v == t)
}
fn pos(a: &Actor) -> Vec3 {
    Vec3::from_array(a.pos)
}
fn dir(yaw: f32) -> Vec2 {
    let (s, c) = yaw.to_radians().sin_cos();
    Vec2::new(s, -c)
}
fn bearing(d: Vec2) -> f32 {
    d.x.atan2(-d.y).to_degrees()
}
fn flat(v: Vec2) -> Vec3 {
    Vec3::new(v.x, 0., v.y)
}
fn delta(yaw: f32) -> f32 {
    let v = yaw.rem_euclid(360.);
    if v > 180. { v - 360. } else { v }
}
fn is_agent(a: &Actor) -> bool {
    matches!(kind(a), "L01" | "L02" | "L03" | "L08" | "L09" | "L10")
}
fn moving(a: &Actor) -> bool {
    a.kind == "npc"
        || a.kind == "vehicle"
        || tag(a, "dynamic")
        || tag(a, "item")
        || matches!(
            kind(a),
            "V01"
                | "V03"
                | "V04"
                | "V05"
                | "V06"
                | "V07"
                | "V08"
                | "V09"
                | "F05"
                | "I16"
                | "W10"
                | "L08"
                | "L09"
                | "L10"
        )
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    id: String,
    kind: String,
    code: String,
    label: String,
    ticks: u32,
    remaining: u32,
    units: u32,
    done: u32,
    noise: u8,
    start: [f32; 3],
    end: [f32; 3],
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct State {
    ticks: u32,
    settings: Settings,
    camera: i32,
    zoom: i32,
    target_yaw: f32,
    sprint: bool,
    low: bool,
    focus: bool,
    walking: bool,
    asleep: u32,
    paused: bool,
    stamina: f32,
    hunger: f32,
    thirst: f32,
    fatigue: f32,
    wet: f32,
    cold: f32,
    infection: f32,
    anxiety: f32,
    boredom: f32,
    condition: condition::Condition,
    flash: bool,
    battery: u32,
    lamp: bool,
    paid: u32,
    pump: u32,
    alarm: u32,
    radio: bool,
    #[serde(default)]
    devices: devices::Devices,
    schedule: bool,
    last_tank: Option<(u32, u32)>,
    last_district_tank: Option<(u32, u32)>,
    broadcast: bool,
    panel: i32,
    selected: usize,
    panel_target: String,
    hold: u32,
    held_target: String,
    held_verb: String,
    confirm: Option<String>,
    job: Option<Job>,
    notice: String,
    notice_until: u32,
    open: BTreeSet<String>,
    reversed: BTreeSet<String>,
    locked: BTreeSet<String>,
    cleared: BTreeSet<String>,
    door_hp: BTreeMap<String, u32>,
    skills: BTreeMap<String, u32>,
    notes: BTreeSet<String>,
    inventory: Inventory,
    agents: Vec<agents::Brain>,
    noise: Vec<agents::Noise>,
    fleet: vehicles::Fleet,
    facilities: fixtures::Facilities,
    adrift: BTreeSet<String>,
    bed: Option<String>,
    last_hit: u32,
    grapple: bool,
    memory: Memory,
    mode_choice: u32,
    setup: setup::Setup,
    #[serde(skip)]
    scene: Scene,
    #[serde(skip)]
    sight: Sight,
}

impl State {
    pub(super) fn new(sim: &Simulation) -> Self {
        let cfg = sim.game.survival.clone().unwrap_or_default();
        let mut s = Self {
            camera: cfg.camera_yaw.rem_euclid(360),
            zoom: sim.game.view_height.round().clamp(12., 28.) as i32,
            target_yaw: sim.state.yaw,
            stamina: 100.,
            hunger: 20.,
            thirst: 15.,
            fatigue: 25.,
            inventory: Inventory::new(&sim.game.actors),
            battery: 180 * HZ,
            mode_choice: cfg.days,
            settings: cfg,
            ..Default::default()
        };
        s.settings.title_models = vec![];
        for a in &sim.game.actors {
            if is_agent(a) {
                s.agents.push(agents::Brain::new(a, s.settings.seed));
            }
            if tag(a, "open") {
                s.open.insert(a.id.clone());
            }
            if kind(a) == "A05" || tag(a, "locked") {
                s.locked.insert(a.id.clone());
            }
        }
        s.inventory
            .configure(s.settings.start_minute, &s.settings.profession);
        s.inventory.restore_cell("flashlight", s.battery);
        s.inventory.advance(0, s.powered());
        s.rebuild(sim);
        s.perceive(sim);
        s
    }
    pub(super) fn restore(&mut self, sim: &Simulation) -> Result<(), String> {
        let mut cfg = sim.game.survival.clone().unwrap_or_default();
        if self.settings.days != self.mode_choice
            || (self.mode_choice != cfg.days && !matches!(self.mode_choice, 0 | 1 | 7))
        {
            return Err("invalid survival mode".into());
        }
        cfg.days = self.mode_choice;
        cfg.title_models.clear();
        if serde_json::to_vec(&self.settings).map_err(|e| e.to_string())?
            != serde_json::to_vec(&cfg).map_err(|e| e.to_string())?
            || self.ticks > 500_000_000
            || !(12..=28).contains(&self.zoom)
            || !(0..360).contains(&self.camera)
            || !(0..=6).contains(&self.panel)
            || self.selected > 10000
            || self
                .open
                .iter()
                .chain(&self.reversed)
                .chain(&self.locked)
                .chain(&self.cleared)
                .chain(self.door_hp.keys())
                .any(|id| !sim.has_actor(id))
            || self.setup.invalid(sim, self)
            || self
                .adrift
                .iter()
                .any(|id| !sim.has_actor(id) || kind(sim.actor(id)) != "W04")
            || self
                .bed
                .as_ref()
                .is_some_and(|id| !sim.has_actor(id) || kind(sim.actor(id)) != "F11")
            || self
                .agents
                .iter()
                .any(|b| !sim.has_actor(&b.id) || !is_agent(sim.actor(&b.id)))
            || self.job.as_ref().is_some_and(|j| {
                (!j.id.is_empty() && (!sim.has_actor(&j.id) || kind(sim.actor(&j.id)) != j.kind))
                    || j.remaining > j.ticks
                    || j.remaining == 0
                    || j.ticks > 100_000
                    || j.units > 10_000
                    || j.start
                        .iter()
                        .chain(&j.end)
                        .any(|v| !v.is_finite() || v.abs() > 512.)
                    || j.done >= j.units
                    || j.noise > 4
            })
            || self.memory.invalid(sim)
            || self.agents_invalid(sim)
            || self.fleet_invalid(sim)
            || self.condition.invalid(self.minute())
            || self.fixtures_invalid(sim)
        {
            return Err("invalid survival session, object or action".into());
        }
        self.inventory.restore_layout(&sim.game.actors);
        let role = if sim.state.phase == "title" {
            self.settings.profession.as_str()
        } else {
            self.setup.title_job(&self.settings)
        };
        self.inventory.restore_duty(role)?;
        self.inventory.connect_production(&sim.game.actors);
        self.restore_devices(sim)?;
        self.inventory.validate(&sim.game.actors)?;
        self.rebuild(sim);
        self.perceive(sim);
        if let Some(job) = &self.job
            && !self.valid_saved_action(sim, job)
        {
            return Err("invalid action in survival save".into());
        }
        Ok(())
    }
    fn rebuild(&mut self, sim: &Simulation) {
        self.scene = Scene::build(sim, self);
        self.sight = Sight::default();
    }
    fn minute(&self) -> u32 {
        self.settings.start_minute + self.ticks / HZ
    }
    fn time(&self) -> u32 {
        self.minute() % 1440
    }
    fn dark(&self) -> bool {
        self.settings.night && !(360..1080).contains(&self.time())
    }
    fn powered(&self) -> bool {
        self.minute() < 1080
    }
    fn weather(&self) -> &str {
        self.weather_at(self.minute())
    }
    fn weather_at(&self, minute: u32) -> &str {
        if self.settings.weather != "seasonal" {
            return &self.settings.weather;
        }
        // Six-hour bulletins. The introductory crossing always has clear
        // weather, with the same first tide in all three campaign modes.
        if self.settings.days == 1 || minute < 1440 {
            return "clear";
        }
        let day = minute / 1440;
        let band = minute % 1440 / 360;
        let roll = ((self.world_seed() % 12) as u32 + day * 5 + band * 7) % 12;
        match (day / 7 % 4, roll) {
            (0, 0 | 8) | (1, 8) | (2, 2 | 4 | 9) | (3, 5) => "fog",
            (0, 4 | 7) | (1, 2 | 3 | 4 | 5) | (2, 0) | (3, 10) => "rain",
            (0, 6) | (1, 0) | (2, 1 | 7) | (3, 0 | 2 | 6 | 8) => "wind",
            _ => "clear",
        }
    }
    fn season_name(&self) -> &'static str {
        ["봄", "여름", "가을", "겨울"][self.inventory.season() % 4]
    }
    fn sky_name(&self, minute: u32) -> &'static str {
        match self.weather_at(minute) {
            "fog" => "해무",
            "rain" => "비",
            "wind" => "강풍",
            _ => "맑음",
        }
    }
    fn forecast(&self) -> String {
        let now = self.minute();
        let next = (now / 360 + 1) * 360;
        format!(
            "{} · 현재 {}   /   {} {}",
            self.season_name(),
            self.sky_name(now),
            hud::clock(next),
            self.sky_name(next)
        )
    }
    fn high_tide(&self) -> u32 {
        // Day one always has the published 20:00 high tide. Later tide
        // tables are deterministic, end before midnight, and shift by 10 min.
        let day = self.minute() / 1440;
        if self.settings.days == 1 || day == 0 {
            return 1200;
        }
        1200 - 10 * (1 + ((self.world_seed() % 6) as u32 + day) % 6)
    }
    fn tide_table(&self) -> String {
        if !self.settings.tide {
            return "조수 변화 없음".to_owned();
        }
        if self.high_tide() == 1200 {
            return "만조 20시    /    썰물 23시".into();
        }
        format!(
            "만조 {}    /    썰물 {}",
            hud::clock(self.high_tide()),
            hud::clock(self.high_tide() + 180)
        )
    }
    fn bulletin_time(&self) -> bool {
        self.settings.tide && self.time() + 30 == self.high_tide()
    }
    fn depth(&self) -> f32 {
        if !self.settings.tide {
            return 0.;
        }
        let m = self.time() + 1200 - self.high_tide();
        let h = match m {
            1170..1200 => (m - 1170) as f32 / 30.,
            1200..1380 => 1.,
            1380..1440 => (1440 - m) as f32 / 60.,
            _ => 0.,
        } * self.setup.depth();
        if self.pump > 0 { h.min(0.1) } else { h }
    }
    fn tip(&mut self, msg: impl Into<String>) {
        self.notice = msg.into();
        self.notice_until = self.ticks + 240;
    }
    fn yaw_input(&mut self, sim: &mut Simulation, c: &Controls) {
        self.camera = (self.camera + 90 * c.rotate.clamp(-1, 1)).rem_euclid(360);
        self.zoom = (self.zoom + 2 * c.zoom.clamp(-1, 1)).clamp(12, 28);
        if self.panel == 0 && self.asleep == 0 {
            if let Some(y) = c.aim_yaw.filter(|v| v.is_finite()) {
                self.target_yaw = delta(y);
            }
            self.target_yaw = delta(self.target_yaw + c.turn);
            sim.state.yaw =
                delta(sim.state.yaw + delta(self.target_yaw - sim.state.yaw).clamp(-9., 9.));
        }
    }

    fn walk(&mut self, sim: &mut Simulation, c: &Controls) {
        if self.drive(sim, c) {
            return;
        }
        let held = self.inventory.held().is_some();
        self.sprint = c.dash && !held && !self.inventory.overloaded() && self.stamina >= 15.;
        self.low = c.crouch && !self.sprint;
        self.focus = c.focus && !self.sprint && self.fatigue < 80.;
        self.walking = false;
        if self.asleep > 0
            || self
                .job
                .as_ref()
                .is_some_and(|j| matches!(j.code.as_str(), "climb" | "vault"))
        {
            return;
        }
        let forward = dir(self.camera as f32);
        let axis = (forward * c.y + Vec2::new(-forward.y, forward.x) * c.x).clamp_length_max(1.);
        let old = pos(sim.actor(&sim.player));
        if axis.length_squared() > 0.00001 && !(held && self.stamina <= 0.) && !self.grapple {
            let mut speed = if self.sprint {
                4.5
            } else if self.low {
                1.2
            } else if held {
                1.6
            } else {
                sim.game.speed
            };
            if self.focus {
                speed *= 0.5;
            }
            if self.depth() >= 0.15 && self.scene.low(old) {
                speed *= 0.55;
            }
            if self.scene.rough(old) {
                speed *= 0.75;
            }
            speed *= self.condition.mobility();
            let step = flat(axis) * speed / HZ as f32;
            let mut p = old;
            for axis in [0, 2] {
                let mut next = p;
                next[axis] += step[axis];
                if !self.can_walk(sim, p, next) {
                    continue;
                }
                p = next;
            }
            self.walking = old != p;
            if self.walking {
                let cadence = if self.sprint { 18 } else { 30 };
                if self.ticks.is_multiple_of(cadence) {
                    let level = if self.sprint {
                        3
                    } else if self.low {
                        0
                    } else if self.scene.low(p) && self.depth() > 0. || self.scene.rough(p) {
                        2
                    } else {
                        1
                    };
                    self.sound(sim, p, level + u8::from(self.wet >= 60.), "footstep");
                }
            }
            let player = &sim.player.clone();
            sim.change(player, |a| a.pos = p.to_array());
        }
        if self.walking && self.sprint {
            self.stamina -= 6. / 60.;
            self.thirst += 0.2 / 60.;
        } else if held && self.walking {
            self.stamina -= self.condition.carry_drain() / 60.;
        } else if !self.walking {
            self.stamina += self.condition.recovery()
                * if self.thirst >= 70. {
                    2.5 / 60.
                } else {
                    5. / 60.
                };
        }
        self.stamina = self
            .stamina
            .clamp(0., if self.cold >= 75. { 80. } else { 100. });
    }
    fn can_walk(&self, sim: &Simulation, old: Vec3, p: Vec3) -> bool {
        if p.x.abs().max(p.z.abs()) > self.settings.half_extent - 0.33
            || self.scene.blocked(p, 0.325, 1.8, "")
        {
            return false;
        }
        if p.y > 3. && !self.scene.bridge(p) {
            return false;
        }
        if self.depth() > 0.45
            && self.scene.low(p)
            && (!self.scene.low(old) || p.x.abs() < old.x.abs())
        {
            return false;
        }
        !self.agents.iter().any(|b| {
            let z = pos(sim.actor(&b.id));
            (p.y - z.y).abs() < 1.5
                && p.xz().distance_squared(z.xz()) < 0.62 * 0.62
                && p.distance_squared(z) < old.distance_squared(z)
        })
    }
    fn vitals(&mut self, sim: &mut Simulation) {
        if self.lamp && !self.powered() {
            if self.paid == 0 {
                if self.inventory.spend(1) {
                    self.paid = 600;
                } else {
                    self.lamp = false;
                    self.tip("거점등 전지 소진");
                }
            }
            self.paid = self.paid.saturating_sub(1);
        }
        if self.flash {
            self.battery = self.battery.saturating_sub(1);
            self.inventory.set_cell_ticks("flashlight", self.battery);
            if self.battery == 0 {
                self.flash = false;
                self.tip("손전등 전지 소진");
            }
        }
        self.pump = self.pump.saturating_sub(1);
        self.gate(sim);
        if self.ticks.is_multiple_of(HZ) {
            let weather = self.weather();
            let rain = weather == "rain";
            let wind = weather == "wind";
            self.inventory.weather(rain);
            self.inventory.advance(1, self.powered());
            let p = pos(sim.actor(&sim.player));
            self.inventory
                .exposure(p.to_array(), self.walking && self.scene.mud(p));
            for i in 0..sim.game.actors.len() {
                let a = &sim.game.actors[i];
                if kind(a) == "E12" {
                    let level = self.inventory.media_noise(&a.id);
                    if level > 0 {
                        let location = pos(sim.actor(&a.id));
                        self.sound(sim, location, level, "radio");
                    }
                }
            }
            self.thirst += 0.1;
            let bedding = self
                .bed
                .as_ref()
                .map_or(0, |id| self.inventory.sheet_wet(id));
            self.fatigue += if self.asleep > 0 {
                (-16. + 0.08 * bedding as f32) / 60.
            } else {
                5. / 60.
            };
            self.hunger += if self.asleep > 0 { 2. / 60. } else { 4. / 60. };
            if self.scene.low(p) && self.depth() > 0.15 {
                self.wet += 4.;
            } else if self.walking && self.scene.mud(p) {
                self.wet += 2.;
            } else if rain && !self.scene.inside(p) {
                self.wet += if self.inventory.worn("I05") || self.inventory.worn("I09") {
                    0.2
                } else {
                    1.
                };
            } else {
                self.wet -= 0.4;
            }
            if self.settings.days != 1 {
                let outdoors = !self.scene.inside(p);
                let chill = if self.dark() && self.wet > 50. {
                    0.4
                } else {
                    -0.35
                } + if outdoors && wind { 0.45 } else { 0. }
                    + if outdoors && self.inventory.season() == 3 {
                        0.42
                    } else {
                        0.
                    }
                    - if self.inventory.worn("I06") { 0.2 } else { 0. };
                self.cold = (self.cold + chill).clamp(0., 100.);
                if self.infection > 0. && self.infection < 100. {
                    let recovering = self.asleep > 0
                        && self.inventory.hygiene() >= 60
                        && self.thirst < 70.
                        && self.hunger < 80.;
                    self.infection =
                        (self.infection + if recovering { -0.12 } else { 0.04 }).clamp(0., 100.);
                }
            }
            self.wet = self.wet.clamp(0., 100.);
            self.thirst = self.thirst.clamp(0., 100.);
            self.fatigue = self.fatigue.clamp(0., 100.);
            self.hunger = self.hunger.clamp(0., 100.);
            if self.thirst >= 100. && self.minute().is_multiple_of(6) {
                sim.state.health -= 1;
            }
            if self.hunger >= 100. && self.minute().is_multiple_of(12) {
                sim.state.health -= 1;
            }
            if self.infection >= 100. {
                sim.state.health = 0;
            }
            if self.minute() == 1080 {
                self.tip("정전   ·   급수는 저장된 물로 계속할 수 있습니다");
            }
            if self.time() == 0 && self.settings.days != 1 {
                self.schedule = false;
            }
            if self.bulletin_time() && sim.game.actors.iter().any(|a| kind(a) == "E06") {
                self.schedule = true;
                self.tip("마을 방송   ·   30분 뒤 만조. 육교를 이용하세요");
            }
            self.drift(sim);
        }
        self.advance_devices(sim);
    }
    fn check_end(&mut self, sim: &mut Simulation) {
        let days = self.settings.days;
        let deadline = days.saturating_sub(u32::from(
            self.settings.start_minute < self.settings.end_minute,
        )) * 1440
            + self.settings.end_minute;
        let dead = sim.state.health <= 0;
        if !dead && (days == 0 || self.minute() < deadline) {
            return;
        }
        let water = self.tank(sim);
        let target = self.settings.objective_ml;
        let district = sim
            .game
            .actors
            .iter()
            .filter(|a| kind(a) == "W15")
            .map(|a| self.inventory.water(&a.id))
            .max()
            .unwrap_or_default();
        let ok = water >= target && (days != 7 || (self.broadcast && district >= target));
        self.asleep = 0;
        self.panel = 0;
        sim.state.score = water as i32;
        self.tip(if dead {
            "생존 종료".into()
        } else if ok {
            "주민들에게 식수를 전달했습니다".into()
        } else if water < target {
            format!("급수 미달   ·   공용 탱크 {} mL 부족", target - water)
        } else if district < target {
            format!("구역 급수대 {} mL 부족", target - district)
        } else {
            "송신소에 급수 기록이 없습니다".into()
        });
        sim.finish(if !dead && ok { "won" } else { "lost" });
    }
    fn tank(&self, sim: &Simulation) -> u32 {
        sim.game
            .actors
            .iter()
            .find(|a| kind(a) == "W02")
            .map_or(0, |a| self.inventory.water(&a.id))
    }
}

pub(super) fn select_mode(sim: &mut Simulation, mode: &str) {
    if let Some(s) = sim.state.survival.as_mut() {
        s.settings.days = match mode {
            "seven" => 7,
            "endless" => 0,
            _ => 1,
        };
        s.mode_choice = s.settings.days;
    }
}

pub(super) fn step(sim: &mut Simulation, c: &Controls) {
    let Some(mut s) = sim.state.survival.take() else {
        return;
    };
    if c.button == "pause" {
        s.paused = !s.paused;
    }
    if s.paused {
        sim.state.elapsed -= 1;
        sim.state.survival = Some(s);
        return;
    }
    let count = if s.asleep > 0 { 32 } else { 1 };
    for i in 0..count {
        let no_input = Controls::default();
        let c = if i == 0 { c } else { &no_input };
        s.ticks += 1;
        s.vitals(sim);
        s.yaw_input(sim, c);
        s.walk(sim, c);
        s.update_agents(sim);
        s.perceive(sim);
        if s.ticks.is_multiple_of(HZ) {
            s.rest_and_stress(sim);
        }
        s.process(sim, c);
        s.check_end(sim);
        if sim.state.phase != "playing" || s.asleep == 0 {
            break;
        }
    }
    sim.state.survival = Some(s);
}
