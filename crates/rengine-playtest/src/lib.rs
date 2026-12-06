use bevy::prelude::*;
use serde::Serialize;
use std::{collections::BTreeMap, path::Path, time::Instant};

mod runner;
pub use runner::Runner;

#[derive(Clone)]
pub struct InputStep {
    pub after: Option<&'static str>,
    pub tick: u32,
    pub key: KeyCode,
    pub pressed: bool,
}

pub enum Trigger {
    State(&'static str),
    Event(&'static str),
}

pub struct Checkpoint {
    pub name: &'static str,
    pub trigger: Trigger,
    pub within_ticks: u32,
    pub capture: bool,
}

pub struct Scenario {
    pub name: &'static str,
    pub tick_hz: u32,
    pub seed: Option<u64>,
    pub inputs: Vec<InputStep>,
    pub checkpoints: Vec<Checkpoint>,
}

#[derive(Clone, Serialize)]
pub struct Observation {
    pub tick: u32,
    pub state: &'static str,
    pub outcome: Option<&'static str>,
    pub hp: Option<u32>,
    pub position: Option<[f32; 2]>,
    pub kills: Option<u32>,
}

#[derive(Serialize)]
pub struct Event {
    pub name: &'static str,
    pub tick: u32,
    pub replay_tick: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureStatus {
    Saved,
    Failed,
    NotRequested,
}

#[derive(Serialize)]
pub struct Frame {
    pub status: CaptureStatus,
    pub camera: &'static str,
    pub width: u32,
    pub height: u32,
    pub requested_tick: u32,
    pub observed_tick: Option<u32>,
    pub file: Option<String>,
    pub reason: Option<String>,
}

#[derive(Serialize)]
pub struct CheckpointResult {
    pub name: &'static str,
    pub replay_tick: u32,
    pub observation: Observation,
    pub frame: Option<Frame>,
}

#[derive(Serialize)]
pub struct RuleFailure {
    pub checkpoint: &'static str,
    pub reason: String,
}

#[derive(Serialize)]
pub struct Timing {
    pub load_ms: u128,
    pub replay_ms: u128,
    pub capture_ms: u128,
}

#[derive(Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub session_id: String,
    pub project_revision: String,
    pub scenario: &'static str,
    pub tick_hz: u32,
    pub seed: Option<u64>,
    pub inputs: Vec<RecordedInput>,
    pub rules_passed: bool,
    pub captures_passed: Option<bool>,
    pub checkpoints: Vec<CheckpointResult>,
    pub last_observation: Observation,
    pub last_event: Option<Event>,
    pub rule_failure: Option<RuleFailure>,
    pub timing: Timing,
}

#[derive(Serialize)]
pub struct RecordedInput {
    pub replay_tick: u32,
    pub key: String,
    pub pressed: bool,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.rules_passed && self.captures_passed != Some(false)
    }
}

pub struct Request<'a> {
    pub session_id: String,
    pub project_revision: &'a str,
    pub output: &'a Path,
}

impl Runner {
    pub fn run(
        &mut self,
        scenario: &Scenario,
        request: Request<'_>,
        reset: impl FnOnce(&mut World),
        observe: impl Fn(&mut World) -> Observation,
        events: impl Fn(&Observation, &Observation) -> Vec<&'static str>,
    ) -> Report {
        let load_started = Instant::now();
        let init_ms = std::mem::take(&mut self.initial_load_ms);
        self.reset(reset);
        let mut report = Report {
            schema_version: 1,
            session_id: request.session_id,
            project_revision: request.project_revision.to_owned(),
            scenario: scenario.name,
            tick_hz: scenario.tick_hz,
            seed: scenario.seed,
            inputs: Vec::new(),
            rules_passed: true,
            captures_passed: self.capture_enabled().then_some(true),
            checkpoints: Vec::new(),
            last_observation: observe(self.world()),
            last_event: None,
            rule_failure: None,
            timing: Timing {
                load_ms: init_ms + load_started.elapsed().as_millis(),
                replay_ms: 0,
                capture_ms: 0,
            },
        };
        let mut reached = BTreeMap::new();
        let mut replay_tick = 0;
        let mut observed_events = Vec::new();
        for checkpoint in &scenario.checkpoints {
            let replay_started = Instant::now();
            let end = replay_tick + checkpoint.within_ticks;
            let matched = loop {
                if match checkpoint.trigger {
                    Trigger::State(state) => report.last_observation.state == state,
                    Trigger::Event(event) => observed_events.contains(&event),
                } {
                    break true;
                }
                if replay_tick == end {
                    break false;
                }
                let inputs = scenario.inputs.iter().filter(|input| {
                    let tick = match input.after {
                        Some(name) => reached.get(name).map(|tick: &u32| tick + input.tick),
                        None => Some(input.tick),
                    };
                    tick == Some(replay_tick)
                });
                self.step(
                    scenario.tick_hz,
                    inputs.map(|input| {
                        report.inputs.push(RecordedInput {
                            replay_tick,
                            key: format!("{:?}", input.key),
                            pressed: input.pressed,
                        });
                        (input.key, input.pressed)
                    }),
                );
                replay_tick += 1;
                let next = observe(self.world());
                observed_events = events(&report.last_observation, &next);
                if let Some(name) = observed_events.last() {
                    report.last_event = Some(Event {
                        name,
                        tick: next.tick,
                        replay_tick,
                    });
                }
                report.last_observation = next;
            };
            report.timing.replay_ms += replay_started.elapsed().as_millis();
            if !matched {
                report.rules_passed = false;
                report.rule_failure = Some(RuleFailure {
                    checkpoint: checkpoint.name,
                    reason: format!(
                        "condition not reached within {} ticks",
                        checkpoint.within_ticks
                    ),
                });
                break;
            }
            reached.insert(checkpoint.name, replay_tick);
            let frame = checkpoint.capture.then(|| {
                let started = Instant::now();
                let frame = self.capture(
                    request.output,
                    checkpoint.name,
                    &report.last_observation,
                    &observe,
                );
                report.timing.capture_ms += started.elapsed().as_millis();
                if matches!(frame.status, CaptureStatus::Failed) {
                    report.captures_passed = Some(false);
                }
                frame
            });
            report.checkpoints.push(CheckpointResult {
                name: checkpoint.name,
                replay_tick,
                observation: report.last_observation.clone(),
                frame,
            });
            observed_events.clear();
        }
        report
    }
}
