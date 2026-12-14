//! Replay perturbations and passive monitors. The simulator owns movement and rules.
//! Observations never change inputs or stop a run early when a terminal screen appears.
use crate::{
    model::{Actor, Game},
    sim::{Action, Controls, HZ, Observation, Simulation, Step},
};

#[derive(Clone, Debug)]
pub(super) struct Trial {
    pub steps: Vec<Step>,
    pub mutation: String,
    pub site: usize,
    pub offset: i32,
    pub exploration: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub(super) struct Issue {
    pub kind: String,
    pub tick: u32,
    pub actor: String,
    #[serde(default)]
    pub position: [f32; 3],
    pub detail: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub(super) struct Outcome {
    pub phase: String,
    pub tick: u32,
    pub score: i32,
    pub health: i32,
    pub goals: u32,
    pub player: [f32; 3],
    pub issues: Vec<Issue>,
    pub digest: String,
}

// One SplitMix64 stream per case. Scheduling and the order of earlier tests
// cannot affect a replay. Use fixed-width arithmetic even on 32-bit platforms.
struct Draw(u64);
impl Draw {
    fn pick(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut v = self.0;
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((v ^ (v >> 31)) % count.max(1) as u64) as usize
    }
    fn ticks(&mut self, max: u32) -> u32 {
        1 + self.pick(max as usize) as u32
    }
    fn sign(&mut self) -> f32 {
        if self.pick(2) == 0 { -1. } else { 1. }
    }
}

fn moving(c: &Controls) -> bool {
    c.x != 0. || c.y != 0.
}

fn press(c: &Controls) -> bool {
    c.jump || c.interact || c.fire || c.dash || !c.button.is_empty()
}

fn held(c: &Controls) -> Controls {
    Controls {
        x: c.x,
        y: c.y,
        ..Controls::default()
    }
}

fn segment(ticks: u32, input: Controls) -> Step {
    Step { ticks, input }
}

fn variants(game: &Game, skip: &str) -> Vec<String> {
    let mut buttons: Vec<_> = game
        .ui
        .iter()
        .filter(|w| {
            matches!(w.phase.as_str(), "playing" | "all")
                && !matches!(w.action.as_str(), "" | "retry" | "start")
                && w.action != skip
        })
        .map(|w| w.action.clone())
        .collect();
    buttons.sort();
    buttons.dedup();
    buttons
}

fn excursion(game: &Game, rng: &mut Draw, navigation: bool) -> Vec<Step> {
    // User interface puzzles have no meaningful map. Try combinations of
    // their existing actions rather than steering a stationary camera.
    let mut path = Vec::new();
    if !navigation {
        let buttons = variants(game, "");
        if !buttons.is_empty() {
            for _ in 0..3 {
                path.push(segment(rng.ticks(HZ), Controls::default()));
                let button = buttons[rng.pick(buttons.len())].clone();
                path.push(segment(
                    1,
                    Controls {
                        button,
                        ..Controls::default()
                    },
                ));
            }
            return path;
        }
    }
    let side = rng.sign();
    let axis = rng.sign();
    let directions = if game.mode == "platformer" {
        [(side, 0.), (side, 0.), (-side, 0.)]
    } else if rng.pick(2) == 0 {
        [(side, 0.), (0., axis), (-side, 0.)]
    } else {
        [(0., axis), (side, axis), (0., -axis)]
    };
    for (i, (x, y)) in directions.into_iter().enumerate() {
        let span = if i == 0 {
            HZ + rng.ticks(HZ * 4)
        } else {
            rng.ticks(HZ * 2)
        };
        let movement = Controls {
            x,
            y,
            ..Controls::default()
        };
        path.push(segment(span, movement.clone()));
        path.push(segment(
            1,
            Controls {
                jump: i == 0 && game.mode != "topdown",
                interact: i == 1,
                ..movement
            },
        ));
    }
    path
}

pub(super) fn mutate(game: &Game, base: &[Step], seed: u64, index: u32) -> Trial {
    let mut rng = Draw(seed ^ u64::from(index).wrapping_mul(0xd1342543de82ef95));
    let mut active = Vec::new();
    let mut motion = Vec::new();
    let mut actions = Vec::new();
    let mut holds = Vec::new();
    for (i, step) in base.iter().enumerate() {
        let c = &step.input;
        if c.retry || c.start || matches!(c.button.as_str(), "start" | "retry") {
            continue;
        }
        active.push(i);
        if moving(c) {
            motion.push(i);
        }
        if press(c) || c.turn != 0. || c.look != 0. {
            actions.push(i);
        }
        if step.ticks > 1 {
            holds.push(i);
        }
    }
    let slot = index % 10;
    let ui_only = motion.is_empty()
        && game.rules.iter().any(|r| r.on == "button")
        && !game
            .actors
            .iter()
            .any(|a| matches!(a.kind.as_str(), "goal" | "exit"));
    let navigation = !motion.is_empty()
        || (!ui_only
            && game.mechanic != "strategy"
            && game.mechanic != "puzzle"
            && game
                .actors
                .iter()
                .any(|a| matches!(a.kind.as_str(), "goal" | "exit" | "solid")));
    let candidates = match slot {
        0 | 1 if !holds.is_empty() => &holds,
        2 | 3 | 8 | 9 if !motion.is_empty() => &motion,
        4..=9 if !actions.is_empty() => &actions,
        _ => &active,
    };
    let site = candidates
        .get(rng.pick(candidates.len()))
        .copied()
        .unwrap_or_else(|| base.len().saturating_sub(1));
    let mut steps = base.to_vec();
    let mut offset = 0;
    let mut mutation = "delay";
    let mut exploration = slot == 9;
    if base.is_empty() {
        steps.push(segment(
            1,
            Controls {
                start: true,
                ..Controls::default()
            },
        ));
        exploration = true;
    }
    let at = if active.is_empty() { steps.len() } else { site };
    if exploration {
        let branch = excursion(game, &mut rng, navigation);
        mutation = if navigation { "terrain" } else { "explore" };
        offset = branch.iter().map(|s| s.ticks as i32).sum();
        steps.splice(at..at, branch);
    } else if let Some(src) = base.get(at) {
        let input = &src.input;
        let ticks = src.ticks;
        match slot {
            // Shorten an existing hold. Sample a wide range, not just one frame.
            0 if ticks > 1 => {
                let n = rng.ticks((ticks - 1).min(30 * 60 * HZ));
                offset = -(n as i32);
                steps[at].ticks -= n;
                mutation = "duration";
            }
            1 if ticks > 1 => {
                let n = rng.ticks(ticks.min(90));
                steps[at].ticks = steps[at].ticks.saturating_add(n);
                offset = n as i32;
                mutation = "duration";
            }
            // Interrupt part of a hold, then restore the original direction.
            2 if moving(input) && ticks > 1 => {
                let gap = rng.ticks((ticks - 1).min(HZ));
                let lead = rng.ticks(ticks - gap);
                let mut replacement = vec![
                    segment(lead, input.clone()),
                    segment(gap, Controls::default()),
                ];
                if ticks > gap + lead {
                    replacement.push(segment(ticks - gap - lead, input.clone()));
                }
                steps.splice(at..=at, replacement);
                offset = -(gap as i32);
                mutation = "gap";
            }
            3 if moving(input) => {
                let factor = (200 + rng.pick(790)) as f32 / 1000.;
                steps[at].input.x *= factor;
                steps[at].input.y *= factor;
                mutation = "drift";
            }
            4 if moving(input) && ticks > 1 && !press(input) => {
                let gap = rng.ticks(ticks.min(30 * 60 * HZ));
                let tail = ticks - gap;
                steps[at] = segment(gap, Controls::default());
                if tail > 0 {
                    steps.insert(at + 1, segment(tail, input.clone()));
                }
                mutation = "drop";
                offset = -(gap as i32);
            }
            4 if moving(input) || press(input) || input.turn != 0. || input.look != 0. => {
                steps[at].input = if press(input) || input.turn != 0. || input.look != 0. {
                    held(input)
                } else {
                    Controls::default()
                };
                offset = -(ticks.min(30 * 60 * HZ) as i32);
                mutation = "drop";
            }
            5 if press(input) => {
                let gap = rng.ticks(25);
                steps.splice(
                    at + 1..at + 1,
                    [segment(gap, held(input)), segment(1, input.clone())],
                );
                offset = gap as i32 + 1;
                mutation = "repeat";
            }
            6 if !input.button.is_empty() => {
                let buttons = variants(game, &input.button);
                if buttons.is_empty() {
                    steps[at].input.button.clear();
                    offset = -(ticks.min(30 * 60 * HZ) as i32);
                    mutation = "drop";
                } else {
                    steps[at].input.button = buttons[rng.pick(buttons.len())].clone();
                    mutation = "wrong_button";
                }
            }
            6 if moving(input) && ticks > 1 => {
                // A brief wrong-way input tests steering recovery rather than
                // replacing an entire run with a different route.
                let span = rng.ticks((ticks - 1).min(HZ));
                let mut changed = input.clone();
                changed.x *= -1.;
                changed.y *= -1.;
                steps[at] = segment(span, changed);
                steps.insert(at + 1, segment(ticks - span, input.clone()));
                mutation = "steering";
                offset = span as i32;
            }
            // Move an action earlier without dropping the preceding direction.
            7 if at > 0 && base[at - 1].ticks > 1 => {
                let n = rng.ticks((base[at - 1].ticks - 1).min(90));
                steps[at - 1].ticks -= n;
                offset = -(n as i32);
            }
            8 if moving(input) => {
                let angle = rng.sign() * (0.02 + rng.pick(160) as f32 / 100.);
                let (s, c) = angle.sin_cos();
                let dir = &mut steps[at].input;
                dir.x = (input.x * c - input.y * s).clamp(-1., 1.);
                dir.y = (input.y * c + input.x * s).clamp(-1., 1.);
                mutation = "steering";
            }
            _ => {}
        }
    }
    if mutation == "delay" && offset == 0 {
        offset = rng.ticks(90) as i32;
        steps.insert(at, segment(offset as u32, Controls::default()));
    }
    // Keep generated traces within the engine's half-hour replay budget.
    let mut remaining = 30 * 60 * HZ;
    steps.retain_mut(|s| {
        s.ticks = s.ticks.min(remaining);
        remaining -= s.ticks;
        s.ticks > 0
    });
    Trial {
        steps,
        mutation: mutation.into(),
        site,
        offset,
        exploration,
    }
}

fn report(
    list: &mut Vec<Issue>,
    kind: &str,
    tick: u32,
    actor: &str,
    position: [f32; 3],
    detail: impl FnOnce() -> String,
) {
    if list.len() < 32 && !list.iter().any(|i| i.kind == kind && i.actor == actor) {
        list.push(Issue {
            kind: kind.into(),
            tick,
            actor: actor.into(),
            position: position.map(|x| if x.is_finite() { x } else { 0. }),
            detail: detail(),
        });
    }
}

// A scene envelope is a heuristic, not a designer-supplied kill volume.
// Include all streamed zones, authored paths and scripted moves. Unbounded
// empty scenes have no usable landmarks and don't receive this check.
struct Terrain<'a> {
    solids: Vec<&'a Actor>,
    dynamic: bool,
    dimensions: usize,
    min: [f32; 3],
    max: [f32; 3],
    landmarks: usize,
    margin: f32,
    floor: f32,
}

impl<'a> Terrain<'a> {
    fn new(game: &'a Game) -> Self {
        let mut map = Self {
            solids: vec![],
            dynamic: false,
            dimensions: if game.is_3d() { 3 } else { 2 },
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
            landmarks: 0,
            margin: (game.view_height * 0.6).max(8.),
            floor: f32::INFINITY,
        };
        for a in &game.actors {
            map.floor = map.floor.min(a.pos[1] - a.size[1] * 0.5);
            if a.kind == "solid" {
                map.solids.push(a);
                map.dynamic |= !a.path.is_empty();
            }
            if a.kind != "player" && a.kind != "prop" {
                map.landmarks += 1;
            }
            for pos in std::iter::once(&a.pos).chain(a.path.iter()) {
                map.extend(a, pos);
            }
        }
        for action in game.rules.iter().flat_map(|rule| &rule.actions) {
            if let Action::Move { target, pos } = action
                && let Some(a) = game.actor(target)
            {
                map.dynamic |= a.kind == "solid";
                map.extend(a, pos);
            }
        }
        map
    }
    fn extend(&mut self, actor: &Actor, pos: &[f32; 3]) {
        for (i, &v) in pos.iter().enumerate() {
            self.min[i] = self.min[i].min(v - actor.size[i] * 0.5);
            self.max[i] = self.max[i].max(v + actor.size[i] * 0.5);
        }
    }
    fn penetrates(&self, player: &Actor, wall: &Actor) -> bool {
        (0..self.dimensions).all(|axis| {
            let depth = (player.size[axis] + wall.size[axis]) * 0.5
                - (player.pos[axis] - wall.pos[axis]).abs();
            depth
                > (0.025f32)
                    .min(player.size[axis].min(wall.size[axis]) * 0.2)
                    .max(0.001)
        })
    }
    fn inspect(&self, sim: &Simulation, state: &Observation<'_>, issues: &mut Vec<Issue>) {
        let player = state.player;
        // Avoid walking the ECS for distant, static scene geometry. Only the
        // final test against live, visible solids is authoritative.
        if self.dynamic
            || self
                .solids
                .iter()
                .any(|s| self.penetrates(player, s) && !state.hidden.contains(&s.id))
        {
            for wall in sim
                .visible()
                .filter(|a| a.kind == "solid" && self.penetrates(player, a))
            {
                report(
                    issues,
                    "collision",
                    state.tick,
                    &wall.id,
                    player.pos,
                    || {
                        format!(
                            "플레이어 {}의 충돌 상자 {:?}가 활성 지형 {}의 내부와 겹칩니다. 지형 중심 {:?}, 크기 {:?}.",
                            player.id, player.pos, wall.id, wall.pos, wall.size
                        )
                    },
                );
            }
        }
    }
}

#[derive(Default)]
struct Monitor {
    issues: Vec<Issue>,
    outside: u32,
    still: u32,
    directions: u8,
    obstacle: String,
    last_attempt: u32,
    target: String,
    misses: u32,
    last_pos: [f32; 3],
    last_score: i32,
    last_goals: u32,
    last_flags: std::collections::BTreeSet<String>,
    last_vehicle: String,
    last_use: bool,
    // A long blockage that was subsequently resolved is not a failed test.
    pending: Option<Issue>,
}

impl Monitor {
    fn reset_progress(&mut self) {
        self.still = 0;
        self.directions = 0;
        self.obstacle.clear();
        self.target.clear();
        self.misses = 0;
        self.last_attempt = 0;
        self.pending = None;
    }
    fn inspect(&mut self, sim: &Simulation, game: &Game, terrain: &Terrain<'_>, input: &Controls) {
        let s = sim.observe();
        let player = s.player;
        if !s.fault.is_empty() {
            report(
                &mut self.issues,
                "invalid",
                s.tick,
                &player.id,
                player.pos,
                || format!("시뮬레이션 오류가 발생했습니다. {}", s.fault),
            );
        }
        if !player.pos.iter().all(|x| x.is_finite())
            || !player.yaw.is_finite()
            || !player.size.iter().all(|x| x.is_finite() && *x > 0.)
        {
            report(
                &mut self.issues,
                "invalid",
                s.tick,
                &player.id,
                player.pos,
                || "플레이어의 위치, 크기 또는 회전 값이 유효하지 않습니다.".into(),
            );
            return;
        }
        if s.elapsed == 0 {
            return;
        }
        // The authored board, side-view duel and racing mechanics have their
        // own movement and collision models. Don't diagnose their camera proxy.
        if !matches!(game.mechanic.as_str(), "" | "fps" | "platform") {
            return;
        }
        if s.elapsed == 1 {
            self.reset_progress();
            self.outside = 0;
            self.last_use = false;
        }
        let terminal = s.phase != "playing";
        if terminal
            && !s
                .events
                .last()
                .is_some_and(|e| e.tick == s.tick && matches!(e.name.as_str(), "won" | "lost"))
        {
            return;
        }
        terrain.inspect(sim, &s, &mut self.issues);
        let pos = player.pos;
        if game.mode == "platformer" && pos[1] < terrain.floor - 12. {
            report(&mut self.issues, "out_of_bounds", s.tick, "", pos, || {
                format!(
                    "플랫폼 낙하 한계 아래에 도달했습니다. Y={:.2}, 한계={:.2}. 의도한 추락 패배인지 확인하세요.",
                    pos[1],
                    terrain.floor - 12.
                )
            });
        }
        let beyond = terrain.landmarks > 0
            && (0..terrain.dimensions).any(|i| {
                // A jump or fall is not a lateral escape from the level.
                if i == 1 && game.mode != "topdown" {
                    return false;
                }
                pos[i] < terrain.min[i] - terrain.margin || pos[i] > terrain.max[i] + terrain.margin
            });
        self.outside = if beyond { self.outside + 1 } else { 0 };
        if self.outside == HZ / 2 {
            report(&mut self.issues, "out_of_bounds", s.tick, "", pos, || {
                format!(
                    "배치된 오브젝트와 이동 경로의 추정 범위 {:?} ~ {:?}를 {:.1} 이상 벗어난 상태가 0.5초간 지속됐습니다. 현재 위치 {:?}. 명시된 맵 경계가 없어 자유 탐색일 수 있습니다.",
                    terrain.min, terrain.max, terrain.margin, pos
                )
            });
        }
        if terminal {
            if s.phase == "won" {
                self.pending = None;
            }
            return;
        }
        let mut interacted = false;
        let mut wall = None;
        for event in s.events.iter().rev().take_while(|e| e.tick == s.tick) {
            match event.name.as_str() {
                "interact" | "mount" | "dismount" | "collect" | "goal" => interacted = true,
                "blocked" => wall = Some(&event.source),
                _ => {}
            }
        }
        let progressed = interacted
            || s.goals != self.last_goals
            || s.score != self.last_score
            || s.flags != &self.last_flags
            || s.vehicle != self.last_vehicle;
        let moved =
            (0..terrain.dimensions).any(|axis| (pos[axis] - self.last_pos[axis]).abs() > 0.0001);
        if progressed || moved {
            self.reset_progress();
        }
        self.last_pos = pos;
        self.last_goals = s.goals;
        self.last_score = s.score;
        if s.flags != &self.last_flags {
            self.last_flags.clone_from(s.flags);
        }
        if self.last_vehicle != s.vehicle {
            self.last_vehicle = s.vehicle.to_owned();
        }
        if let Some(id) = wall {
            self.obstacle.clone_from(id);
        }
        if !moved && !progressed && game.speed > 0.02 && (game.mode == "topdown" || s.grounded) {
            let y = if game.mode == "platformer" {
                0.
            } else {
                input.y
            };
            if input.x.abs().max(y.abs()) > 0.3 {
                self.directions |= if input.x.abs() >= y.abs() {
                    if input.x > 0. { 1 } else { 2 }
                } else if y > 0. {
                    4
                } else {
                    8
                };
                self.still += 1;
                if self.still >= HZ * 2 && self.directions.count_ones() >= 2 {
                    if !self.pending.as_ref().is_some_and(|i| i.kind == "stuck") {
                        self.pending = Some(Issue {
                            kind: "stuck".into(),
                            tick: s.tick,
                            position: pos,
                            actor: self.obstacle.clone(),
                            detail: format!(
                                "{}틱 동안 여러 방향으로 이동을 시도했으나 위치 {:?}, 목표 수, 점수와 상태가 그대로입니다. 주변 지형과 이동 가능 경로를 확인하세요.",
                                self.still, pos
                            ),
                        });
                    }
                } else if self.still >= HZ * 3
                    && !self.obstacle.is_empty()
                    && self.pending.is_none()
                {
                    self.pending = Some(Issue {
                        kind: "blocked".into(),
                        tick: s.tick,
                        position: pos,
                        actor: self.obstacle.clone(),
                        detail: format!(
                            "{}틱 이상 같은 장애물 앞에서 이동 입력에 반응하지 않았습니다. 위치 {:?}. 의도한 차단 또는 우회 경로인지 확인하세요.",
                            self.still, pos
                        ),
                    });
                }
            }
        }
        // Only count separate attempts near a relevant object. Holding E,
        // chatting successfully and pressing E in empty space don't qualify.
        let used = input.interact || input.button == "interact";
        if used
            && !self.last_use
            && !progressed
            && game.mechanic.is_empty()
            && let Some(target) = sim
                .visible()
                .filter(|a| {
                    a.id != player.id
                        && (matches!(a.kind.as_str(), "npc" | "vehicle")
                            || a.tags.iter().any(|tag| tag == "interactive")
                            || game
                                .rules
                                .iter()
                                .any(|r| r.on == "interact" && r.source == a.id))
                })
                .map(|a| {
                    let d = (0..terrain.dimensions)
                        .map(|i| {
                            ((pos[i] - a.pos[i]).abs() - 0.5 * (player.size[i] + a.size[i]))
                                .max(0.)
                                .powi(2)
                        })
                        .sum::<f32>();
                    (a, d)
                })
                .filter(|(_, d)| *d <= 2.25)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(a, _)| a)
        {
            if self.target != target.id || s.tick.saturating_sub(self.last_attempt) > HZ * 3 {
                self.misses = 0;
                self.target.clone_from(&target.id);
            }
            self.misses += 1;
            self.last_attempt = s.tick;
            if self.misses >= 3 && self.pending.is_none() {
                self.pending = Some(Issue {
                    kind: "blocked".into(),
                    tick: s.tick,
                    position: pos,
                    actor: self.target.clone(),
                    detail: format!(
                        "상호작용 범위에서 {}회 시도했으나 응답 이벤트나 진행 변화가 없습니다. 시선 방향과 사이를 가로막는 지형을 확인하세요.",
                        self.misses
                    ),
                });
            }
        }
        self.last_use = used;
    }
}

pub(super) fn run(game: &Game, steps: &[Step]) -> Outcome {
    let mut sim = Simulation::new(game);
    let terrain = Terrain::new(game);
    let mut monitor = Monitor::default();
    let player = game
        .actors
        .iter()
        .find(|a| a.kind == "player" && !a.id.is_empty());
    let invalid = if player.is_none() {
        Some("플레이어를 찾지 못했습니다.")
    } else if steps.iter().map(|s| u64::from(s.ticks)).sum::<u64>() > u64::from(30 * 60 * HZ) {
        Some("재생 시간이 30분을 초과했습니다.")
    } else if steps.iter().any(|step| {
        let c = &step.input;
        step.ticks == 0
            || !(-1.0..=1.).contains(&c.x)
            || !(-1.0..=1.).contains(&c.y)
            || !c.look.is_finite()
            || !c.turn.is_finite()
            || c.aim_yaw
                .is_some_and(|yaw| !(-360.0..=360.0).contains(&yaw))
            || !(-1..=1).contains(&c.rotate)
            || !(-1..=1).contains(&c.zoom)
            || !c.button.is_empty()
                && !game.ui.iter().any(|w| w.action == c.button)
                && !(game.mechanic == "survival" && crate::sim::survival::button(&c.button))
    }) {
        Some("입력의 틱 수, 이동 방향, 회전 또는 버튼이 올바르지 않습니다.")
    } else {
        None
    };
    if let Some(detail) = invalid {
        report(
            &mut monitor.issues,
            "invalid",
            0,
            "",
            player.map_or([0.; 3], |a| a.pos),
            || detail.to_owned(),
        );
    } else {
        for step in steps {
            for _ in 0..step.ticks {
                sim.step(&step.input);
                monitor.inspect(&sim, game, &terrain, &step.input);
            }
        }
    }
    if let Some(issue) = monitor.pending {
        monitor.issues.push(issue);
    }
    let snapshot = sim.snapshot();
    let mut player = snapshot
        .actors
        .iter()
        .find(|a| a.kind == "player")
        .map_or([0.; 3], |p| p.pos);
    for axis in &mut player {
        if !axis.is_finite() {
            *axis = 0.;
        }
    }
    let digest = blake3::hash(&serde_json::to_vec(&snapshot).unwrap_or_default())
        .to_hex()
        .to_string();
    Outcome {
        phase: snapshot.phase,
        tick: snapshot.tick,
        score: snapshot.score,
        health: snapshot.health,
        goals: snapshot.goals,
        player,
        issues: monitor.issues,
        digest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor(id: &str, kind: &str, x: f32, y: f32) -> Actor {
        Actor {
            id: id.into(),
            kind: kind.into(),
            pos: [x, y, 0.],
            ..Default::default()
        }
    }

    fn scene() -> Game {
        Game {
            actors: vec![actor("hero", "player", 0., 0.)],
            ..Game::default()
        }
    }

    fn start() -> Step {
        segment(
            1,
            Controls {
                start: true,
                ..Default::default()
            },
        )
    }

    fn drive(ticks: u32, x: f32, y: f32) -> Step {
        segment(
            ticks,
            Controls {
                x,
                y,
                ..Default::default()
            },
        )
    }

    #[test]
    fn independent_seeded_mutations_include_replayable_failures() {
        let mut game = scene();
        game.actors.push(actor("gate", "exit", 18., 0.));
        let base = [start(), drive(240, 1., 0.)];
        let mut unique = std::collections::BTreeSet::new();
        let mut explored = 0;
        let mut failed = false;
        for i in 0..1000 {
            let a = mutate(&game, &base, 4389, i);
            let b = mutate(&game, &base, 4389, i);
            let data = serde_json::to_vec(&a.steps).unwrap();
            assert_eq!(data, serde_json::to_vec(&b.steps).unwrap());
            assert!(a.site < base.len() && a.steps.iter().all(|s| s.ticks > 0));
            assert_eq!(a.exploration, i % 10 == 9);
            if a.exploration {
                explored += 1;
            }
            if !a.exploration && !failed {
                let result = run(&game, &a.steps);
                failed = result.phase != "won";
                assert_eq!(result, run(&game, &b.steps));
            }
            unique.insert(data);
        }
        assert!(failed && unique.len() > 500);
        assert_eq!(explored, 100);
        assert_eq!(run(&game, &base).phase, "won");
    }

    #[test]
    fn transient_contact_or_backing_away_does_not_report_a_defect() {
        let mut g = scene();
        g.actors.push(actor("east", "solid", 1., 0.));
        assert!(run(&g, &[start(), drive(72, 1., 0.)]).issues.is_empty());
        let blocked = run(&g, &[start(), drive(200, 1., 0.)]);
        assert_eq!(blocked.issues[0].kind, "blocked");
        assert_eq!(blocked.issues[0].actor, "east");
        assert!(
            run(&g, &[start(), drive(200, 1., 0.), drive(10, -1., 0.)])
                .issues
                .is_empty()
        );
        g.actors.push(actor("north", "solid", 0., 1.));
        let stuck = run(&g, &[start(), drive(70, 1., 0.), drive(70, 0., 1.)]);
        assert_eq!(stuck.issues[0].kind, "stuck");
    }

    #[test]
    fn ui_exploration_ignores_camera_blockers() {
        let mut g = scene();
        g.actors.push(actor("anchor", "solid", 1., 0.));
        g.rules.push(crate::sim::Rule {
            on: "button".into(),
            ..Default::default()
        });
        g.ui.push(crate::model::Widget {
            action: "bell".into(),
            ..Default::default()
        });
        let trial = mutate(&g, &[start(), Step::default()], 7, 9);
        assert_eq!(trial.mutation, "explore");
        assert!(trial.steps.iter().all(|s| !moving(&s.input)));
        assert!(trial.steps.iter().any(|s| s.input.button == "bell"));
    }

    #[test]
    fn issue_records_detection_position_instead_of_terminal_position() {
        let mut g = scene();
        g.actors.push(actor("crate", "solid", 0.3, 0.));
        let outcome = run(&g, &[start(), drive(26, -1., 0.)]);
        assert_eq!(outcome.issues[0].position, [0.; 3]);
        assert_ne!(outcome.issues[0].position, outcome.player);
    }

    #[test]
    fn solid_overlap_is_distinct_from_a_blocked_path() {
        let mut g = scene();
        g.actors.push(actor("crate", "solid", 0.3, 0.));
        let hit = run(&g, &[start(), Step::default()]);
        assert_eq!(hit.issues.len(), 1);
        assert_eq!(hit.issues[0].kind, "collision");
        assert_eq!(hit.issues[0].actor, "crate");
        g.actors[1].tags.push("hidden".into());
        assert!(run(&g, &[start()]).issues.is_empty());
    }

    #[test]
    fn only_distinct_occluded_interactions_count() {
        let mut g = scene();
        let mut panel = actor("panel", "solid", 1., 0.);
        panel.size[0] = 0.1;
        g.actors.extend([panel, actor("vendor", "npc", 2., 0.)]);
        let tap = segment(
            1,
            Controls {
                interact: true,
                ..Controls::default()
            },
        );
        let held = segment(30, tap.input.clone());
        assert!(run(&g, &[start(), held]).issues.is_empty());
        let inputs = [
            start(),
            tap.clone(),
            Step::default(),
            tap.clone(),
            Step::default(),
            tap,
        ];
        let issue = &run(&g, &inputs).issues[0];
        assert_eq!(issue.kind, "blocked");
        assert_eq!(issue.actor, "vendor");
        g.actors[1].tags.push("hidden".into());
        assert!(run(&g, &inputs).issues.is_empty());
    }

    #[test]
    fn scene_envelope_includes_distant_streamed_targets() {
        let mut game = scene();
        game.stream_radius = 3.;
        game.actors.push(actor("gate", "exit", -3., 0.));
        let steps = [start(), drive(300, 1., 0.)];
        assert!(
            run(&game, &steps)
                .issues
                .iter()
                .any(|i| i.kind == "out_of_bounds")
        );
        let mut far = actor("next", "goal", 60., 0.);
        far.zone = "far".into();
        game.actors.push(far);
        assert!(run(&game, &steps).issues.is_empty());
        assert_eq!(run(&game, &[drive(0, 0., 0.)]).issues[0].kind, "invalid");
    }

    #[test]
    fn digest_covers_the_terminal_screen_and_trailing_inputs() {
        let mut g = scene();
        g.actors.push(actor("exit", "exit", 0., 0.));
        g.replay.steps = vec![start(), drive(45, 1., 0.)];
        let outcome = run(&g, &g.replay.steps);
        let snapshot = crate::sim::replay(&g).unwrap();
        assert_eq!(outcome.tick, 46);
        assert_eq!(outcome.phase, "won");
        assert_eq!(
            outcome.digest,
            blake3::hash(&serde_json::to_vec(&snapshot).unwrap())
                .to_hex()
                .to_string()
        );
    }
}
