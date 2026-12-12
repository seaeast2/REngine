//! Draw the game's recorded observation only, never the desktop. A single
//! decoder worker handles at most one PNG while the launcher remains responsive.
use super::*;
use crate::{launcher::autoplay::local_file, provider::Mode};
use std::{io::Read, path::PathBuf, thread};

#[derive(Clone, PartialEq, Eq)]
struct Shot {
    root: PathBuf,
    run: String,
    path: PathBuf,
    tick: u64,
}

impl Shot {
    fn current(s: &Studio) -> Option<Self> {
        let m = &s.ai;
        if m.settings.mode == Mode::State {
            return None;
        }
        let v = &m.progress;
        let root = m
            .live_root()
            .or_else(|| s.project.as_ref().map(|p| p.root.as_path()))?;
        Some(Self {
            root: root.to_owned(),
            run: v["run_id"].as_str()?.to_owned(),
            path: v["latest_frame"].as_str()?.into(),
            tick: v["tick"].as_u64().unwrap_or_default(),
        })
    }

    fn decode(&self) -> crate::Result<Image> {
        const MAX: u64 = 24 * 1024 * 1024;
        if self.run.len() != 32 || !self.run.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Invalid run id".into());
        }
        let name = self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Missing frame name")?;
        if !name.ends_with(".png")
            || name.len() > 192
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
        {
            return Err("Invalid frame name".into());
        }
        let expected = local_file(&self.root, &["autopilot", &self.run, "frames"], name)?;
        if self.path != expected {
            return Err("Unexpected frame location".into());
        }
        let mut bytes = vec![];
        fs::File::open(expected)?
            .take(MAX + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX {
            return Err("Live frame is too large".into());
        }
        let mut reader = ::image::ImageReader::with_format(
            std::io::Cursor::new(bytes),
            ::image::ImageFormat::Png,
        );
        let mut limits = ::image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        Ok(Image::from_dynamic(reader.decode()?, true, default()))
    }
}

#[derive(Default)]
pub(in crate::launcher) struct Cache {
    current: Option<Shot>,
    pending: Option<(Shot, thread::JoinHandle<Option<Image>>)>,
    failed: bool,
}

#[derive(Component)]
pub(in crate::launcher) struct Monitor;
#[derive(Component)]
pub(in crate::launcher) struct Screen;
#[derive(Component)]
pub(in crate::launcher) struct Gauge;
#[derive(Component)]
pub(in crate::launcher) struct Metric(usize);

pub(super) fn setup(
    commands: &mut Commands,
    font: Option<Handle<Font>>,
    bold: Option<Handle<Font>>,
) {
    let root = commands
        .spawn((
            Monitor,
            GlobalZIndex(21),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(40),
                top: px(83),
                width: px(960),
                height: px(252),
                ..default()
            },
            BackgroundColor(color("#0D141F")),
        ))
        .id();
    for (bounds, tint) in [
        ([0., 0., 448., 252.], "#112231"),
        ([463., 0., 497., 252.], CARD),
        ([486., 146., 450., 7.], "#284356"),
    ] {
        commands.spawn((
            ChildOf(root),
            block(bounds, 7.),
            BackgroundColor(color(tint)),
        ));
    }
    commands.spawn((
        Gauge,
        ChildOf(root),
        block([486., 146., 0., 7.], 3.),
        BackgroundColor(color(SEA)),
    ));
    for (i, (bounds, size, tint)) in [
        ([18., 78., 412., 47.], 24., SEA),
        ([18., 126., 412., 41.], 15., MUTED),
        ([486., 16., 451., 32.], 17., SEA),
        ([486., 59., 450., 40.], 23., TEXT),
        ([486., 103., 450., 36.], 15., TEXT),
        ([486., 165., 450., 30.], 15., TEXT),
        ([486., 197., 450., 39.], 14., MUTED),
    ]
    .into_iter()
    .enumerate()
    {
        let mut node = block(bounds, 0.);
        if i < 2 {
            node.justify_content = JustifyContent::Center;
        }
        let mut style = TextFont::from_font_size(FontSize::Px(size));
        if let Some(face) = if size >= 17. {
            bold.as_ref().or(font.as_ref())
        } else {
            font.as_ref()
        } {
            style = style.with_font(face.clone());
        }
        let box_id = commands.spawn((ChildOf(root), node)).id();
        commands.spawn((
            ChildOf(box_id),
            Metric(i),
            Text::new(""),
            style,
            TextColor(color(tint)),
            TextLayout::justify(if i < 2 {
                Justify::Center
            } else {
                Justify::Left
            }),
        ));
    }
    let mut node = block([0., 0., 448., 252.], 7.);
    node.display = Display::None;
    commands.spawn((Screen, ChildOf(root), node, ImageNode::default()));
}

const CARD: &str = "#152331";

pub(in crate::launcher) fn update(
    s: Res<Studio>,
    mut images: ResMut<Assets<Image>>,
    mut cache: Local<Cache>,
    mut monitor: Single<&mut Node, With<Monitor>>,
    mut screen: Single<(&mut Node, &mut ImageNode), (With<Screen>, Without<Monitor>)>,
    mut gauge: Single<&mut Node, (With<Gauge>, Without<Screen>, Without<Monitor>)>,
    mut labels: Query<(&Metric, &mut Text)>,
) {
    let m = &s.ai;
    let show = m.open && m.settings.live && (m.busy() || m.preview);
    let display = if show { Display::Flex } else { Display::None };
    if monitor.display != display {
        monitor.display = display;
    }
    if !show {
        if cache.current.take().is_some() {
            screen.0.display = Display::None;
            screen.1.image = default();
        }
        return;
    }
    let shot = Shot::current(&s);
    let mut decoded = None;
    if cache
        .pending
        .as_ref()
        .is_some_and(|(_, task)| task.is_finished())
        && let Some((key, worker)) = cache.pending.take()
    {
        let output = worker.join().ok().flatten();
        if Some(&key) == shot.as_ref() {
            decoded = Some(output);
        }
    }
    if cache.current != shot && cache.pending.is_none() {
        screen.0.display = Display::None;
        cache.current = shot.clone();
        cache.failed = false;
        if let Some(key) = shot {
            if m.preview {
                // Offscreen captures need the frame before the first render.
                decoded = Some(key.decode().ok());
            } else {
                let request = key.clone();
                match thread::Builder::new()
                    .name("live-preview".into())
                    .spawn(move || request.decode().ok())
                {
                    Ok(worker) => cache.pending = Some((key, worker)),
                    Err(_) => cache.failed = true,
                }
            }
        }
    }
    if let Some(result) = decoded {
        if let Some(frame) = result {
            let scale = (448. / frame.width() as f32).min(252. / frame.height() as f32);
            let (w, h) = (frame.width() as f32 * scale, frame.height() as f32 * scale);
            screen.1.image = images.add(frame);
            *screen.0 = block([(448. - w) / 2., (252. - h) / 2., w, h], 6.);
        } else {
            screen.0.display = Display::None;
            cache.failed = true;
        }
    }

    let tr = |ko: &'static str, en: &'static str| s.tr(ko, en);
    let v = &m.progress;
    let val = |key: &str| v[key].as_u64().unwrap_or_default();
    let turn = val("turn");
    let turns = v["turns"]
        .as_u64()
        .unwrap_or(m.settings.turns.into())
        .max(1);
    let width = px(450. * turn.min(turns) as f32 / turns as f32);
    if gauge.width != width {
        gauge.width = width;
    }
    let state = m.settings.mode == Mode::State;
    let stage = match v["stage"].as_str() {
        Some("create") => tr("제작", "Creating"),
        Some("repair") => tr("수정", "Repairing"),
        Some("verify") => tr("재검증", "Verifying"),
        Some("test") => tr("테스트", "Testing"),
        Some("apply") => tr("적용", "Applying"),
        Some("done") => tr("기록", "History"),
        _ => tr("플레이", "Playing"),
    };
    for (metric, mut line) in &mut labels {
        let body = match metric.0 {
            0 if state => format!("{}   {}", tr("현재 틱", "Tick"), val("tick")),
            0 if cache.failed => tr("화면을 표시할 수 없습니다", "Frame unavailable").into(),
            0 => tr("게임 화면 준비 중", "Waiting for game frame").into(),
            1 if state => tr(
                "State 모드는 화면을 캡처하지 않습니다.",
                "State mode uses no game frames.",
            )
            .into(),
            1 => tr(
                "게임이 관찰한 프레임만 표시합니다.",
                "Only game frames are displayed.",
            )
            .into(),
            2 => format!(
                "LIVE PLAY     /     {}     /     {}",
                m.settings.mode.label(),
                stage
            ),
            3 => format!(
                "{}    {} / {}       ·       {}  {}",
                tr("행동", "Turn"),
                turn,
                turns,
                tr("틱", "Tick"),
                val("tick")
            ),
            4 => format!(
                "{}   {} / {}      ·      {}   {}",
                tr("라운드", "Round"),
                val("round"),
                m.settings.rounds,
                tr("플레이 담당", "Player"),
                m.settings.test.label()
            ),
            5 => {
                if m.stopping() {
                    tr("중단 요청 처리 중", "Stopping safely").into()
                } else {
                    trim(v["reason"].as_str().unwrap_or_default(), 29)
                }
            }
            _ => {
                let phase = match v["phase"].as_str() {
                    Some("title") => tr("시작 화면", "Title"),
                    Some("playing") => tr("진행 중", "Playing"),
                    Some("won") => tr("승리", "Won"),
                    Some("lost") => tr("패배", "Lost"),
                    _ => tr("준비 중", "Preparing"),
                };
                let elapsed = val("tick") as f64 / f64::from(crate::sim::HZ);
                format!(
                    "{}   {phase}     ·     {}   {elapsed:.2}{}",
                    tr("게임 상태", "Game state"),
                    tr("게임 시간", "Game time"),
                    tr("초", "s")
                )
            }
        };
        if line.0 != body {
            line.0 = body;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_mode_ignores_any_frame_path() {
        let mut studio = Studio::default();
        studio.project = Some(crate::launcher::work::Project {
            root: std::env::temp_dir(),
            title: String::new(),
            stats: String::new(),
            unmet: vec![],
        });
        studio.ai.progress = serde_json::json!({"run_id":"bad","latest_frame":"not-allowed.png"});
        studio.ai.settings.mode = Mode::State;
        assert!(Shot::current(&studio).is_none());
        studio.ai.settings.mode = Mode::Hybrid;
        assert!(Shot::current(&studio).unwrap().decode().is_err());
    }

    #[test]
    fn accepts_only_bounded_png_inside_this_run() {
        let root = std::env::temp_dir().join(format!(
            "rengine-live-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let run = "a".repeat(32);
        let dir = root.join(".rengine/autopilot").join(&run).join("frames");
        fs::create_dir_all(&dir).unwrap();
        let mut shot = Shot {
            root: root.clone(),
            path: dir.join("turn-4.png"),
            run: run.clone(),
            tick: 10,
        };
        ::image::RgbImage::new(32, 18).save(&shot.path).unwrap();
        assert_eq!(shot.decode().unwrap().width(), 32);
        shot.path = root.join("turn-4.png");
        assert!(shot.decode().is_err());
        shot.path = dir.join("turn-4.png");
        shot.run = "..".into();
        assert!(shot.decode().is_err());
        shot.run = run.clone();
        fs::write(&shot.path, b"not an image").unwrap();
        assert!(shot.decode().is_err());
        fs::remove_file(&shot.path).unwrap();
        fs::remove_dir(&dir).unwrap();
        fs::remove_dir(root.join(".rengine/autopilot").join(run)).unwrap();
        fs::remove_dir(root.join(".rengine/autopilot")).unwrap();
        fs::remove_dir(root.join(".rengine")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
