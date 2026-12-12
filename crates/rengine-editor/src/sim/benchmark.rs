use super::*;
use serde_json::{Value, json};
use std::{mem::size_of, time::Instant};

/// Deterministic route, identical authored controls. Timing is observational.
/// No generated actors are placed on the route or given gameplay rules.
pub fn benchmark_game(expanded: bool) -> Game {
    let mut game = delivery_game();
    if !expanded {
        return game;
    }
    for district in 0..64 {
        let zone = format!("annex-{district}");
        for prop in 0..24 {
            let offset = (district % 8) as f32;
            let depth = (district / 8) as f32;
            game.actors.push(Actor {
                id: format!("{zone}-{prop}"),
                zone: zone.clone(),
                pos: [
                    7. + offset * 18. + (prop % 4) as f32 * 2.,
                    1.,
                    8. - depth * 18. - (prop / 4) as f32 * 2.,
                ],
                ..Default::default()
            });
        }
    }
    game
}

pub fn benchmark() -> Value {
    let baseline = measure(&benchmark_game(false));
    let game = benchmark_game(true);
    let expanded = measure(&game);
    json!({
        "scenario":"Dawn Courier",
        "build":if cfg!(debug_assertions) {"debug"} else {"optimized"},
        "tick_hz":HZ,
        "controls_hash":blake3::hash(&serde_json::to_vec(&game.replay).unwrap()).to_hex().to_string(),
        "same_outcome":baseline["result"]==expanded["result"],
        "baseline":baseline,"expanded":expanded,
        "scope":"headless World step including streaming, transition times include the entire tick",
        "memory_estimate":"Actor inline storage + capacity of owned buffers. Excludes containers, ECS overhead, GPU and allocator metadata."
    })
}

fn actor_bytes(a: &Actor) -> usize {
    size_of::<Actor>()
        + [
            &a.id, &a.parent, &a.prefab, &a.kind, &a.shape, &a.color, &a.zone, &a.asset, &a.rig,
            &a.clip, &a.effect,
        ]
        .iter()
        .map(|s| s.capacity())
        .sum::<usize>()
        + a.tags.capacity() * size_of::<String>()
        + a.tags.iter().map(String::capacity).sum::<usize>()
        + a.path.capacity() * size_of::<[f32; 3]>()
}

fn measure(game: &Game) -> Value {
    let start = Instant::now();
    let mut sim = Simulation::new(game);
    let open_us = start.elapsed().as_micros();
    let mut timings = Vec::new();
    let mut transitions = Vec::new();
    let mut zones = sim.zones.clone();
    let mut peak = sim.active.len();
    let active_bytes = |sim: &Simulation| {
        sim.active
            .keys()
            .map(|id| actor_bytes(sim.actor(id)))
            .sum::<usize>()
    };
    let mut peak_bytes = active_bytes(&sim);
    let mut checkpoint = Value::Null;
    for step in &game.replay.steps {
        for _ in 0..step.ticks {
            let begin = Instant::now();
            sim.step(&step.input);
            let ns = begin.elapsed().as_nanos() as u64;
            timings.push(ns);
            if zones != sim.zones {
                let loaded: Vec<_> = sim.zones.difference(&zones).collect();
                let unloaded: Vec<_> = zones.difference(&sim.zones).collect();
                transitions.push(
                    json!({"tick":sim.state.tick,"loaded":loaded,"unloaded":unloaded,
                    "step_ns":ns,"active":sim.active.len()}),
                );
                peak = peak.max(sim.active.len());
                peak_bytes = peak_bytes.max(active_bytes(&sim));
                zones = sim.zones.clone();
            }
            if sim.state.tick == 125 {
                let save_start = Instant::now();
                let saved = sim.save();
                let save_us = save_start.elapsed().as_micros();
                let mut other = Simulation::new(game);
                let load_start = Instant::now();
                let loaded = other.load(&saved);
                let load_us = load_start.elapsed().as_micros();
                let equal = loaded.is_ok() && other.save() == saved && other.zones == sim.zones;
                checkpoint = json!({"tick":125,"bytes":saved.len(),"save_us":save_us,"load_us":load_us,
                    "restored":equal,"error":loaded.err()});
                if equal {
                    sim = other;
                }
            }
        }
    }
    timings.sort_unstable();
    let n = timings.len();
    let actor_memory = sim
        .game
        .actors
        .iter()
        .map(|a| actor_bytes(a) + actor_bytes(sim.actor(&a.id)))
        .sum::<usize>();
    let budget_ns = 1_000_000_000 / u64::from(HZ);
    json!({
        "actors":game.actors.len(),
        "zones":game.actors.iter().map(|a|&a.zone).filter(|z|!z.is_empty()).collect::<BTreeSet<_>>().len(),
        "world_init_us":open_us,"peak_active":peak,"peak_active_actor_bytes":peak_bytes,
        "resident_actor_bytes":actor_memory,
        "steps":n,"p50_step_ns":timings[n/2],"p95_step_ns":timings[(n*95).div_ceil(100)-1],
        "max_step_ns":timings[n-1],"ticks_over_60hz":timings.iter().filter(|t|**t>budget_ns).count(),
        "transitions":transitions,"checkpoint":checkpoint,
        "result":{"phase":sim.state.phase,"score":sim.state.score,
            "position":sim.actor(&sim.player).pos,"flags":sim.state.flags,
            "events_hash":blake3::hash(&serde_json::to_vec(&sim.state.events).unwrap()).to_hex().to_string()}
    })
}
