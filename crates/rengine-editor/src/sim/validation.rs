use super::*;

const SIGNALS: &[&str] = &[
    "start", "tick", "timer", "button", "arrive", "enter", "leave", "interact", "mount",
    "dismount", "blocked", "collect", "goal", "damage", "exit", "won", "lost", "signal",
];

fn check_source(game: &Game, on: &str, source: &str) -> bool {
    if !SIGNALS.contains(&on) {
        return false;
    }
    if source.is_empty() {
        return true;
    }
    if on == "button" {
        return game.ui.iter().any(|w| w.action == source);
    }
    if on == "signal" {
        if !game.mechanic.is_empty() && source.len() <= 128 && !source.trim().is_empty() {
            return true;
        }
        return game
            .rules
            .iter()
            .flat_map(|r| &r.actions)
            .any(|op| matches!(op,Action::Emit{signal} if signal==source));
    }
    let Some(actor) = game.actor(source) else {
        return false;
    };
    match on {
        "start" | "tick" | "timer" | "won" | "lost" => false,
        "arrive" => !actor.path.is_empty(),
        "mount" | "dismount" => actor.kind == "vehicle",
        "blocked" => actor.kind == "solid",
        "collect" => matches!(actor.kind.as_str(), "goal" | "pickup"),
        "goal" => actor.kind == "goal",
        "exit" => actor.kind == "exit",
        "damage" => actor.kind == "hazard",
        _ => actor.kind != "player",
    }
}

// Reject signal cycles without recursive search on user-authored graphs.
fn validate_signals(game: &Game, errors: &mut Vec<String>) {
    let mut outgoing = BTreeMap::<&str, Vec<&str>>::new();
    let mut incoming = BTreeMap::<&str, usize>::new();
    for (i, r) in game
        .rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.on == "signal")
    {
        for action in &r.actions {
            if let Action::Emit { signal } = action {
                if r.source.is_empty() {
                    errors.push(format!("rules[{i}] wildcard signal cannot emit signals"));
                    continue;
                }
                outgoing.entry(&r.source).or_default().push(signal);
                incoming.entry(&r.source).or_default();
                *incoming.entry(signal).or_default() += 1;
            }
        }
    }
    let mut ready: Vec<_> = incoming
        .iter()
        .filter_map(|(&name, &n)| (n == 0).then_some(name))
        .collect();
    while let Some(name) = ready.pop() {
        if let Some(targets) = outgoing.remove(name) {
            for target in targets {
                let n = incoming.get_mut(target).unwrap();
                *n -= 1;
                if *n == 0 {
                    ready.push(target);
                }
            }
        }
    }
    if !outgoing.is_empty() {
        errors.push(format!("signal cycle or dependent edges {outgoing:?}"));
    }
}

pub fn validate(game: &Game) -> Vec<String> {
    let mut errors = Vec::new();
    validate_signals(game, &mut errors);
    if !matches!(
        game.mechanic.as_str(),
        "" | "fps" | "rogue" | "souls" | "strategy" | "puzzle" | "racing" | "platform" | "survival"
    ) {
        errors.push(format!("unknown mechanic {}", game.mechanic));
    }
    if game.mechanic == "survival" {
        survival::validate(game, &mut errors);
    } else if game.survival.is_some() {
        errors.push("survival settings require the survival mechanic".into());
    }
    if !matches!(
        game.mode.as_str(),
        "platformer" | "topdown" | "first_person" | "third_person"
    ) {
        errors.push(format!("unknown mode {}", game.mode));
    }
    if !(0.0..=100.).contains(&game.speed)
        || game.speed == 0.
        || game.health <= 0
        || game.time_limit < 0.
        || game.stream_radius < 0.
    {
        errors.push(
            "require speed in (0,100], health > 0, non-negative time_limit and stream_radius"
                .into(),
        );
    }
    if game.actors.iter().filter(|a| a.kind == "player").count() != 1 {
        errors.push("actors: expected exactly one player".into());
    }
    let mut ids = BTreeSet::new();
    for a in &game.actors {
        if a.id.is_empty() || !ids.insert(&a.id) {
            errors.push(format!("actors: duplicate/empty id {:?}", a.id));
        }
        if a.kind == "player" && a.tags.iter().any(|t| t == "hidden") {
            errors.push(format!("{}: player cannot be hidden", a.id));
        }
        if !a.path.is_empty() && (a.kind == "player" || a.speed <= 0.)
            || !(0.0..=100.).contains(&a.speed)
            || a.path.iter().flatten().any(|x| !x.is_finite())
        {
            errors.push(format!(
                "{}: path needs a non-player, finite waypoints and speed in (0,100]",
                a.id
            ));
        }
    }
    for (i, r) in game.rules.iter().enumerate() {
        if !check_source(game, &r.on, &r.source) {
            errors.push(format!(
                "rules[{i}] invalid event/source {}:{}",
                r.on, r.source
            ));
        }
        if r.actions.is_empty() || !r.requires.is_empty() && r.requires == r.unless {
            errors.push(format!("rules[{i}] empty actions or contradictory flags"));
        }
        for (j, action) in r.actions.iter().enumerate() {
            let invalid = match action {
                Action::Set { flag } | Action::Clear { flag } => flag.trim().is_empty(),
                Action::Tone { hz, duration } => {
                    !(32.0..=8000.).contains(hz) || !(1..=240).contains(duration)
                }
                Action::Sound { id } => {
                    !game.assets.iter().any(|a| a.id == *id && a.kind == "audio")
                }
                Action::Emit { signal } => signal.trim().is_empty() || signal.len() > 128,
                Action::Effect { id, target } => {
                    game.actor(target).is_none() || !game.effects.iter().any(|f| f.id == *id)
                }
                Action::Clip { id, target } => !game.actor(target).is_some_and(|a| {
                    game.rigs.iter().any(|rig| {
                        rig.id == a.rig && (id.is_empty() || rig.clips.iter().any(|c| c.id == *id))
                    })
                }),
                Action::Move { target, pos } => {
                    game.actor(target).is_none() || pos.iter().any(|x| !x.is_finite())
                }
                Action::Hide { target } | Action::Show { target } => {
                    !game.actor(target).is_some_and(|a| a.kind != "player")
                }
                _ => false,
            };
            if invalid {
                errors.push(format!(
                    "rules[{i}].actions[{j}] invalid target or value {action:?}"
                ));
            }
        }
    }
    if !matches!(
        game.replay.phase.as_str(),
        "title" | "playing" | "won" | "lost"
    ) {
        errors.push(format!("invalid replay.phase {}", game.replay.phase));
    }
    let mut ticks = 0u64;
    for (i, step) in game.replay.steps.iter().enumerate() {
        let c = &step.input;
        if step.ticks == 0
            || !(-1.0..=1.).contains(&c.x)
            || !(-1.0..=1.).contains(&c.y)
            || !c.turn.is_finite()
            || !c.look.is_finite()
            || c.aim_yaw.is_some_and(|yaw| !yaw.is_finite())
            || !(-1..=1).contains(&c.rotate)
            || !(-1..=1).contains(&c.zoom)
            || (!c.button.is_empty()
                && !game.ui.iter().any(|w| w.action == c.button)
                && !(game.mechanic == "survival" && survival::button(&c.button)))
        {
            errors.push(format!(
                "replay.steps[{i}] invalid ticks, axis, angle or button"
            ));
        }
        ticks += u64::from(step.ticks);
    }
    if ticks > u64::from(play::MAX_TICKS) {
        errors.push(format!("replay {ticks} ticks exceeds {}", play::MAX_TICKS));
    }
    for event in &game.replay.expect {
        let (on, source) = event.split_once(':').unwrap_or((event, ""));
        if on == "tick" || !check_source(game, on, source) {
            errors.push(format!("replay.expect invalid event {event}"));
        }
    }
    errors
}
