use crate::{CaptureStatus, Frame, Observation};
use bevy::{
    app::PluginsState,
    camera::RenderTarget,
    input::{InputPlugin, InputSystems},
    prelude::*,
    render::{
        RenderApp,
        pipelined_rendering::PipelinedRenderingPlugin,
        render_resource::{PipelineCache, PollType, TextureFormat},
        renderer::{RenderAdapterInfo, RenderDevice},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    state::app::StatesPlugin,
    time::{TimeReceiver, TimeUpdateStrategy},
    ui::IsDefaultUiCamera,
    window::ExitCondition,
    winit::WinitPlugin,
};
use std::{
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const CAPTURE_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Resource, Default)]
struct ReplayInput(Vec<(KeyCode, bool)>);

struct Target {
    image: Handle<Image>,
    size: UVec2,
}

pub struct Runner {
    app: App,
    target: Option<Target>,
    size: UVec2,
    pub(crate) initial_load_ms: u128,
}

impl Runner {
    pub fn new(game: impl Plugin, size: UVec2, capture: bool) -> Self {
        let started = Instant::now();
        let mut app = App::new();
        if capture {
            app.add_plugins(
                DefaultPlugins
                    .set(WindowPlugin {
                        primary_window: None,
                        exit_condition: ExitCondition::DontExit,
                        ..default()
                    })
                    .disable::<WinitPlugin>()
                    .disable::<PipelinedRenderingPlugin>(),
            );
        } else {
            app.add_plugins((MinimalPlugins, InputPlugin, StatesPlugin));
        }
        app.add_plugins(game)
            .init_resource::<ReplayInput>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
            .add_systems(PreUpdate, inject_input.after(InputSystems));
        while app.plugins_state() == PluginsState::Adding {
            bevy::tasks::tick_global_task_pools_on_main_thread();
            thread::sleep(Duration::from_millis(1));
        }
        app.finish();
        app.cleanup();
        // Replay owns the clock, including when the renderer advances at a paused tick.
        app.world_mut().remove_resource::<TimeReceiver>();
        let target = capture.then(|| {
            let image =
                app.world_mut()
                    .resource_mut::<Assets<Image>>()
                    .add(Image::new_target_texture(
                        size.x,
                        size.y,
                        TextureFormat::Rgba8UnormSrgb,
                        None,
                    ));
            app.world_mut().spawn((
                Camera2d,
                IsDefaultUiCamera,
                RenderTarget::Image(image.clone().into()),
            ));
            Target { image, size }
        });
        app.update();
        Self {
            app,
            target,
            size,
            initial_load_ms: started.elapsed().as_millis(),
        }
    }

    /// Access game-specific observations from the same World used by the replay.
    pub fn world(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub(crate) fn capture_enabled(&self) -> bool {
        self.target.is_some()
    }

    pub(crate) fn reset(&mut self, reset: impl FnOnce(&mut World)) {
        self.world()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        self.world().resource_mut::<ReplayInput>().0.clear();
        self.pause();
        reset(self.world());
        self.app.update();
    }

    pub fn step(&mut self, hz: u32, inputs: impl Iterator<Item = (KeyCode, bool)>) {
        let step = Duration::from_secs_f64(1.0 / f64::from(hz));
        *self.world().resource_mut::<TimeUpdateStrategy>() =
            TimeUpdateStrategy::ManualDuration(step);
        self.world().resource_mut::<ReplayInput>().0.extend(inputs);
        self.app.update();
    }

    pub fn wait_for_render(&self) -> Result<(), String> {
        let renderer = self
            .app
            .get_sub_app(RenderApp)
            .ok_or("rendering is disabled")?;
        renderer
            .world()
            .resource::<RenderDevice>()
            .poll(PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub fn render_adapter(&self) -> Option<&RenderAdapterInfo> {
        self.app.get_sub_app(RenderApp)?.world().get_resource()
    }

    fn pause(&mut self) {
        *self.world().resource_mut::<TimeUpdateStrategy>() =
            TimeUpdateStrategy::ManualDuration(Duration::ZERO);
    }

    pub fn capture(
        &mut self,
        output: &Path,
        name: &str,
        observation: &Observation,
        observe: &impl Fn(&mut World) -> Observation,
    ) -> Frame {
        let mut frame = Frame {
            status: CaptureStatus::NotRequested,
            camera: "game-camera",
            width: self.size.x,
            height: self.size.y,
            requested_tick: observation.tick,
            observed_tick: None,
            file: None,
            reason: None,
        };
        let Some(target) = &self.target else {
            frame.reason = Some("capture disabled".into());
            return frame;
        };
        let handle = target.image.clone();
        let size = target.size;
        let deadline = Instant::now() + CAPTURE_TIMEOUT;
        self.pause();
        let attempt = (|| {
            // Let newly visible world and UI pipelines compile while the gameplay clock is paused.
            for _ in 0..3 {
                self.app.update();
            }
            while self
                .app
                .sub_app(RenderApp)
                .world()
                .resource::<PipelineCache>()
                .waiting_pipelines()
                .next()
                .is_some()
            {
                if Instant::now() >= deadline {
                    return Err("render pipelines did not become ready".into());
                }
                self.app.update();
                thread::sleep(Duration::from_millis(2));
            }
            let observed = observe(self.world());
            frame.observed_tick = Some(observed.tick);
            if observed.tick != observation.tick || observed.state != observation.state {
                return Err(format!(
                    "scene advanced to {} at tick {}",
                    observed.state, observed.tick
                ));
            }
            let filename = format!("{name}.png");
            let path = output.join(&filename);
            let (sender, receiver) = mpsc::channel();
            let capture = self
                .world()
                .spawn(Screenshot::image(handle))
                .observe(move |event: On<ScreenshotCaptured>| {
                    let saved = event
                        .image
                        .clone()
                        .try_into_dynamic()
                        .map_err(|err| err.to_string())
                        .and_then(|image| {
                            if image.width() != size.x || image.height() != size.y {
                                return Err("unexpected frame dimensions".into());
                            }
                            image.into_rgb8().save(&path).map_err(|err| err.to_string())
                        });
                    let _ = sender.send(saved);
                })
                .id();
            loop {
                self.app.update();
                if let Ok(saved) = receiver.try_recv() {
                    return saved.map(|()| filename);
                }
                if Instant::now() >= deadline {
                    let _ = self.world().despawn(capture);
                    return Err("GPU capture timed out".into());
                }
                thread::sleep(Duration::from_millis(2));
            }
        })();
        match attempt {
            Ok(file) => {
                frame.status = CaptureStatus::Saved;
                frame.file = Some(file);
            }
            Err(reason) => {
                frame.status = CaptureStatus::Failed;
                frame.reason = Some(reason);
            }
        }
        frame
    }
}

fn inject_input(mut replay: ResMut<ReplayInput>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    for (key, pressed) in replay.0.drain(..) {
        if pressed {
            keys.press(key);
        } else {
            keys.release(key);
        }
    }
}
