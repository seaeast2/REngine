//! Desktop entry point. Files supply project data only. The executable and
//! command vocabulary are fixed, and no shell parses a dropped path.
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{FileDragAndDrop, WindowResolution},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use work::{Job, Project};

pub mod arcade;
mod archive;
mod art;
mod autoplay;
mod manager;
mod ui;
mod work;

#[derive(Copy, Clone, PartialEq, Eq)]
enum Action {
    Create,
    Play,
    Review,
    AutoPlay,
    Test,
    Build,
    List { offset: usize, supported: bool },
    Import { offset: usize, limit: usize },
}
impl Action {
    fn command(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Play => "play",
            Self::Review => "review",
            Self::AutoPlay => "autoplay",
            Self::Test => "test",
            Self::Build => "build",
            Self::List { .. } | Self::Import { .. } => "unity",
        }
    }
}

#[derive(Resource, Default)]
struct Studio {
    ai: manager::Manager,
    project: Option<Project>,
    report: Option<autoplay::Report>,
    archive: Option<archive::Archive>,
    job: Option<Job>,
    hovering: bool,
    korean: bool,
    note: Vec<String>,
    warning: bool,
    page: usize,
    cursor: Option<Vec2>,
}

impl Studio {
    fn tr<'a>(&self, ko: &'a str, en: &'a str) -> &'a str {
        if self.korean { ko } else { en }
    }

    fn status(&mut self, note: String, warning: bool) {
        self.page = 0;
        self.warning = warning;
        self.note.clear();
        for line in note.lines() {
            let mut text = String::new();
            let mut units = 0;
            for c in line.chars() {
                units += if c.is_ascii() { 1 } else { 2 };
                if units > 81 {
                    self.note.push(std::mem::take(&mut text));
                    units = if c.is_ascii() { 1 } else { 2 };
                }
                text.push(c);
            }
            if !text.is_empty() {
                self.note.push(text);
            }
        }
    }

    fn open(&mut self, root: PathBuf) -> Result<(), String> {
        let project = Project::open(root)?;
        self.report = None;
        self.status(project.root.display().to_string(), false);
        self.project = Some(project);
        self.include_unmet();
        Ok(())
    }

    fn include_unmet(&mut self) {
        if let Some(project) = &self.project
            && !project.unmet.is_empty()
        {
            let title = self.tr("기획서에서 미구현된 내용", "Unmet design items");
            let note = format!(
                "{title} ({})   {}\n{}",
                project.unmet.len(),
                project.unmet.join("  /  "),
                self.note.join("\n")
            );
            self.status(note, true);
        }
    }

    fn drop_path(&mut self, path: PathBuf) -> Result<(), String> {
        self.archive = None;
        self.report = None;
        if let Some(root) = work::project_directory(&path) {
            return self.open(root);
        }
        if archive::accepts(&path) {
            return self.inspect_archive(path);
        }
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            || !path.is_file()
        {
            return Err(self
                .tr(
                    "Markdown, 프로젝트 폴더, game.json, .unitypackage 또는 .zip을 놓아 주세요.",
                    "Drop Markdown, a project folder, game.json, .unitypackage or .zip.",
                )
                .to_string());
        }
        let job = Job::start(Action::Create, path)?;
        self.project = None;
        self.job = Some(job);
        Ok(())
    }

    fn invoke(&mut self, action: Action) -> Result<(), String> {
        if self.job.is_none()
            && let Some(p) = &self.project
        {
            self.job = Some(Job::start(action, p.root.clone())?);
            if matches!(action, Action::AutoPlay | Action::Review) {
                self.report = None;
            }
        }
        Ok(())
    }

    fn poll(&mut self) -> Result<(), String> {
        if !self.job.as_ref().is_some_and(|j| j.task.is_finished()) {
            return Ok(());
        }
        let Some(job) = self.job.take() else {
            return Ok(());
        };
        let report = job
            .task
            .join()
            .map_err(|_| "Editor worker stopped".to_string())?;
        if matches!(job.action, Action::List { .. } | Action::Import { .. }) {
            return self.archive_result(job.action, job.root, report);
        }
        if let Ok(project) = Project::open(job.root.clone()) {
            self.project = Some(project);
        }
        let report = report.map_err(|e| format!("{e}\n{}", job.root.display()))?;
        if job.action == Action::AutoPlay {
            let (summary, warning) = autoplay::summary(&report, self.korean);
            let saved = autoplay::Report::verified(&job.root, &report)
                .map_err(|e| format!("{summary}\n{e}"))?;
            self.report = Some(saved);
            self.status(summary, warning);
            return Ok(());
        }
        let result = &report["result"];
        let status = match job.action {
            Action::List { .. } | Action::Import { .. } | Action::AutoPlay => unreachable!(),
            Action::Create | Action::Build => {
                if job.action == Action::Create {
                    let mut project = Project::open(job.root)?;
                    project.unmet = work::unmet_items(&report);
                    self.project = Some(project);
                }
                let package = if job.action == Action::Create {
                    &report["package"]
                } else {
                    result
                };
                let executable = package["executable"]
                    .as_str()
                    .ok_or("Missing package path")?;
                let outcome = self.tr("패키지 재생 검증 통과", "Package replay passed");
                format!("{outcome}   /   {executable}")
            }
            Action::Test => format!(
                "{}   /   {}   /   tick {}",
                self.tr("입력 재생 통과", "Replay passed"),
                result["phase"].as_str().unwrap_or(""),
                result["tick"]
            ),
            Action::Play => self.tr("플레이 종료", "Game closed").to_string(),
            Action::Review => self
                .tr(
                    "편집기 종료 · 프로젝트 갱신",
                    "Review closed. Project refreshed.",
                )
                .to_string(),
        };
        if report["evidence"]["capture_status"] == "failed" {
            let cause = report["evidence"]["capture_error"]
                .as_str()
                .unwrap_or("GPU frame unavailable");
            let warning = self.tr("화면 캡처 실패", "Frame capture failed");
            self.status(format!("{warning}   /   {cause}\n{status}"), true);
        } else if report["status"] == "partial" && work::unmet_items(&report).is_empty() {
            let warning = self.tr("일부 작업만 완료됨", "Partial completion");
            self.status(format!("{warning}   /   {status}"), true);
        } else {
            self.status(status, false);
        }
        self.include_unmet();
        Ok(())
    }
}

fn input(
    mut studio: ResMut<Studio>,
    window: Single<&Window>,
    mut files: MessageReader<FileDragAndDrop>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
) {
    let was_busy = studio.job.is_some();
    if let Err(e) = studio.poll() {
        studio.status(e, true);
    }
    studio.cursor = window.cursor_position();
    let mut dropped = Vec::new();
    for event in files.read() {
        match event {
            FileDragAndDrop::HoveredFile { .. } => studio.hovering = true,
            FileDragAndDrop::HoveredFileCanceled { .. } => studio.hovering = false,
            FileDragAndDrop::DroppedFile { path_buf, .. } => {
                studio.hovering = false;
                dropped.push(path_buf.clone());
            }
        }
    }
    let clicked = buttons.just_pressed(MouseButton::Left);
    if studio.ai.open {
        if let Err(error) = studio.ai_input(&keys, clicked, dropped) {
            studio.status(error, true);
        }
        return;
    }
    // Do not use a click on a disabled control or the previous screen as
    // confirmation for a newly loaded package.
    if was_busy || studio.job.is_some() {
        return;
    }
    if dropped.len() > 1 {
        let msg = studio.tr(
            "한 번에 파일이나 폴더 하나만 놓아 주세요.",
            "Drop just one document or project at a time.",
        );
        studio.status(msg.to_string(), true);
        return;
    }
    if let Some(path) = dropped.pop() {
        if let Err(e) = studio.drop_path(path) {
            studio.status(e, true);
        }
        return;
    }
    if keys.just_pressed(KeyCode::Tab) || clicked && studio.cursor.is_some_and(|p| p.y > 572.) {
        studio.page = (studio.page + 1) % studio.note.len().div_ceil(2).max(1);
    }
    if studio.archive.is_some() {
        if let Err(e) = studio.archive_input(&keys, clicked) {
            studio.status(e, true);
        }
        return;
    }
    if keys.just_pressed(KeyCode::F2) || clicked && ui::ai::over_entry(&studio) {
        studio.ai_open();
        return;
    }
    if keys.just_pressed(KeyCode::F10) || clicked && ui::over_button(&studio, 5) {
        if let Some(report) = &studio.report
            && let Err(error) = report.open()
        {
            studio.status(error, true);
        }
        return;
    }
    for (i, (action, key)) in [
        (Action::Play, KeyCode::F5),
        (Action::Review, KeyCode::F6),
        (Action::AutoPlay, KeyCode::F7),
        (Action::Build, KeyCode::F8),
        (Action::Test, KeyCode::F9),
    ]
    .into_iter()
    .enumerate()
    {
        if keys.just_pressed(key) || clicked && ui::over_button(&studio, i) {
            if let Err(e) = studio.invoke(action) {
                studio.status(e, true);
            }
            break;
        }
    }
}

pub fn run() -> crate::Result<()> {
    let args: Vec<String> = env::args().collect();
    let option = |name: &str| -> crate::Result<Option<PathBuf>> {
        let Some(i) = args.iter().position(|arg| arg == name) else {
            return Ok(None);
        };
        Ok(Some(PathBuf::from(
            args.get(i + 1).ok_or("Missing studio option value")?,
        )))
    };
    let mut studio = Studio {
        korean: Path::new("C:/Windows/Fonts/malgun.ttf").is_file(),
        ..Studio::default()
    };
    if let Some(path) = option("--project")? {
        let root =
            work::project_directory(&path).ok_or("Expected a project folder or game.json")?;
        studio.open(root)?;
    }
    let screenshot = option("--screenshot")?;
    if screenshot.as_ref().is_some_and(|p| p.exists()) {
        return Err("Screenshot path exists".into());
    }
    if let Some(path) = option("--unity")? {
        // Preview only. A screenshot never dispatches an import.
        studio.inspect_archive(path)?;
        if screenshot.is_some() {
            while studio.job.is_some() {
                studio.poll()?;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
    if studio.archive.is_none() && env::var("RENGINE_AI_PANEL").as_deref() == Ok("1") {
        studio.ai_open();
        if screenshot.is_some() && env::var("RENGINE_LIVE_PREVIEW").as_deref() == Ok("1") {
            studio.preview_live()?;
        }
    }
    let mut app = App::new();
    if let Some(path) = screenshot {
        let check: fn(&::image::RgbImage) -> bool =
            if studio.ai.open { ui::ai::ready } else { ready };
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .insert_resource(studio)
        .insert_resource(ClearColor(ui::color("#0D141F")))
        .add_systems(Startup, ui::setup)
        .add_systems(
            Update,
            (
                ui::update,
                ui::library::update,
                ui::ai::update,
                ui::live::update,
            )
                .chain(),
        );
        return capture(app, &path, check);
    }
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                close_when_requested: false,
                primary_window: Some(Window {
                    title: "REngine Editor".into(),
                    resolution: WindowResolution::new(1040, 672).with_scale_factor_override(1.),
                    resizable: false,
                    ..default()
                }),
                ..default()
            })
            .disable::<bevy::audio::AudioPlugin>(),
    )
    .insert_resource(studio)
    .insert_resource(ClearColor(ui::color("#0D141F")))
    .add_systems(Startup, ui::setup)
    .add_systems(
        Update,
        (
            input,
            manager::close,
            ui::update,
            ui::library::update,
            ui::ai::update,
            ui::live::update,
        )
            .chain(),
    );
    if app.run() != AppExit::Success {
        return Err("Studio exited with an error".into());
    }
    Ok(())
}

#[derive(Resource)]
struct Offscreen(Handle<Image>);

// Run the same UI systems as the desktop window without depending on the OS
// compositor. The first readback can itself introduce a new GPU pipeline.
fn capture(mut app: App, path: &Path, ready: fn(&::image::RgbImage) -> bool) -> crate::Result<()> {
    use bevy::{
        app::PluginsState,
        render::{
            RenderApp,
            render_resource::{PipelineCache, TextureFormat},
        },
    };
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    let deadline = Instant::now() + Duration::from_secs(90);
    while app.plugins_state() == PluginsState::Adding {
        if Instant::now() >= deadline {
            return Err("Studio renderer initialization timed out".into());
        }
        bevy::tasks::tick_global_task_pools_on_main_thread();
        thread::sleep(Duration::from_millis(1));
    }
    app.finish();
    app.cleanup();
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            1040,
            672,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    app.insert_resource(Offscreen(target.clone()));
    let (tx, rx) = mpsc::channel::<Image>();
    let mut pending = false;
    let mut stable = 0;
    let mut rejected = 0;
    while Instant::now() < deadline {
        app.update();
        if let Ok(image) = rx.try_recv() {
            let frame = image
                .try_into_dynamic()
                .map_err(|e| e.to_string())?
                .into_rgb8();
            if ready(&frame) {
                frame.write_to(&mut fs::File::create_new(path)?, ::image::ImageFormat::Png)?;
                return Ok(());
            }
            rejected += 1;
            pending = false;
            stable = 0;
        }
        let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
        stable = if cache.waiting_pipelines().next().is_none() {
            stable + 1
        } else {
            0
        };
        if !pending && stable >= 5 {
            let sender = tx.clone();
            app.world_mut()
                .spawn(Screenshot::image(target.clone()))
                .observe(move |shot: On<ScreenshotCaptured>| {
                    let _ = sender.send(shot.image.clone());
                });
            pending = true;
        }
        thread::sleep(Duration::from_millis(3));
    }
    Err(
        format!("Studio UI did not finish rendering before timeout ({rejected} incomplete frames)")
            .into(),
    )
}

fn ready(frame: &::image::RgbImage) -> bool {
    if frame.dimensions() != (1040, 672) {
        return false;
    }
    // A clear color or the hero texture alone does not prove glyphs were
    // rendered. Check separate regions for the title and the illustrated sky.
    let mut title = 0;
    let mut banner = 0;
    for (x, y, p) in frame.enumerate_pixels() {
        let [r, g, b] = p.0;
        if (70..510).contains(&x) && (140..205).contains(&y) && r > 150 && g > 150 && b > 150 {
            title += 1;
        }
        if (660..940).contains(&x) && (96..258).contains(&y) && r > 180 && g > 135 && b < 205 {
            banner += 1;
        }
    }
    title > 80 && banner > 100
}

#[cfg(test)]
mod tests {
    use super::ready;
    use ::image::{Rgb, RgbImage};

    #[test]
    fn reject_blank_and_texture_only_readbacks() {
        let mut frame = RgbImage::new(1040, 672);
        assert!(!ready(&frame));
        for y in 151..168 {
            for x in 730..760 {
                frame.put_pixel(x, y, Rgb([250, 220, 148]));
            }
        }
        assert!(!ready(&frame));
        for y in 160..170 {
            for x in 90..105 {
                frame.put_pixel(x, y, Rgb([248, 248, 248]));
            }
        }
        assert!(ready(&frame));
    }
}
