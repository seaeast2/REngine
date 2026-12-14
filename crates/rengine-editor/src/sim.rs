//! One fixed-step play World for the packaged game, editor captures and AI replays.
//! Stable authored ids order collision and rule processing independently of ECS ids.

use crate::model::{Actor, Game};
use bevy::prelude::{Entity, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod benchmark;
mod delivery;
mod fps;
#[cfg(feature = "render")]
pub(crate) mod frame_metrics;
mod platform;
mod play;
mod puzzle;
mod racing;
mod rogue;
mod souls;
mod spatial;
mod strategy;
pub mod survival;
#[cfg(test)]
mod tests;
mod validation;
pub use benchmark::{benchmark, benchmark_game};
pub use delivery::delivery_game;
pub use play::{example_replay, replay, replay_at};
pub use validation::validate;

pub const HZ: u32 = 60;

fn inactive(v: &bool) -> bool {
    !*v
}

fn zero(v: &i32) -> bool {
    *v == 0
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Controls {
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    pub look: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aim_yaw: Option<f32>,
    #[serde(skip_serializing_if = "inactive")]
    pub crouch: bool,
    #[serde(skip_serializing_if = "inactive")]
    pub focus: bool,
    #[serde(skip_serializing_if = "inactive")]
    pub hold: bool,
    #[serde(skip_serializing_if = "zero")]
    pub rotate: i32,
    #[serde(skip_serializing_if = "zero")]
    pub zoom: i32,
    pub start: bool,
    pub jump: bool,
    #[serde(skip_serializing_if = "inactive")]
    pub fire: bool,
    #[serde(skip_serializing_if = "inactive")]
    pub dash: bool,
    pub interact: bool,
    pub retry: bool,
    pub button: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Step {
    pub ticks: u32,
    pub input: Controls,
}

impl Default for Step {
    fn default() -> Self {
        Self {
            ticks: 1,
            input: Controls::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Replay {
    pub steps: Vec<Step>,
    pub expect: Vec<String>,
    pub phase: String,
}

impl Default for Replay {
    fn default() -> Self {
        Self {
            steps: Vec::new(),
            expect: Vec::new(),
            phase: "won".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    pub on: String,
    pub source: String,
    pub requires: String,
    pub unless: String,
    pub min_score: i32,
    pub after: u32,
    pub every: u32,
    pub once: bool,
    pub actions: Vec<Action>,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            on: String::new(),
            source: String::new(),
            requires: String::new(),
            unless: String::new(),
            min_score: i32::MIN,
            after: 0,
            every: 0,
            once: false,
            actions: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Message { text: String },
    Set { flag: String },
    Clear { flag: String },
    Emit { signal: String },
    Score { value: i32 },
    Health { value: i32 },
    Tone { hz: f32, duration: u32 },
    Sound { id: String },
    Effect { id: String, target: String },
    Clip { id: String, target: String },
    Move { target: String, pos: [f32; 3] },
    Hide { target: String },
    Show { target: String },
    Win,
    Lose,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub tick: u32,
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Flash {
    pub tick: u32,
    pub id: String,
    pub pos: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
    pub actors: Vec<Actor>,
    pub yaw: f32,
    pub pitch: f32,
    pub phase: String,
    pub tick: u32,
    pub score: i32,
    pub health: i32,
    pub goals: u32,
    pub total: u32,
    pub message: String,
    pub vehicle: String,
    pub flags: BTreeSet<String>,
    pub effects: Vec<Flash>,
    pub events: Vec<Event>,
    pub zones: BTreeSet<String>,
    pub elapsed: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, i32>,
}

#[derive(Default, Serialize, Deserialize)]
struct Session {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    survival: Option<Box<survival::State>>,
    #[serde(skip)]
    audio: Vec<Action>,
    #[serde(default)]
    fault: String,
    tick: u32,
    elapsed: u32,
    yaw: f32,
    pitch: f32,
    phase: String,
    score: i32,
    health: i32,
    message: String,
    vehicle: String,
    flags: BTreeSet<String>,
    effects: Vec<Flash>,
    events: Vec<Event>,
    collected: BTreeSet<String>,
    hidden: BTreeSet<String>,
    triggered: BTreeSet<usize>,
    touching: BTreeSet<String>,
    blocked: BTreeSet<String>,
    immune_until: u32,
    vertical_speed: f32,
    grounded: bool,
    waypoints: BTreeMap<String, usize>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    vars: BTreeMap<String, i32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    visuals: BTreeMap<String, (String, String, [f32; 3])>,
}

pub struct Simulation {
    game: Game,
    world: World,
    active: BTreeMap<String, Entity>,
    dormant: BTreeMap<String, Actor>,
    zones: BTreeSet<String>,
    index: BTreeMap<String, spatial::Zone>,
    player: String,
    total: u32,
    state: Session,
}

/// Borrowed, allocation-free view for planners and fixed-tick probes. Use
/// after validation, when the play world has exactly one player.
pub(crate) struct Observation<'a> {
    pub player: &'a Actor,
    pub phase: &'a str,
    pub tick: u32,
    pub elapsed: u32,
    pub score: i32,
    pub health: i32,
    pub goals: u32,
    pub vehicle: &'a str,
    pub flags: &'a BTreeSet<String>,
    pub events: &'a [Event],
    pub hidden: &'a BTreeSet<String>,
    pub grounded: bool,
    pub fault: &'a str,
}

impl Simulation {
    pub fn take_audio(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.state.audio)
    }
    pub fn new(game: &Game) -> Self {
        let mut sim = Self {
            game: game.clone(),
            world: World::new(),
            active: BTreeMap::new(),
            dormant: BTreeMap::new(),
            zones: BTreeSet::new(),
            index: spatial::Zone::index(game),
            player: String::new(),
            total: 0,
            state: Session {
                phase: "title".into(),
                health: game.health,
                ..Session::default()
            },
        };
        for actor in &game.actors {
            if actor.kind == "player" {
                sim.player.clone_from(&actor.id);
                sim.state.yaw = actor.yaw;
            }
            if actor.kind == "goal" {
                sim.total += 1;
            }
            if actor.tags.iter().any(|t| t == "hidden") {
                sim.state.hidden.insert(actor.id.clone());
            }
            sim.dormant.insert(actor.id.clone(), actor.clone());
        }
        sim.stream();
        if game.mechanic == "survival" && !sim.player.is_empty() {
            sim.state.survival = Some(Box::new(survival::State::new(&sim)));
        }
        sim
    }

    fn var(&self, key: &str) -> i32 {
        self.state.vars.get(key).copied().unwrap_or(0)
    }
    fn set_var(&mut self, key: &str, value: i32) {
        self.state.vars.insert(key.to_owned(), value);
    }
    fn has_actor(&self, id: &str) -> bool {
        self.active.contains_key(id) || self.dormant.contains_key(id)
    }
    fn cue(&mut self, id: &str) {
        if self
            .game
            .assets
            .iter()
            .any(|a| a.id == id && a.kind == "audio")
        {
            self.state.audio.push(Action::Sound { id: id.to_owned() });
        }
    }
    fn actor(&self, id: &str) -> &Actor {
        if let Some(entity) = self.active.get(id) {
            self.world.get::<Actor>(*entity).unwrap()
        } else {
            &self.dormant[id]
        }
    }

    fn change(&mut self, id: &str, edit: impl FnOnce(&mut Actor)) {
        if let Some(entity) = self.active.get(id) {
            edit(&mut self.world.get_mut::<Actor>(*entity).unwrap());
        } else if let Some(actor) = self.dormant.get_mut(id) {
            edit(actor);
        }
    }

    pub(crate) fn observe(&self) -> Observation<'_> {
        let s = &self.state;
        Observation {
            player: self.actor(&self.player),
            phase: &s.phase,
            tick: s.tick,
            elapsed: s.elapsed,
            score: s.score,
            health: s.health,
            goals: s.collected.len() as u32,
            vehicle: &s.vehicle,
            flags: &s.flags,
            events: &s.events,
            hidden: &s.hidden,
            grounded: s.grounded,
            fault: &s.fault,
        }
    }
    pub(crate) fn visible(&self) -> impl Iterator<Item = &Actor> {
        self.active
            .iter()
            .filter(|(id, _)| !self.state.hidden.contains(*id))
            .map(|(_, e)| self.world.get::<Actor>(*e).unwrap())
    }

    pub fn snapshot(&self) -> Snapshot {
        let s = &self.state;
        let mut out = Snapshot {
            labels: BTreeMap::new(),
            actors: if s.survival.is_some() {
                Vec::new()
            } else {
                self.visible().cloned().collect()
            },
            yaw: s.yaw,
            pitch: s.pitch,
            phase: s.phase.clone(),
            tick: s.tick,
            score: s.score,
            health: s.health,
            goals: s.collected.len() as u32,
            total: self.total,
            message: s.message.clone(),
            vehicle: s.vehicle.clone(),
            flags: s.flags.clone(),
            effects: s.effects.clone(),
            events: s.events.clone(),
            zones: self.zones.clone(),
            elapsed: s.elapsed,
            vars: s.vars.clone(),
        };
        if let Some(world) = &s.survival {
            world.frame(self, &mut out);
        }
        out
    }
}
