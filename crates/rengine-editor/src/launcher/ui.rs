use super::{Action, Studio, art};
use bevy::{prelude::*, text::FontSize};
use std::fs;
pub(super) mod ai;
pub(super) mod library;
pub(super) mod live;

const SEA: &str = "#80E8C3";
const TEXT: &str = "#EDF6FA";
const MUTED: &str = "#91AABE";
const INK: &str = "#0D2730";
const WARN: &str = "#FFD398";

pub(super) fn color(hex: &str) -> Color {
    Srgba::hex(hex).map(Color::from).unwrap_or(Color::WHITE)
}

#[derive(Component)]
pub(super) enum Slot {
    Prompt,
    Description,
    Title,
    Stats,
    Button(usize),
    Status,
    Detail,
    Page,
}
#[derive(Component)]
pub(super) enum Panel {
    AiEntry,
    Line,
    Button(usize),
    Indicator,
}

type Bounds = [f32; 4];
fn block([x, y, width, height]: Bounds, radius: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(width),
        height: px(height),
        align_items: AlignItems::Center,
        overflow: Overflow::clip(),
        border_radius: BorderRadius::all(px(radius)),
        ..default()
    }
}

fn button(i: usize) -> Bounds {
    [40. + i as f32 * 162., 488., 150., 54.]
}
pub(super) fn over_button(studio: &Studio, i: usize) -> bool {
    let [x, y, w, h] = button(i);
    studio
        .cursor
        .is_some_and(|p| (x..x + w).contains(&p.x) && (y..y + h).contains(&p.y))
}
fn trim(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}...", text.chars().take(max - 3).collect::<String>())
    }
}

pub(super) fn setup(
    mut commands: Commands,
    mut studio: ResMut<Studio>,
    mut fonts: ResMut<Assets<Font>>,
    mut images: ResMut<Assets<Image>>,
    offscreen: Option<Res<super::Offscreen>>,
) {
    let mut camera = commands.spawn((Camera2d, bevy::ui::IsDefaultUiCamera));
    if let Some(target) = offscreen {
        camera.insert(bevy::camera::RenderTarget::Image(target.0.clone().into()));
    }
    let font = fs::read("C:/Windows/Fonts/malgun.ttf")
        .ok()
        .map(Font::from_bytes)
        .map(|font| fonts.add(font));
    studio.korean = font.is_some();
    let bold = fs::read("C:/Windows/Fonts/malgunbd.ttf")
        .ok()
        .map(Font::from_bytes)
        .map(|font| fonts.add(font));
    let tr = |ko: &'static str, en: &'static str| studio.tr(ko, en);

    let mut rect = |bounds: Bounds, tint: &str, round: f32, panel: Option<Panel>| {
        let mut e = commands.spawn((block(bounds, round), BackgroundColor(color(tint))));
        if let Some(kind) = panel {
            e.insert(kind);
        }
    };
    rect([40., 23., 34., 34.], SEA, 9., None);
    rect(ai::ENTRY, "#244D50", 9., Some(Panel::AiEntry));
    rect([40., 79., 960., 244.], "#264354", 14., Some(Panel::Line));
    rect([40., 386., 960., 1.], "#233242", 0., None);
    rect([40., 570., 960., 77.], "#152231", 10., None);
    rect([60., 591., 9., 9.], SEA, 5., Some(Panel::Indicator));
    for i in 0..6 {
        rect(button(i), "#182735", 8., Some(Panel::Button(i)));
    }
    let banner = images.add(art::banner());
    commands.spawn((
        block([42., 81., 956., 240.], 12.),
        ImageNode::new(banner.clone()),
    ));

    let mut label =
        |bounds: Bounds, text: &str, size: f32, tint: &str, center: bool, id: Option<Slot>| {
            let mut style = TextFont::from_font_size(FontSize::Px(size));
            let choice = if size >= 18. {
                bold.as_ref().or(font.as_ref())
            } else {
                font.as_ref()
            };
            if let Some(handle) = choice {
                style = style.with_font(handle.clone());
            }
            let mut area = block(bounds, 0.);
            if center {
                area.justify_content = JustifyContent::Center;
            }
            let parent = commands.spawn(area).id();
            let mut child = commands.spawn((
                Text::new(text),
                style,
                TextColor(color(tint)),
                TextLayout::justify(if center {
                    Justify::Center
                } else {
                    Justify::Left
                }),
                ChildOf(parent),
            ));
            if let Some(slot) = id {
                child.insert(slot);
            }
        };
    label([40., 21., 34., 35.], "R", 23., INK, true, None);
    label(
        [86., 19., 200., 41.],
        "REngine Editor",
        22.,
        TEXT,
        false,
        None,
    );
    label(
        [501., 22., 264., 36.],
        tr(
            "기획   /   제작   /   플레이",
            "DESIGN    /    BUILD    /    PLAY",
        ),
        14.,
        MUTED,
        true,
        None,
    );
    label(
        ai::ENTRY,
        tr("AI 설정 · 자율 실행     F2", "AI settings & run     F2"),
        15.,
        SEA,
        true,
        None,
    );
    label(
        [74., 110., 370., 25.],
        "MARKDOWN     /     UNITYPACKAGE     /     ZIP",
        13.,
        SEA,
        false,
        None,
    );
    label(
        [72., 142., 497., 60.],
        "",
        31.,
        TEXT,
        false,
        Some(Slot::Prompt),
    );
    label(
        [74., 204., 470., 77.],
        "",
        16.,
        "#C2D8E6",
        false,
        Some(Slot::Description),
    );
    label(
        [40., 334., 960., 39.],
        tr(
            "일반 Markdown은 제작 담당 AI로 전송되며 비용이 발생할 수 있습니다.  `rengine` 코드 블록은 로컬에서 처리합니다.",
            "Plain Markdown goes to the selected creation AI and may incur charges. A fenced rengine block runs locally.",
        ),
        15.,
        WARN,
        false,
        None,
    );
    label(
        [40., 397., 370., 27.],
        tr("현재 프로젝트", "CURRENT PROJECT"),
        14.,
        SEA,
        false,
        None,
    );
    label(
        [40., 425., 542., 45.],
        "",
        23.,
        TEXT,
        false,
        Some(Slot::Title),
    );
    label(
        [592., 430., 408., 37.],
        "",
        15.,
        MUTED,
        false,
        Some(Slot::Stats),
    );
    for i in 0..6 {
        let mut bounds = button(i);
        bounds[1] -= 1.;
        label(bounds, "", 15., TEXT, true, Some(Slot::Button(i)));
    }
    label(
        [84., 578., 792., 31.],
        "",
        16.,
        TEXT,
        false,
        Some(Slot::Status),
    );
    label(
        [84., 606., 792., 31.],
        "",
        15.,
        MUTED,
        false,
        Some(Slot::Detail),
    );
    label(
        [881., 580., 108., 55.],
        "",
        13.,
        MUTED,
        true,
        Some(Slot::Page),
    );
    ai::setup(&mut commands, font.clone(), bold.clone());
    live::setup(&mut commands, font.clone(), bold.clone());
    library::setup(&mut commands, banner, font, bold);
}

pub(super) fn update(
    studio: Res<Studio>,
    mut panels: Query<(&Panel, &mut BackgroundColor)>,
    mut labels: Query<(&Slot, &mut Text, &mut TextColor)>,
) {
    let tr = |ko: &'static str, en: &'static str| studio.tr(ko, en);
    let enabled = studio.project.is_some() && studio.job.is_none();
    let busy = studio.job.is_some();
    let hover = studio.hovering && !busy;
    let mut status = studio
        .note
        .get(studio.page * 2)
        .cloned()
        .unwrap_or_else(|| {
            tr(
                "기획서 또는 프로젝트를 기다리고 있습니다.",
                "Ready for a design or project.",
            )
            .to_string()
        });
    let mut detail=studio.note.get(studio.page*2+1).cloned().unwrap_or_else(||if studio.note.is_empty(){
        tr("새 프로젝트는 문서 옆에 생성되며 기존 폴더를 덮어쓰지 않습니다.",
            "New projects are created beside the design, without replacing existing folders.").into()
    }else{String::new()});
    if let Some(job) = studio.job.as_ref() {
        let elapsed = job.since.elapsed().as_secs();
        let stage = match job.action {
            Action::Create if job.root.join("game.json").is_file() => tr(
                "GPU 프레임 캡처 및 패키지 검증",
                "Capturing GPU frames and verifying the package",
            ),
            Action::Create if job.offline => tr(
                "로컬 기획서 처리 및 입력 재생",
                "Processing the local plan and replaying controls",
            ),
            Action::Create => tr(
                "제작 담당 AI로 기획서 분석 중",
                "Planning with the selected creation AI",
            ),
            Action::Play => tr("플레이 창 실행 중", "Game window active"),
            Action::Review => tr("검토 창 실행 중", "Review window active"),
            Action::Build => tr(
                "패키지 빌드 및 재생 검증",
                "Building the package and verifying the replay",
            ),
            Action::Test => tr("시나리오 재생 중", "Replaying controls"),
            Action::AutoPlay => tr(
                "AutoPlay 1,000회 테스트 및 리포트 생성 중",
                "Running 1,000 AutoPlay trials and preparing the report",
            ),
            Action::List { .. } => tr("패키지 파일 목록 확인 중", "Reading archive contents"),
            Action::Import { .. } => tr(
                "프로젝트로 에셋 가져오는 중",
                "Importing assets into the project",
            ),
        };
        status = format!("{stage}    {:02}:{:02}", elapsed / 60, elapsed % 60);
        detail = if job.action == Action::AutoPlay {
            tr(
                "실패한 입력과 대표 화면을 저장합니다. 수정 후보는 자동 적용되지 않습니다.",
                "Saving failure inputs and sample frames. Proposed fixes are not applied.",
            )
            .into()
        } else {
            trim(&job.root.to_string_lossy(), 78)
        };
    }
    if studio.ai.busy() {
        (status, detail) = ai::progress(&studio);
    }
    for (panel, mut bg) in &mut panels {
        let next = match panel {
            Panel::AiEntry if busy || studio.archive.is_some() => "#182431",
            Panel::AiEntry if ai::over_entry(&studio) => "#31666C",
            Panel::AiEntry => "#244D50",
            Panel::Line if hover => SEA,
            Panel::Line => "#264354",
            Panel::Button(_) if !enabled => "#182431",
            Panel::Button(5) if studio.report.is_none() => "#182431",
            Panel::Button(i) if matches!(*i, 2 | 5) && !over_button(&studio, *i) => "#1D4247",
            Panel::Button(i) if *i == 0 && over_button(&studio, *i) => "#B7F9DD",
            Panel::Button(0) => SEA,
            Panel::Button(i) if over_button(&studio, *i) => "#36516C",
            Panel::Button(_) => "#23364A",
            Panel::Indicator if busy || studio.ai.busy() => "#86BFFA",
            Panel::Indicator if studio.warning => WARN,
            Panel::Indicator => SEA,
        };
        if bg.0 != color(next) {
            bg.0 = color(next);
        }
    }
    for (slot, mut text, mut fg) in &mut labels {
        let (content,tint):(String,&str)=match slot {
            Slot::Prompt if busy=>(tr("작업을 진행하고 있습니다","Working on your project").into(),TEXT),
            Slot::Prompt if hover=>(tr("여기에 놓으세요","Release to open").into(),SEA),
            Slot::Prompt=>(tr("기획서를 여기에 놓으세요","Drop your design here").into(),TEXT),
            Slot::Description if busy=>(tr(
                "생성과 GPU 캡처에는 몇 분이 걸릴 수 있습니다.\n작업이 끝날 때까지 이 창을 열어 두세요.",
                "Generation and GPU capture can take several minutes.\nLeave this window open until the job finishes.").into(),"#C2D8E6"),
            Slot::Description=>(tr(
                ".md 파일로 게임을 만들고 폴더나 game.json으로 엽니다.\n.unitypackage 또는 .zip을 놓으면 에셋을 미리 봅니다.",
                "Drop a .md design, project folder, or game.json.\nPreview assets by dropping a .unitypackage or .zip.").into(),"#C2D8E6"),
            Slot::Title=>(studio.project.as_ref().map(|p|trim(&p.title,22)).unwrap_or_else(||
                tr("열린 프로젝트가 없습니다","No project open").to_string()),TEXT),
            Slot::Stats=>(studio.project.as_ref().map(|p|p.stats.clone()).unwrap_or_default(),MUTED),
            Slot::Button(i)=>{
                let name=[tr("플레이","Play"),tr("검토","Review"),tr("테스트 1,000회","Test 1,000"),
                    tr("빌드","Build"),tr("일반 테스트","Replay"),tr("리포트","Report")][*i];
                (format!("{name}   F{}",5+i),if !enabled || (*i==5 && studio.report.is_none()) {"#72889D"} else if *i==0 {INK} else if matches!(*i,2|5) {SEA} else {TEXT})
            }
            Slot::Status=>(status.clone(),if studio.warning&&!busy&&!studio.ai.busy() {WARN} else {TEXT}),
            Slot::Detail=>(detail.clone(),MUTED),
            Slot::Page if studio.note.len()>2 && !busy&&!studio.ai.busy()=>(format!("Tab   {} / {}",studio.page+1,studio.note.len().div_ceil(2)),SEA),
            Slot::Page=>(String::new(),MUTED),
        };
        if text.0 != content {
            text.0 = content;
        }
        if fg.0 != color(tint) {
            fg.0 = color(tint);
        }
    }
}
