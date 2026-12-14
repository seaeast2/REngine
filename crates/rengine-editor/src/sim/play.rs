use super::*;
use std::collections::VecDeque;

pub(super) const MAX_TICKS: u32 = 60 * 60 * 30;
const EVENT_WINDOW: usize = 2048;
const MAX_SIGNALS: usize = 128;

impl Simulation {
    pub fn step(&mut self, input: &Controls) {
        let tick = self.state.tick.saturating_add(1);
        let clicked = !input.button.is_empty()
            && self.game.ui.iter().any(|w| {
                w.action == input.button
                    && (w.phase == "all" || w.phase == self.state.phase)
                    && (w.text != "{message}" || !self.state.message.is_empty())
            });
        let reseed = self.game.mechanic == "survival"
            && input.button == "retry_seed"
            && matches!(self.state.phase.as_str(), "won" | "lost");
        let retry = input.retry || input.button == "retry" || reseed;
        if retry {
            if self.game.mechanic == "survival" {
                survival::setup::retry(self, reseed);
            } else {
                *self = Self::new(&self.game);
            }
        }
        self.state.tick = tick;
        self.state
            .effects
            .retain(|flash| tick.saturating_sub(flash.tick) < 180);
        if self.player.is_empty() {
            return;
        }
        let survival_mode = self.game.mechanic == "survival"
            && matches!(input.button.as_str(), "seven" | "endless" | "first");
        if self.game.mechanic == "survival"
            && self.state.phase == "title"
            && input.button.starts_with("world.")
            && survival::setup::cycle(self, &input.button)
        {
            return;
        }
        if self.state.phase == "title"
            && (input.start || input.button == "start" || survival_mode || retry)
        {
            if survival_mode {
                survival::select_mode(self, &input.button);
            }
            if self.game.mechanic == "survival" {
                survival::setup::launch(self);
            }
            self.state.phase = "playing".into();
            self.emit("start", "");
        }
        if self.state.phase != "playing" {
            if clicked {
                self.emit("button", &input.button);
            }
            return;
        }
        self.state.elapsed = self.state.elapsed.saturating_add(1);
        self.emit("tick", "");
        if clicked {
            self.emit("button", &input.button);
        }
        if self.state.phase != "playing" {
            return;
        }
        match self.game.mechanic.as_str() {
            "fps" => fps::step(self, input),
            "racing" => racing::step(self, input),
            "rogue" => rogue::step(self, input),
            "souls" => souls::step(self, input),
            "puzzle" => puzzle::step(self, input),
            "strategy" => strategy::step(self, input),
            "platform" => platform::step(self, input),
            "survival" => survival::step(self, input),
            _ => {
                self.advance(input);
                if input.interact || input.button == "interact" {
                    self.interact();
                }
                self.contacts();
            }
        }
        if self.state.phase == "playing"
            && self.game.time_limit > 0.
            && self.state.elapsed >= (self.game.time_limit * HZ as f32).ceil() as u32
        {
            self.emit("timer", "");
            self.finish("lost");
        }
        self.stream();
    }

    /// The first terminal transition wins. Terminal hooks may still set
    /// messages and effects but may not recursively transition the game.
    pub(super) fn finish(&mut self, phase: &str) {
        if self.state.phase == "playing" {
            self.state.phase = phase.to_owned();
            self.emit(phase, "");
        }
    }

    pub(super) fn emit(&mut self, name: &str, source: &str) {
        if !self.state.fault.is_empty() {
            return;
        }
        // Finish all matching rules before processing any signals they emit.
        // The queue is bounded even for acyclic graphs with heavy fan-out.
        let mut queue = VecDeque::new();
        self.dispatch(name, source, &mut queue);
        let mut count = 0;
        while let Some(signal) = queue.pop_front() {
            count += 1;
            if count + queue.len() > MAX_SIGNALS {
                self.state.fault = format!(
                    "signal limit {MAX_SIGNALS} at tick {} after {name}:{source}",
                    self.state.tick
                );
                self.state.message.clone_from(&self.state.fault);
                self.state.phase = "lost".into();
                return;
            }
            self.dispatch("signal", &signal, &mut queue);
        }
    }

    fn dispatch(&mut self, name: &str, source: &str, queue: &mut VecDeque<String>) {
        if name != "tick" {
            if self.state.events.len() >= EVENT_WINDOW {
                self.state.events.drain(..EVENT_WINDOW / 2);
            }
            self.state.events.push(Event {
                tick: self.state.tick,
                name: name.to_owned(),
                source: source.to_owned(),
            });
        }
        for index in 0..self.game.rules.len() {
            let r = &self.game.rules[index];
            let s = &self.state;
            if r.on != name
                || (!r.source.is_empty() && r.source != source)
                || (!r.requires.is_empty() && !s.flags.contains(&r.requires))
                || (!r.unless.is_empty() && s.flags.contains(&r.unless))
                || s.score < r.min_score
                || (r.once && s.triggered.contains(&index))
                || s.elapsed < r.after
                || (r.every != 0 && !(s.elapsed - r.after).is_multiple_of(r.every))
            {
                continue;
            }
            if r.once {
                self.state.triggered.insert(index);
            }
            for action in r.actions.clone() {
                match action {
                    Action::Message { text } => self.state.message = text,
                    cue @ (Action::Tone { .. } | Action::Sound { .. }) => {
                        if self.state.audio.len() < 32 {
                            self.state.audio.push(cue)
                        }
                    }
                    Action::Emit { signal } => {
                        queue.push_back(signal);
                        if queue.len() > MAX_SIGNALS {
                            return;
                        }
                    }
                    Action::Set { flag } => {
                        self.state.flags.insert(flag);
                    }
                    Action::Clear { flag } => {
                        self.state.flags.remove(&flag);
                    }
                    Action::Score { value } => {
                        self.state.score = self.state.score.saturating_add(value)
                    }
                    Action::Health { value } => {
                        self.state.health = self.state.health.saturating_add(value)
                    }
                    Action::Effect { id, target } => {
                        if self.state.effects.len() >= 256 {
                            self.state.effects.remove(0);
                        }
                        if self.active.contains_key(&target) || self.dormant.contains_key(&target) {
                            self.state.effects.push(Flash {
                                tick: self.state.tick,
                                id,
                                pos: self.actor(&target).pos,
                            });
                        }
                    }
                    Action::Clip { id, target } => self.change(&target, |a| a.clip = id),
                    Action::Move { target, pos } => self.change(&target, |a| a.pos = pos),
                    Action::Hide { target } => {
                        self.state.hidden.insert(target);
                    }
                    Action::Show { target } => {
                        self.state.hidden.remove(&target);
                    }
                    Action::Win => self.finish("won"),
                    Action::Lose => self.finish("lost"),
                }
            }
        }
    }

    /// Store only runtime properties, not mutable definitions of assets,
    /// collisions or rules. Load in a temporary World before replacing play.
    pub fn save(&self) -> String {
        let bodies: BTreeMap<_, _> = self
            .game
            .actors
            .iter()
            .map(|a| {
                let actor = self.actor(&a.id);
                (&a.id, (actor.pos, actor.yaw, &actor.clip))
            })
            .collect();
        let mut state = serde_json::to_value(&self.state).unwrap();
        if !self.game.mechanic.is_empty() {
            let visuals: BTreeMap<_, _> = self
                .game
                .actors
                .iter()
                .filter_map(|a| {
                    let b = self.actor(&a.id);
                    (a.asset != b.asset || a.color != b.color || a.size != b.size)
                        .then_some((&a.id, (&b.asset, &b.color, b.size)))
                })
                .collect();
            state["visuals"] = serde_json::json!(visuals);
        }
        serde_json::to_string(&(fingerprint(&self.game), state, bodies)).unwrap()
    }

    pub fn load(&mut self, data: &str) -> Result<(), String> {
        type Bodies = BTreeMap<String, ([f32; 3], f32, String)>;
        let (hash, state, bodies): (String, Session, Bodies) =
            serde_json::from_str(data).map_err(|e| format!("invalid save: {e}"))?;
        if hash != fingerprint(&self.game)
            || bodies.len() != self.game.actors.len()
            || self.game.actors.iter().any(|a| !bodies.contains_key(&a.id))
        {
            return Err("save belongs to a different game revision".into());
        }
        if !matches!(state.phase.as_str(), "title" | "playing" | "won" | "lost")
            || state.elapsed > state.tick
            || state.tick > 100_000_000
            || state.vars.len() > 4096
            || state
                .vars
                .iter()
                .any(|(k, v)| k.len() > 128 || v.unsigned_abs() > 1_000_000_000)
            || bodies.values().any(|(pos, yaw, _)| {
                !yaw.is_finite() || pos.iter().any(|p| !p.is_finite() || p.abs() > 1e7)
            })
            || !state.yaw.is_finite()
            || !state.pitch.is_finite()
            || state.hidden.contains(&self.player)
            || (!state.vehicle.is_empty()
                && !self
                    .game
                    .actor(&state.vehicle)
                    .is_some_and(|v| v.kind == "vehicle"))
            || state
                .collected
                .iter()
                .any(|id| !self.game.actor(id).is_some_and(|a| a.kind == "goal"))
            || state
                .hidden
                .iter()
                .chain(&state.touching)
                .chain(&state.blocked)
                .any(|id| !bodies.contains_key(id))
            || state
                .waypoints
                .iter()
                .any(|(id, i)| !self.game.actor(id).is_some_and(|a| *i < 2 * a.path.len()))
        {
            return Err("invalid saved progress or actor references".into());
        }
        let mut next = Self::new(&self.game);
        next.state = state;
        for (id, (pos, yaw, clip)) in bodies {
            next.change(&id, |a| {
                a.pos = pos;
                a.yaw = yaw;
                a.clip = clip;
            });
        }
        for (id, (asset, color, size)) in std::mem::take(&mut next.state.visuals) {
            if self.game.mechanic.is_empty()
                || !next.has_actor(&id)
                || (!asset.is_empty()
                    && !self
                        .game
                        .assets
                        .iter()
                        .any(|a| a.id == asset && matches!(a.kind.as_str(), "image" | "model")))
                || !size.iter().all(|v| v.is_finite() && *v > 0. && *v <= 1e6)
                || !matches!(color.len(), 7 | 9)
                || !color.starts_with('#')
                || !color[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("invalid saved visual".into());
            }
            next.change(&id, |a| {
                a.asset = asset;
                a.color = color;
                a.size = size;
            });
        }
        next.stream();
        if let Some(mut world) = next.state.survival.take() {
            if next.game.mechanic != "survival" {
                return Err("unexpected survival state".into());
            }
            world.restore(&next)?;
            next.state.survival = Some(world);
        } else if next.game.mechanic == "survival" {
            return Err("missing survival state".into());
        }
        *self = next;
        Ok(())
    }
}

fn fingerprint(game: &Game) -> String {
    blake3::hash(&serde_json::to_vec(game).unwrap())
        .to_hex()
        .to_string()
}

pub fn example_replay(mode: &str) -> Replay {
    let direction = if matches!(mode, "first_person" | "third_person") {
        Controls {
            y: 1.,
            ..Default::default()
        }
    } else {
        Controls {
            x: 1.,
            ..Default::default()
        }
    };
    Replay {
        steps: vec![
            Step {
                ticks: 1,
                input: Controls {
                    start: true,
                    ..Default::default()
                },
            },
            Step {
                ticks: 240,
                input: direction,
            },
        ],
        expect: vec!["start".into(), "goal".into(), "exit".into(), "won".into()],
        phase: "won".into(),
    }
}

pub fn replay(game: &Game) -> Result<Snapshot, String> {
    run(game, None)
}

pub fn replay_at(game: &Game, tick: u32) -> Result<Snapshot, String> {
    run(game, Some(tick))
}

fn run(game: &Game, stop: Option<u32>) -> Result<Snapshot, String> {
    let errors = validate(game);
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    let limit = stop.unwrap_or(MAX_TICKS);
    if limit > MAX_TICKS {
        return Err(format!("tick {limit} exceeds {MAX_TICKS}"));
    }
    if stop.is_none() && game.replay.steps.is_empty() {
        return Err("replay.steps is empty".into());
    }
    let mut sim = Simulation::new(game);
    let mut expected = game.replay.expect.iter().peekable();
    let mut blocker = None;
    for step in &game.replay.steps {
        for _ in 0..step.ticks {
            if sim.state.tick == limit {
                return Ok(sim.snapshot());
            }
            sim.step(&step.input);
            if !sim.state.fault.is_empty() {
                return Err(sim.state.fault);
            }
            for event in sim
                .state
                .events
                .iter()
                .rev()
                .take_while(|e| e.tick == sim.state.tick)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                if event.name == "blocked" {
                    blocker = Some((event.tick, event.source.clone()));
                }
                if expected.peek().is_some_and(|s| {
                    s.as_str() == event.name || **s == format!("{}:{}", event.name, event.source)
                }) {
                    expected.next();
                }
            }
        }
    }
    if let Some(tick) = stop {
        while sim.state.tick < tick {
            sim.step(&Controls::default());
            if !sim.state.fault.is_empty() {
                return Err(sim.state.fault);
            }
        }
    } else if expected.peek().is_some() || sim.state.phase != game.replay.phase {
        return Err(format!(
            "replay tick {}: expected phase {} next event {:?}, observed {} at {:?} goals {}/{}; blocked {:?}; last {:?}",
            sim.state.tick,
            game.replay.phase,
            expected.peek(),
            sim.state.phase,
            sim.actor(&sim.player).pos,
            sim.state.collected.len(),
            sim.total,
            blocker,
            sim.state.events.last()
        ));
    }
    Ok(sim.snapshot())
}
