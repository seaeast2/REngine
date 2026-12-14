//! The window and off-screen renderer consume the same immutable gameplay snapshots.
//! A capture advances the replay clock first and never advances it during GPU warm-up.

use crate::{
    model::{Actor, Game, Widget},
    motion,
    sim::{self, Controls, Simulation, Snapshot},
    space::{HEIGHT, WIDTH, game_camera},
};
use bevy::{
    app::PluginsState,
    camera::{RenderTarget, ScalingMode},
    input::{
        keyboard::KeyboardInput,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    },
    prelude::*,
    render::{
        RenderApp,
        pipelined_rendering::PipelinedRenderingPlugin,
        render_resource::{PipelineCache, TextureFormat},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    ui::IsDefaultUiCamera,
    window::{ExitCondition, WindowResolution},
    winit::WinitPlugin,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

mod access;
mod draw;
mod hud;
mod profile;
mod quarter;
mod review;
mod skin;
mod sound;
pub use profile::{profile_frames, profile_project};

#[derive(Resource)]
struct View {
    game: Game,
    snapshot: Snapshot,
    review: Option<review::Review>,
    capture: bool,
    file_notice: Option<(Instant, &'static str, bool)>,
    access: access::Options,
}

impl View {
    fn spatial(&self) -> bool {
        self.game.is_3d()
    }

    fn actors(&self) -> &[Actor] {
        if self.review.is_some() {
            &self.game.actors
        } else {
            &self.snapshot.actors
        }
    }
}

#[derive(Resource)]
struct Session {
    playback: Option<Playback>,
    simulation: Simulation,
    input: Controls,
    remainder: f64,
    editable: bool,
    save: PathBuf,
}

#[derive(Default)]
struct Playback {
    segment: usize,
    offset: u32,
    paused: bool,
}

/// Play evidence through the normal renderer and mixer. This mode cannot
/// overwrite a player save and ignores all live gameplay controls.
pub(crate) fn watch(root: &Path, game: Game) -> Result<(), String> {
    let mut app = setup(root, game, false, None, None)?;
    app.world_mut().resource_mut::<View>().access = default();
    app.world_mut().resource_mut::<Session>().playback = Some(Playback::default());
    if app.run().is_success() {
        Ok(())
    } else {
        Err("AutoPlay viewer exited with an error".into())
    }
}

fn recorded(session: &mut Session, view: &mut View, keys: &ButtonInput<KeyCode>, time: &Time) {
    let Some(p) = &mut session.playback else {
        return;
    };
    let steps = &view.game.replay.steps;
    if keys.just_pressed(KeyCode::KeyR) {
        *p = Playback::default();
        session.simulation = Simulation::new(&view.game);
        session.remainder = 0.;
    }
    if keys.just_pressed(KeyCode::Space) {
        p.paused = !p.paused;
    }
    if keys.just_pressed(KeyCode::ArrowRight) {
        p.paused = true;
        session.remainder = 1.;
    }
    if !p.paused {
        session.remainder += time.delta_secs_f64().min(0.25) * f64::from(sim::HZ);
    }
    while session.remainder >= 1. {
        let Some(step) = steps.get(p.segment) else {
            session.remainder = 0.;
            p.paused = true;
            break;
        };
        session.simulation.step(&step.input);
        p.offset += 1;
        if p.offset >= step.ticks {
            p.offset = 0;
            p.segment += 1;
        }
        session.remainder -= 1.;
    }
    view.snapshot = session.simulation.snapshot();
}

#[derive(Component)]
struct Lens;

fn color(s: &str) -> Color {
    Srgba::hex(s).map(Color::from).unwrap_or(Color::WHITE)
}

pub fn run(
    root: &Path,
    game: Game,
    review: bool,
    capture: Option<(u32, PathBuf)>,
    focus: Option<String>,
) -> Result<(), String> {
    let frame = capture
        .as_ref()
        .map(|c| sim::replay_at(&game, c.0))
        .transpose()?;
    let mut app = setup(root, game, review, frame, focus)?;
    if let Some((_, path)) = capture {
        return readback(app)?
            .save_with_format(path, ::image::ImageFormat::Png)
            .map_err(|e| e.to_string());
    }
    if app.run().is_success() {
        Ok(())
    } else {
        Err("Bevy application exited with an error".into())
    }
}

/// The Live Play child has already replayed and verified the request. Freeze
/// that exact state while the same offscreen pipelines and assets warm up.
pub(crate) fn live_png(root: &Path, game: Game, state: Snapshot) -> crate::Result<Vec<u8>> {
    let app = setup(root, game, false, Some(state), None)?;
    let mut encoded = std::io::Cursor::new(Vec::new());
    readback(app)?.write_to(&mut encoded, ::image::ImageFormat::Png)?;
    Ok(encoded.into_inner())
}

fn setup(
    root: &Path,
    game: Game,
    review: bool,
    capture: Option<Snapshot>,
    focus: Option<String>,
) -> Result<App, String> {
    crate::space::check_bindings(&game)?;
    let mut panel = review.then(|| review::Review::new(&game));
    if let Some(id) = focus {
        panel
            .as_mut()
            .ok_or("--focus requires review mode")?
            .focus_id(&game, &id)?;
    }
    let mut app = App::new();
    let headless = capture.is_some();
    let plugins = DefaultPlugins.set(AssetPlugin {
        file_path: root
            .canonicalize()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .into_owned(),
        ..default()
    });
    let snapshot = if let Some(state) = capture {
        app.add_plugins(
            plugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<PipelinedRenderingPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        );
        state
    } else {
        let simulation = Simulation::new(&game);
        let state = simulation.snapshot();
        app.add_plugins(plugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: if review {
                    format!("REngine Editor   /   {}", game.title)
                } else {
                    game.title.clone()
                },
                resolution: WindowResolution::new(WIDTH, HEIGHT),
                // Demo HUD hit targets are authored against a fixed 16:9 world.
                resizable: game.mechanic.is_empty() || review,
                ..default()
            }),
            ..default()
        }))
        .insert_resource(Session {
            playback: None,
            simulation,
            input: default(),
            remainder: 0.0,
            editable: review,
            save: root.join("save.json"),
        })
        .add_systems(
            Update,
            (review::navigate, play, sound::play).chain().before(camera),
        );
        state
    };
    app.insert_resource(ClearColor(color(&game.background)))
        .insert_resource(View {
            game,
            snapshot,
            review: panel,
            capture: headless,
            file_notice: None,
            access: if headless {
                default()
            } else {
                access::Options::load(root)
            },
        })
        .init_resource::<skin::Skins>()
        .add_systems(Startup, (draw::setup, hud::setup).chain())
        .add_systems(
            Update,
            (
                camera,
                draw::refresh,
                skin::drive,
                hud::refresh,
                review::outline,
            )
                .chain(),
        );
    Ok(app)
}

fn camera(view: Res<View>, mut lens: Single<(&mut Transform, &mut Projection), With<Lens>>) {
    let (pose, projection) = &mut *lens;
    **pose = if let Some(panel) = &view.review {
        panel.camera(view.spatial())
    } else {
        game_camera(&view.game, &view.snapshot)
    };
    if let Projection::Orthographic(p) = &mut **projection {
        p.scale = if let Some(r) = &view.review {
            r.zoom
        } else if view.game.mechanic == "survival" {
            crate::space::quarter_height(&view.snapshot) / view.game.view_height
        } else {
            1.
        };
    }
}

/// Buffer one-shot events until a fixed timestep consumes them, including sub-tick frames.
fn play(
    mut view: ResMut<View>,
    mut session: ResMut<Session>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Single<&Window>,
    time: Res<Time>,
    ui: Res<hud::Widgets>,
    mut exit: MessageWriter<AppExit>,
    mut toggles: Local<access::Toggles>,
) {
    if view.review.is_some() || !window.focused || keys.just_pressed(KeyCode::F1) {
        *toggles = default();
        return;
    }
    let survival = view.game.mechanic == "survival";
    if session.playback.is_none() && (view.access.opened() || keys.just_pressed(KeyCode::F3)) {
        let click = buttons
            .just_pressed(MouseButton::Left)
            .then(|| ui.hit(&view, &window))
            .flatten()
            .map(|w| w.action.as_str());
        view.access.handle(&keys, click, survival, &session.save);
        session.input = default();
        session.remainder = 0.;
        *toggles = default();
        return;
    }
    if keys.just_pressed(KeyCode::Escape)
        && (!survival || session.playback.is_some() || view.snapshot.phase != "playing")
    {
        exit.write(AppExit::Success);
        return;
    }
    if session.playback.is_some() {
        recorded(&mut session, &mut view, &keys, &time);
        return;
    }
    // A restore request takes precedence if both keys arrived together. Slot
    // feedback belongs to the local window, never to the simulated world.
    if keys.just_pressed(KeyCode::F9) {
        let session = &mut *session;
        let notice = match crate::saves::restore(&session.save, &mut session.simulation) {
            Ok(source) => {
                session.input = default();
                session.remainder = 0.;
                *toggles = default();
                view.access.clear_caption();
                view.snapshot = session.simulation.snapshot();
                let text = match source {
                    crate::saves::Restored::Primary => "F9   ·   저장한 게임을 불러왔습니다",
                    crate::saves::Restored::Backup => {
                        "F9   ·   기본 파일을 읽을 수 없어 이전 백업을 불러왔습니다"
                    }
                };
                (Instant::now(), text, false)
            }
            Err(e) => {
                warn!("Load failed: {e}");
                (
                    Instant::now(),
                    "F9   ·   유효한 저장이나 백업이 없어 현재 플레이를 유지합니다",
                    true,
                )
            }
        };
        view.file_notice = Some(notice);
        return;
    }
    if keys.just_pressed(KeyCode::F5) {
        view.file_notice = Some(
            match crate::saves::store(&session.save, &view.game, &session.simulation) {
                Ok(()) => (Instant::now(), "F5   ·   저장을 완료했습니다", false),
                Err(e) => {
                    warn!("Save failed: {e}");
                    (
                        Instant::now(),
                        "F5   ·   저장 실패. 폴더 권한과 디스크 여유 공간을 확인하세요",
                        true,
                    )
                }
            },
        );
    }

    let session = &mut *session;
    let keys = view.access.keys(&keys);
    let axis =
        |positive, negative| (keys.pressed(positive) as i32 - keys.pressed(negative) as i32) as f32;
    use KeyCode::*;
    let mut edge = std::mem::take(&mut session.input);
    let mut movement = Controls {
        x: axis(KeyD, KeyA),
        y: axis(KeyW, KeyS),
        ..default()
    };
    if survival {
        quarter::Input {
            keys: &keys,
            buttons: &buttons,
            window: &window,
            moved: motion.delta != Vec2::ZERO,
            wheel: scroll.delta.y,
            ui: &ui,
        }
        .update(&view, &mut edge, &mut movement, &mut toggles);
    } else {
        edge.start |= keys.just_pressed(Enter);
        edge.jump |= keys.just_pressed(Space);
        edge.dash |= keys.just_pressed(ShiftLeft) || keys.just_pressed(KeyK);
        edge.fire |= keys.just_pressed(KeyJ);
        edge.interact |= keys.just_pressed(KeyE);
        edge.retry |= keys.just_pressed(KeyR)
            || (keys.just_pressed(Enter) && matches!(view.snapshot.phase.as_str(), "won" | "lost"));
        if buttons.just_pressed(MouseButton::Left)
            && let Some(w) = ui.hit(&view, &window)
        {
            // Let the same rule dispatcher handle UI clicks and recorded button inputs.
            edge.button.clone_from(&w.action);
        } else if buttons.just_pressed(MouseButton::Left) {
            edge.fire = true;
        }
        if view.spatial() && buttons.pressed(MouseButton::Right) {
            edge.turn += motion.delta.x * 0.16;
            edge.look -= motion.delta.y * 0.16;
        }
        movement.y = (movement.y + axis(ArrowUp, ArrowDown)).clamp(-1., 1.);
        if view.spatial() {
            movement.turn = (axis(ArrowRight, ArrowLeft) + axis(KeyC, KeyQ)).clamp(-1., 1.) * 2.;
            movement.look = axis(PageUp, PageDown) * 1.5;
        } else {
            movement.x = (movement.x + axis(ArrowRight, ArrowLeft)).clamp(-1., 1.);
        }
    }
    session.remainder += time.delta_secs_f64().min(0.25) * f64::from(sim::HZ);
    if session.remainder < 1. {
        session.input = edge;
        return;
    }
    edge.x = movement.x;
    edge.y = movement.y;
    edge.turn += movement.turn;
    edge.look += movement.look;
    session.simulation.step(&edge);
    session.remainder -= 1.;
    while session.remainder >= 1. {
        session.simulation.step(&movement);
        session.remainder -= 1.;
    }
    view.snapshot = session.simulation.snapshot();
}

/// Render to a GPU image without creating a window. Wait for dependent assets and newly
/// specialized pipelines before requesting readback, including GLB scene dependencies.
fn prepare_offscreen(app: &mut App, deadline: Instant) -> Result<Handle<Image>, String> {
    prepare_offscreen_at(app, deadline, WIDTH, HEIGHT)
}

fn prepare_offscreen_at(
    app: &mut App,
    deadline: Instant,
    width: u32,
    height: u32,
) -> Result<Handle<Image>, String> {
    while app.plugins_state() == PluginsState::Adding {
        if Instant::now() >= deadline {
            return Err("renderer initialization timed out".into());
        }
        bevy::tasks::tick_global_task_pools_on_main_thread();
        thread::sleep(Duration::from_millis(1));
    }
    app.finish();
    app.cleanup();
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            width,
            height,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    app.insert_resource(draw::Offscreen(image.clone()));
    let mut stable = 0;
    while stable < 5 {
        app.update();
        let world = app.world();
        let ready = world
            .resource::<draw::Graphics>()
            .ready(world.resource::<AssetServer>())?;
        let rendering = app.sub_app(RenderApp).world().resource::<PipelineCache>();
        stable = if ready && rendering.waiting_pipelines().next().is_none() {
            stable + 1
        } else {
            0
        };
        if Instant::now() >= deadline {
            return Err("asset or GPU pipeline warm-up timed out".into());
        }
        thread::sleep(Duration::from_millis(2));
    }
    let pending = &app.world().resource::<skin::Skins>().pending;
    if !pending.is_empty() {
        return Err(format!(
            "GLB skin did not bind to the selected scene for {pending:?}"
        ));
    }
    Ok(image)
}

fn readback(mut app: App) -> Result<::image::RgbImage, String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let image = prepare_offscreen(&mut app, deadline)?;
    let (tx, rx) = mpsc::channel();
    app.world_mut().spawn(Screenshot::image(image)).observe(
        move |event: On<ScreenshotCaptured>| {
            let result = event
                .image
                .clone()
                .try_into_dynamic()
                .map_err(|e| e.to_string())
                .and_then(|frame| {
                    if frame.width() != WIDTH || frame.height() != HEIGHT {
                        return Err("unexpected capture dimensions".into());
                    }
                    Ok(frame.into_rgb8())
                });
            let _ = tx.send(result);
        },
    );
    loop {
        app.update();
        if let Ok(result) = rx.try_recv() {
            return result;
        }
        if Instant::now() >= deadline {
            return Err("GPU screenshot timed out".into());
        }
        thread::sleep(Duration::from_millis(2));
    }
}
