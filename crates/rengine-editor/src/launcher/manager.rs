//! The panel stages documents and settings. Only its Run action starts a worker.
use super::{Project, Studio, autoplay::Report, ui, work};
use crate::{
    autopilot,
    provider::{Mode, Provider, Settings},
};
use bevy::{prelude::*, window::WindowCloseRequested};
use serde_json::Value;
use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Control {
    Back,
    Live,
    Observe(Mode),
    Assign(usize, Provider),
    Adjust(usize, bool),
    Apply,
    Clear,
    Reload,
    Save,
    History,
    Run,
}

struct Worker {
    root: PathBuf,
    handle: thread::JoinHandle<Result<Value, String>>,
    previous: String,
    active: Option<String>,
    started: Instant,
    next_poll: Instant,
    requested: bool,
    sent: bool,
}

#[derive(Default)]
pub(super) struct Manager {
    pub open: bool,
    pub preview: bool,
    pub settings: Settings,
    pub installed: [bool; 2],
    pub design: Option<PathBuf>,
    pub dirty: bool,
    pub progress: Value,
    worker: Option<Worker>,
    closing: bool,
}

impl Manager {
    pub fn role(&self, i: usize) -> Provider {
        [
            self.settings.create,
            self.settings.test,
            self.settings.repair,
            self.settings.verify,
        ][i]
    }

    fn assign(&mut self, i: usize, p: Provider) {
        let s = &mut self.settings;
        match i {
            0 => s.create = p,
            1 => s.test = p,
            2 => s.repair = p,
            3 => s.verify = p,
            _ => return,
        }
        self.dirty = true;
    }

    fn adjust(&mut self, i: usize, up: bool, fine: bool, coarse: bool) {
        let s = &mut self.settings;
        let (slot, low, high, step) = match i {
            3 => (&mut s.turns, 1, 60, if coarse { 10 } else { 1 }),
            0 => (&mut s.rounds, 1, 10, 1),
            1 => (&mut s.target, 1, 100, if coarse { 10 } else { 1 }),
            2 => (
                &mut s.runs,
                12,
                10000,
                if fine {
                    1
                } else if coarse {
                    1000
                } else {
                    100
                },
            ),
            _ => return,
        };
        *slot = if up {
            slot.saturating_add(step)
        } else {
            slot.saturating_sub(step)
        }
        .clamp(low, high);
        self.dirty = true;
    }

    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub fn live_root(&self) -> Option<&std::path::Path> {
        self.worker.as_ref().map(|w| w.root.as_path())
    }
    pub fn stopping(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.requested)
    }
    pub fn seconds(&self) -> u64 {
        self.worker
            .as_ref()
            .map_or(0, |w| w.started.elapsed().as_secs())
    }
    fn stop(&mut self) {
        if let Some(w) = &mut self.worker {
            w.requested = true;
            w.next_poll = Instant::now();
        }
    }
    fn detect(&mut self) {
        self.installed = [Provider::Codex.available(), Provider::Claude.available()];
    }
}

fn accepts_status(previous: &str, active: Option<&str>, status: &Value) -> bool {
    status["run_id"]
        .as_str()
        .is_some_and(|id| !id.is_empty() && id != previous && active.is_none_or(|live| live == id))
}

impl Studio {
    // Explicitly requested offscreen inspection only. No worker or AI is started.
    pub(super) fn preview_live(&mut self) -> crate::Result<()> {
        let root = &self
            .project
            .as_ref()
            .ok_or("Live preview needs --project")?
            .root;
        let status = autopilot::status(root)?;
        let mut settings: Settings = serde_json::from_value(status["settings"].clone())?;
        settings.validate()?;
        if !settings.live {
            return Err("Latest run is not Live Play".into());
        }
        if let Some(mode) = status.get("mode") {
            settings.mode = serde_json::from_value(mode.clone())?;
        }
        self.ai.settings = settings;
        self.ai.preview = true;
        self.ai.progress = status;
        self.status(
            self.tr("저장된 Live Play 기록 미리보기", "Saved Live Play preview")
                .into(),
            false,
        );
        Ok(())
    }
    pub(super) fn ai_open(&mut self) {
        self.ai.open = true;
        self.ai.detect();
        match Settings::load() {
            Ok(settings) => {
                self.ai.settings = settings;
                self.ai.dirty = false;
                self.status(self.tr(
                    "자율 실행은 화면의 설정을 사용합니다. 일반 제작은 저장된 설정을 따릅니다.\nF7 AutoPlay는 로컬에서만 실행됩니다. 설정 저장은 AI를 호출하지 않습니다.",
                    "Run uses these choices. Standard creation uses saved settings.\nF7 AutoPlay is local. Saving settings does not start a run."
                ).into(),false);
            }
            Err(e) => self.status(e.to_string(), true),
        }
    }

    fn ai_stage(&mut self, path: PathBuf) -> Result<(), String> {
        if let Some(root) = work::project_directory(&path) {
            self.open(root)?;
            self.ai.design = None;
        } else if path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            self.status(
                format!(
                    "{}\n{}",
                    self.tr(
                        "기획서 선택 완료. 실행하면 문서 옆에 새 프로젝트를 만듭니다.",
                        "Design selected. Run creates a new project beside the document."
                    ),
                    path.display()
                ),
                false,
            );
            self.ai.design = Some(path);
        } else {
            return Err(self
                .tr(
                    "Markdown 기획서 또는 프로젝트 폴더를 놓아 주세요.",
                    "Drop one Markdown design or project folder.",
                )
                .into());
        }
        self.ai.progress = Value::Null;
        self.report = None;
        Ok(())
    }

    fn ai_start(&mut self) -> Result<(), String> {
        if self.ai.busy() || self.job.is_some() {
            return Ok(());
        }
        let settings = self.ai.settings;
        settings.validate().map_err(|e| e.to_string())?;
        let design = self.ai.design.clone();
        let root = if let Some(path) = &design {
            if !path.is_file() {
                return Err(self
                    .tr(
                        "선택한 기획서를 찾을 수 없습니다.",
                        "The design file is no longer available.",
                    )
                    .into());
            }
            work::reserve(path)?
        } else if let Some(project) = &self.project {
            project.root.clone()
        } else {
            return Err(self
                .tr(
                    "먼저 프로젝트 또는 기획서를 선택하세요.",
                    "Select a project or design first.",
                )
                .into());
        };
        let previous = autopilot::status(&root)
            .ok()
            .and_then(|v| v["run_id"].as_str().map(str::to_owned))
            .unwrap_or_default();
        let project = root.clone();
        let handle = thread::Builder::new()
            .name("editor-autopilot".into())
            .spawn(move || {
                autopilot::run(&project, design.as_deref(), settings).map_err(|e| e.to_string())
            })
            .map_err(|e| e.to_string())?;
        self.ai.worker = Some(Worker {
            root,
            handle,
            previous,
            active: None,
            started: Instant::now(),
            next_poll: Instant::now(),
            requested: false,
            sent: false,
        });
        self.ai.progress = Value::Null;
        self.report = None;
        self.status(
            self.tr("자율 실행 준비 중", "Preparing the autonomous run")
                .into(),
            false,
        );
        Ok(())
    }

    fn ai_poll(&mut self) {
        let Some(w) = &mut self.ai.worker else { return };
        if w.handle.is_finished() {
            let Some(w) = self.ai.worker.take() else {
                return;
            };
            let result = w
                .handle
                .join()
                .unwrap_or_else(|_| Err("Autopilot worker stopped".into()));
            let data = match result {
                Ok(data) => data,
                Err(error) => {
                    let snapshot = autopilot::status(&w.root).ok().filter(|v| {
                        accepts_status(&w.previous, w.active.as_deref(), v)
                            && v["status"] == "failed"
                    });
                    let Some(snapshot) = snapshot else {
                        self.status(format!("{error}\n{}", w.root.display()), true);
                        return;
                    };
                    snapshot
                }
            };
            if let Ok(p) = Project::open(w.root.clone()) {
                self.project = Some(p);
                self.ai.design = None;
            }
            let mut note = outcome(&data, self.korean);
            let mut warning = data["status"] != "completed";
            if data["summary_html"].is_string() {
                match Report::pilot(&w.root, &data) {
                    Ok(report) => self.report = Some(report),
                    Err(error) => {
                        warning = true;
                        note.push_str(&format!("\n{error}"));
                    }
                }
            }
            self.ai.progress = data;
            self.status(note, warning);
            return;
        }
        if Instant::now() < w.next_poll {
            return;
        }
        w.next_poll = Instant::now() + Duration::from_millis(350);
        let Ok(update) = autopilot::status(&w.root) else {
            return;
        };
        if !accepts_status(&w.previous, w.active.as_deref(), &update) {
            return;
        }
        let id = update["run_id"].as_str().unwrap_or_default();
        w.active = Some(id.to_owned());
        if w.requested && !w.sent && update["status"] == "running" {
            match autopilot::cancel(&w.root, id) {
                Ok(()) => w.sent = true,
                Err(e) => {
                    w.requested = false;
                    self.status(e.to_string(), true);
                    return;
                }
            }
        }
        self.ai.progress = update;
    }

    pub(super) fn ai_input(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        clicked: bool,
        dropped: Vec<PathBuf>,
    ) -> Result<(), String> {
        let running = self.ai.busy();
        self.ai_poll();
        if running && !self.ai.busy() {
            return Ok(());
        }
        if self.ai.busy() {
            if clicked && ui::ai::hit(self) == Some(Control::Run) && !self.ai.stopping() {
                self.ai.stop();
            }
            return Ok(());
        }
        if dropped.len() > 1 {
            return Err(self
                .tr("한 번에 한 항목만 선택하세요.", "Drop one item at a time.")
                .into());
        }
        if let Some(path) = dropped.into_iter().next() {
            return self.ai_stage(path);
        }
        if keys.just_pressed(KeyCode::Tab) || clicked && self.cursor.is_some_and(|p| p.y > 572.) {
            self.page = (self.page + 1) % self.note.len().div_ceil(2).max(1);
            return Ok(());
        }
        let action = if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::F2) {
            Some(Control::Back)
        } else if keys.just_pressed(KeyCode::F10) {
            Some(Control::History)
        } else if clicked {
            ui::ai::hit(self)
        } else {
            None
        };
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        match action {
            Some(Control::Back) => {
                self.ai.open = false;
                if self.ai.design.take().is_some() {
                    self.status(
                        self.tr("기획서 선택을 해제했습니다.", "Design selection cleared.")
                            .into(),
                        false,
                    );
                }
            }
            Some(Control::Assign(i, p)) => self.ai.assign(i, p),
            Some(Control::Adjust(i, up)) => self.ai.adjust(i, up, shift, ctrl),
            Some(Control::Live) => {
                self.ai.settings.live = !self.ai.settings.live;
                self.ai.dirty = true;
            }
            Some(Control::Observe(mode)) => {
                self.ai.settings.mode = mode;
                self.ai.dirty = true;
            }
            Some(Control::Apply) => {
                self.ai.settings.apply = !self.ai.settings.apply;
                self.ai.dirty = true;
            }
            Some(Control::Clear) => {
                self.ai.design = None;
                self.status(
                    self.tr("기획서 선택을 해제했습니다.", "Design selection cleared.")
                        .into(),
                    false,
                );
            }
            Some(Control::Reload) => self.ai_open(),
            Some(Control::Save) => {
                self.ai.settings.validate().map_err(|e| e.to_string())?;
                self.ai.settings.save().map_err(|e| e.to_string())?;
                self.ai.dirty = false;
                self.ai.detect();
                self.status(
                    self.tr(
                        "이 사용자의 로컬 AI 설정을 저장했습니다.",
                        "Saved local AI settings for this user.",
                    )
                    .into(),
                    false,
                );
            }
            Some(Control::History) => {
                if let Some(report) = &self.report {
                    report.open()?;
                }
            }
            Some(Control::Run) => self.ai_start()?,
            None => {}
        }
        Ok(())
    }
}

fn outcome(v: &Value, ko: bool) -> String {
    let tr = |ko_text: &'static str, en: &'static str| if ko { ko_text } else { en };
    let state = match v["status"].as_str() {
        Some("stopped") => tr("실행 중단", "Stopped"),
        Some("completed") => tr("실행 완료", "Completed"),
        _ => tr("실행 실패", "Failed"),
    };
    let round = v["round"].as_u64().unwrap_or_default();
    let applied = v["applied"].as_u64().unwrap_or_default();
    let rate = v["summary"]["rate"]
        .as_f64()
        .map(|n| format!("  /  {n:.1}%"))
        .unwrap_or_default();
    let reason = v["reason"].as_str().unwrap_or_default();
    let report = v["report"].as_str().unwrap_or_default();
    format!(
        "{state}  /  {} {round}  /  {} {applied}{rate}\n{reason}\n{report}",
        tr("라운드", "Round"),
        tr("적용", "Applied")
    )
}

// Do not drop a worker during a provider call or an in-progress revision write.
pub(super) fn close(
    mut studio: ResMut<Studio>,
    mut requests: MessageReader<WindowCloseRequested>,
    mut exit: MessageWriter<AppExit>,
) {
    if requests.read().next().is_some() {
        studio.ai.closing = true;
        studio.ai.stop();
    }
    if studio.ai.closing && !studio.ai.busy() {
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn assignment_and_numeric_limits_are_independent() {
        let mut m = Manager::default();
        assert!(!m.settings.apply);
        for i in 0..4 {
            m.assign(i, Provider::Claude);
            for j in 0..4 {
                assert_eq!(
                    m.role(j),
                    if j <= i {
                        Provider::Claude
                    } else {
                        Provider::Codex
                    }
                );
            }
        }
        for _ in 0..110 {
            for i in 0..3 {
                m.adjust(i, false, false, true);
            }
        }
        assert_eq!(
            (m.settings.rounds, m.settings.target, m.settings.runs),
            (1, 1, 12)
        );
        m.adjust(2, true, true, false);
        assert_eq!(m.settings.runs, 13);
        for _ in 0..110 {
            for i in 0..3 {
                m.adjust(i, true, false, true);
            }
        }
        assert_eq!(
            (m.settings.rounds, m.settings.target, m.settings.runs),
            (10, 100, 10000)
        );
        m.adjust(3, true, false, false);
        assert_eq!(m.settings.turns, 13);
        for _ in 0..7 {
            m.adjust(3, true, false, true);
        }
        assert_eq!(m.settings.turns, 60);
        for _ in 0..7 {
            m.adjust(3, false, false, true);
        }
        assert_eq!(m.settings.turns, 1);
    }

    #[test]
    fn selecting_live_options_never_starts_a_provider() {
        let mut studio = Studio::default();
        studio.ai.open = true;
        let keys = ButtonInput::default();
        for x in [360., 645., 765.] {
            studio.cursor = Some(Vec2::new(x, 40.));
            studio.ai_input(&keys, true, vec![]).unwrap();
        }
        assert!(studio.ai.settings.live);
        assert_eq!(studio.ai.settings.mode, Mode::Vision);
        assert!(!studio.ai.busy() && studio.project.is_none());
        studio.cursor = Some(Vec2::new(360., 40.));
        studio.ai_input(&keys, true, vec![]).unwrap();
        assert!(!studio.ai.settings.live);
        assert!(!studio.ai.busy());
    }

    #[test]
    fn stale_and_unrelated_runs_never_receive_a_cancel() {
        let v = json!({"run_id":"live"});
        assert!(!accepts_status("live", None, &v));
        assert!(!accepts_status("old", Some("other"), &v));
        assert!(accepts_status("old", None, &v));
        assert!(accepts_status("old", Some("live"), &v));
        assert!(!accepts_status("old", None, &Value::Null));
    }

    #[test]
    fn design_drop_only_stages_even_with_a_simultaneous_run_click() {
        let mut studio = Studio::default();
        studio.ai.open = true;
        studio.cursor = Some(Vec2::new(675., 510.));
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/ai-provider-manager.md");
        let keys = ButtonInput::default();
        studio.ai_input(&keys, true, vec![path.clone()]).unwrap();
        assert_eq!(studio.ai.design, Some(path));
        assert!(studio.project.is_none() && studio.job.is_none() && !studio.ai.busy());
        studio.cursor = Some(Vec2::new(870., 380.));
        studio.ai_input(&keys, true, vec![]).unwrap();
        assert!(studio.ai.design.is_none() && !studio.ai.busy());
    }

    #[test]
    fn snapshot_displays_actual_result_and_path() {
        let text = outcome(
            &json!({"status":"stopped","reason":"manual","round":2,"applied":1,"report":"report.json","summary":{"rate":89.9}}),
            false,
        );
        for expected in [
            "Stopped",
            "Round 2",
            "Applied 1",
            "89.9%",
            "manual",
            "report.json",
        ] {
            assert!(text.contains(expected));
        }
    }
}
