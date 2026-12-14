//! Headless, input-only driver for Projects/ZombieSurvivor/scripts/week.py.
//! One normal Replay Step per JSON line, one public HUD response per line.
//! No project edits, clock overrides, private inventory or hidden positions.
use rengine_editor::{
    project,
    sim::{Simulation, Step},
    validate,
};
use serde_json::json;
use std::{
    env,
    io::{self, BufRead, Write},
    path::PathBuf,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env::args_os().nth(1).ok_or("missing project path")?);
    let (_, project) = project::load(&root)?;
    validate::ensure(&root, &project.game)?;
    let mut sim = Simulation::new(&project.game);
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut cursor = 0;
    for line in io::stdin().lock().lines() {
        let step: Step = serde_json::from_str(&line?)?;
        if !(1..=10_800).contains(&step.ticks) || step.input.retry {
            return Err("expected one uninterrupted run in bounded steps".into());
        }
        for _ in 0..step.ticks {
            sim.step(&step.input);
            sim.take_audio();
        }
        let view = sim.snapshot();
        let player = view
            .actors
            .iter()
            .find(|a| a.kind == "player")
            .ok_or("no visible player")?;
        let events = view
            .events
            .iter()
            .filter(|e| e.tick > cursor && e.name != "tick")
            .map(|e| format!("{}:{}", e.name, e.source))
            .collect::<Vec<_>>();
        cursor = view.tick;
        let response = json!({
            "tick":view.tick, "phase":view.phase, "score":view.score,
            "health":view.health, "pos":player.pos, "yaw":view.yaw,
            "labels":view.labels, "events":events, "message":view.message
        });
        serde_json::to_writer(&mut out, &response)?;
        out.write_all(b"\n")?;
        out.flush()?;
        if view.phase == "won" || view.phase == "lost" {
            break;
        }
    }
    Ok(())
}
