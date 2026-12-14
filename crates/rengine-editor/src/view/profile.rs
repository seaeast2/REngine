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

struct ProjectFrame {
    tick: u32,
    total: Duration,
    simulation: Duration,
    perception: Duration,
    bevy: Duration,
    wait: Duration,
    draw: draw::DrawMetrics,
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e6
}

impl ProjectFrame {
    // Each row is a single real frame. Subsystem percentiles are not additive.
    fn breakdown(&self) -> Value {
        json!({
            "tick":self.tick, "frame_us":micros(self.total),
            "simulation_snapshot_us":micros(self.simulation),
            "perception_us":micros(self.perception),
            "bevy_update_us":micros(self.bevy), "gpu_wait_us":micros(self.wait),
            "draw_sync_us":micros(self.draw.duration),
            "bodies":{"live":self.draw.live,"created":self.draw.created,"removed":self.draw.removed,
              "moved":self.draw.moved,"recolored":self.draw.recolored}
        })
    }
}

/// Measure an authored replay on the actual offscreen GPU path. The sample
/// window is in simulation ticks, so hardware running slower than 60 Hz still
/// sees exactly the same inputs and camera positions as faster hardware.
pub fn profile_project(root: &Path, warmup: u32, samples: u32) -> crate::Result<Value> {
    use bevy::render::renderer::RenderAdapterInfo;
    let (revision, source) = crate::project::load(root)?;
    let game = source.game;
    crate::validate::ensure(root, &game)?;
    let total = warmup.checked_add(samples).ok_or("frame range overflow")?;
    let available: u64 = game.replay.steps.iter().map(|s| u64::from(s.ticks)).sum();
    if samples == 0 || u64::from(total) > available {
        return Err(format!(
            "need a positive sample count and {total} replay frames, available {available}"
        )
        .into());
    }
    let replay = game.replay.clone();
    let actors = game.actors.len();
    let infected = game
        .actors
        .iter()
        .filter(|a| {
            a.kind == "npc"
                && matches!(
                    a.tags.first().map(String::as_str),
                    Some("L01" | "L02" | "L03")
                )
        })
        .count();
    let interact = game
        .actors
        .iter()
        .filter(|a| a.tags.iter().any(|t| t == "interactive" || t == "item"))
        .count();
    let survival = game.mechanic == "survival";
    let mut simulation = Simulation::new(&game);
    let init = Instant::now();
    let mut app = setup(root, game, false, Some(simulation.snapshot()), None)?;
    app.init_resource::<draw::DrawMetrics>();
    let (width, height) = (1920, 1080);
    prepare_offscreen_at(&mut app, init + Duration::from_secs(90), width, height)?;
    wait_for_frame(&app)?;
    let startup = init.elapsed();
    let adapter = app
        .sub_app(RenderApp)
        .world()
        .get_resource::<RenderAdapterInfo>()
        .map(|info| {
            json!({
                "name":info.name, "driver":info.driver, "driver_info":info.driver_info,
                "backend":format!("{:?}",info.backend),
            })
        });
    let mut frames = Vec::with_capacity(samples as usize);
    let mut controls = blake3::Hasher::new();
    let mut position_hash = blake3::Hasher::new();
    let inputs = replay
        .steps
        .iter()
        .flat_map(|s| std::iter::repeat_n(&s.input, s.ticks as usize))
        .take(total as usize);
    let mut warmup_time = Duration::ZERO;
    for (i, input) in inputs.enumerate() {
        let start = Instant::now();
        let sight = sim::frame_metrics::measure(|| simulation.step(input));
        simulation.take_audio();
        app.world_mut().resource_mut::<View>().snapshot = simulation.snapshot();
        let update = start.elapsed();
        app.update();
        let submitted = start.elapsed();
        // Do not overlap the next simulated tick with this submission. The
        // poll interval measures residual wait, not total GPU execution time.
        wait_for_frame(&app)?;
        let frame = start.elapsed();
        let state = simulation.observe();
        if !state.fault.is_empty()
            || (state.phase != "playing" && !(state.phase == "won" && i + 1 == total as usize))
        {
            return Err(format!(
                "profiling interrupted at tick {} ({}) {}",
                state.tick, state.phase, state.fault
            )
            .into());
        }
        for value in state.player.pos {
            position_hash.update(&value.to_le_bytes());
        }
        controls.update(&serde_json::to_vec(input)?);
        if i < warmup as usize {
            warmup_time += frame;
        } else {
            frames.push(ProjectFrame {
                tick: state.tick,
                total: frame,
                simulation: update,
                perception: sight,
                bevy: submitted - update,
                wait: frame - submitted,
                draw: *app.world().resource::<draw::DrawMetrics>(),
            });
        }
    }
    let end = &app.world().resource::<View>().snapshot;
    frames.sort_unstable_by_key(|s| (s.total, s.tick));
    let elapsed: Duration = frames.iter().map(|s| s.total).sum();
    let n = frames.len();
    let p95 = (n * 95).div_ceil(100) - 1;
    let component_p95 = |component: fn(&ProjectFrame) -> Duration| {
        let mut values: Vec<_> = frames.iter().map(component).collect();
        micros(*values.select_nth_unstable(p95).1)
    };
    let slowest: Vec<_> = frames
        .iter()
        .rev()
        .take(5)
        .map(ProjectFrame::breakdown)
        .collect();
    Ok(json!({
        "scope":"Offscreen project replay, one fixed tick per frame, snapshot, Bevy update and GPU completion. No presentation, PNG readback or audio device.",
        "size":[width,height], "profile":if cfg!(debug_assertions) {"debug"} else {"release"},
        "adapter":adapter, "revision":revision, "actors":actors, "infected":infected,
        "interactive":interact, "tick":end.tick, "phase":end.phase,
        "warmup_frames":warmup, "frames":n, "simulation_hz":sim::HZ,
        "startup_ms":startup.as_secs_f64()*1000., "warmup_ms":warmup_time.as_secs_f64()*1000.,
        "elapsed_ms":elapsed.as_secs_f64()*1000., "fps":n as f64/elapsed.as_secs_f64(),
        "controls_hash":controls.finalize().to_hex().to_string(),
        "path_hash":position_hash.finalize().to_hex().to_string(),
        "p50_frame_us":micros(frames[(n-1)/2].total), "p95_frame_us":micros(frames[p95].total),
        "max_frame_us":micros(frames[n-1].total),
        "p95_simulation_snapshot_us":component_p95(|s|s.simulation),
        "p95_perception_us":survival.then(||component_p95(|s|s.perception)),
        "p95_bevy_update_us":component_p95(|s|s.bevy),
        "p95_draw_sync_us":component_p95(|s|s.draw.duration),
        "p95_gpu_wait_us":component_p95(|s|s.wait),
        "timing_notes":"Frame = simulation_snapshot + bevy_update + gpu_wait. Perception is within simulation. Draw sync is within Bevy update. Wait is the remaining device poll, not total GPU time.",
        "p95_frame_breakdown":frames[p95].breakdown(), "slowest_frames":slowest,
        "frames_over_60hz":frames.iter().filter(|s| s.total.as_secs_f64()>1./60.).count()
    }))
}
