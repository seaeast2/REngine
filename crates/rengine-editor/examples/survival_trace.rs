//! Replay a real save-compatible session and print only information visible to
//! the player. Run from the repository root, passing the game and replay paths.
use rengine_editor::{
    project,
    sim::{Replay, Simulation},
    validate,
};
use std::{env, fs, path::Path, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        return Err("usage: survival_trace <game-directory> <replay.json> ...".into());
    }
    let root = Path::new(&args[0]);
    let (_, project) = project::load(root)?;
    let mut game = project.game;
    let mut ok = true;
    for file in &args[1..] {
        let replay: Replay = serde_json::from_slice(&fs::read(file)?)?;
        game.replay = replay.clone();
        validate::ensure(root, &game)?;
        let mut sim = Simulation::new(&game);
        let mut restores = 0u32;
        let mut next_midnight = 1440;
        let mut last_health = game.health;
        let mut times = Vec::new();
        let mut first = true;
        let mut cursor = 0;
        let mut expected = replay.expect.iter().peekable();
        println!("--- {file}");
        for step in &replay.steps {
            for _ in 0..step.ticks {
                let now = Instant::now();
                sim.step(&step.input);
                sim.take_audio();
                times.push(now.elapsed().as_nanos());
            }
            let s = sim.snapshot();
            for e in s.events.iter().filter(|e| e.tick > cursor) {
                if expected.peek().is_some_and(|name| {
                    **name == e.name || **name == format!("{}:{}", e.name, e.source)
                }) {
                    expected.next();
                }
            }
            cursor = s.tick;
            let player = s.actors.iter().find(|a| a.kind == "player").unwrap();
            let interactions = step.input.interact || !step.input.button.is_empty();
            if interactions
                || first
                || last_health != s.health
                || step.ticks > 100
                || s.phase != "playing"
                || !s.message.is_empty()
            {
                println!(
                    "{:5} {:>7.2} {:>7.2} {:>6.1}° hp={} {} {} | {} {}",
                    s.tick,
                    player.pos[0],
                    player.pos[2],
                    s.yaw,
                    s.health,
                    s.phase,
                    s.message,
                    s.labels.get("@survival.prompt").map_or("", String::as_str),
                    s.labels.get("@survival.status").map_or("", String::as_str)
                );
            }
            first = false;
            last_health = s.health;
            let minute = s.vars.get("world_minute").copied().unwrap_or_default();
            if s.phase == "playing"
                && ((restores == 0 && s.tick >= 2200) || minute >= next_midnight)
            {
                let data = sim.save();
                let mut restored = Simulation::new(&game);
                restored.load(&data)?;
                assert_eq!(data, restored.save(), "save/load changed session bytes");
                assert_eq!(
                    serde_json::to_value(&s)?,
                    serde_json::to_value(restored.snapshot())?,
                    "load changed player observation"
                );
                sim = restored;
                restores += 1;
                next_midnight = (minute / 1440 + 1) * 1440;
            }
            if matches!(s.phase.as_str(), "won" | "lost") {
                break;
            }
        }
        let s = sim.snapshot();
        times.sort_unstable();
        if times.is_empty() {
            return Err("empty replay".into());
        }
        let passed = s.phase == replay.phase && expected.peek().is_none();
        println!(
            "passed={passed} ending={} next={:?} stored={}mL restores={restores} p95={}us max={}us",
            s.phase,
            expected.peek(),
            s.score,
            times[times.len() * 95 / 100] / 1000,
            times.last().unwrap() / 1000
        );
        ok &= passed;
    }
    if !ok {
        return Err("survival scenario failed".into());
    }
    Ok(())
}
