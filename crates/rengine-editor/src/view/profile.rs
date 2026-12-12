use super::*;
use bevy::render::{render_resource::PollType, renderer::RenderDevice};
use serde_json::{Value, json};

// Block at the end of each submitted offscreen frame. Measuring app.update
// alone would attribute queued GPU work to an arbitrary later tick.
fn wait_for_frame(app: &App) -> Result<(), String> {
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    device
        .poll(PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(30)),
        })
        .map_err(|e| format!("GPU did not finish frame: {e:?}"))?;
    Ok(())
}

pub fn profile_frames(expanded: bool) -> crate::Result<Value> {
    let start = Instant::now();
    let game = sim::benchmark_game(expanded);
    let replay = game.replay.clone();
    let actors = game.actors.len();
    let zone_count = game
        .actors
        .iter()
        .map(|a| &a.zone)
        .filter(|z| !z.is_empty())
        .collect::<BTreeSet<_>>()
        .len();
    let mut simulation = Simulation::new(&game);
    let initial = simulation.snapshot();
    let mut zones = initial.zones.clone();
    let mut app = setup(Path::new("."), game, false, Some(initial), None)?;
    prepare_offscreen(&mut app, start + Duration::from_secs(90))?;
    wait_for_frame(&app)?;
    let warmup = start.elapsed();
    let mut samples = Vec::new();
    let mut transitions = Vec::new();
    for step in &replay.steps {
        for _ in 0..step.ticks {
            let frame = Instant::now();
            simulation.step(&step.input);
            simulation.take_audio();
            app.world_mut().resource_mut::<View>().snapshot = simulation.snapshot();
            let update = frame.elapsed();
            app.update();
            wait_for_frame(&app)?;
            let elapsed = frame.elapsed();
            samples.push(elapsed);
            let current = &app.world().resource::<View>().snapshot;
            if current.zones != zones {
                transitions.push(
                    json!({"tick":current.tick,"before":zones,"after":current.zones,
                    "simulation_us":update.as_micros(),"frame_us":elapsed.as_micros()}),
                );
                zones.clone_from(&current.zones);
            }
        }
    }
    let end = &app.world().resource::<View>().snapshot;
    let count = samples.len();
    if end.phase != "won" || count == 0 {
        return Err("profile replay failed to reach the delivery exit".into());
    }
    samples.sort_unstable();
    let budget = Duration::from_nanos(1_000_000_000 / u64::from(sim::HZ));
    Ok(json!({
        "scope":"Offscreen simulation + Bevy update + GPU completion per frame. No vsync, presentation, PNG readback or audio device.",
        "size":[WIDTH,HEIGHT], "profile":if cfg!(debug_assertions) {"debug"} else {"release"},
        "actors":actors, "zones":zone_count, "frames":count, "phase":end.phase, "tick":end.tick,
        "controls_hash":crate::hash(&serde_json::to_vec(&replay)?),
        "events_hash":crate::hash(&serde_json::to_vec(&end.events)?),
        "warmup_ms":warmup.as_secs_f64()*1000.0,
        "p50_frame_us":samples[count/2].as_micros(),
        "p95_frame_us":samples[(count*95).div_ceil(100)-1].as_micros(),
        "max_frame_us":samples[count-1].as_micros(),
        "frames_over_60hz":samples.iter().filter(|t|**t>budget).count(),
        "transitions":transitions
    }))
}
