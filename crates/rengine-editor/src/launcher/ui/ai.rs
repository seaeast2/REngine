//! Provider selection and the autonomous run controls share one hit map.
use super::*;
use crate::{
    launcher::manager::Control,
    provider::{Mode, Provider},
};
use Control::*;

pub(in crate::launcher) const ENTRY: Bounds = [785., 17., 215., 46.];
const CARD: &str = "#152331";
const PALE: &str = "#B2C9DC";
const CLI: [Provider; 2] = [Provider::Codex, Provider::Claude];

#[derive(Component)]
pub(in crate::launcher) struct Overlay;
#[derive(Component)]
pub(in crate::launcher) struct Surface(Control);
#[derive(Component)]
pub(in crate::launcher) enum Line {
    Fixed(&'static str, &'static str),
    Cli(usize),
    Role(usize),
    Value(usize),
    Policy,
    Target,
    Source,
    Notice,
    Button(Control),
}

fn controls() -> Vec<(Control, Bounds)> {
    let mut entries = vec![
        (Back, [842., 17., 158., 46.]),
        (Live, [309., 17., 163., 46.]),
        (Observe(Mode::Hybrid), [492., 19., 102., 42.]),
        (Observe(Mode::State), [601., 19., 102., 42.]),
        (Observe(Mode::Vision), [710., 19., 102., 42.]),
        (Adjust(3, false), [623., 377., 37., 35.]),
        (Adjust(3, true), [766., 377., 37., 35.]),
        (Apply, [816., 281., 162., 38.]),
        (Clear, [828., 365., 150., 39.]),
        (Reload, [40., 491., 145., 52.]),
        (Save, [196., 491., 170., 52.]),
        (History, [377., 491., 187., 52.]),
        (Run, [576., 491., 424., 52.]),
    ];
    for i in 0..4 {
        for (j, p) in CLI.iter().enumerate() {
            entries.push((
                Assign(i, *p),
                [239. + j as f32 * 168., 143. + i as f32 * 46., 157., 38.],
            ));
        }
    }
    for i in 0..3 {
        let y = 143. + i as f32 * 46.;
        entries.push((Adjust(i, false), [816., y, 36., 38.]));
        entries.push((Adjust(i, true), [942., y, 36., 38.]));
    }
    entries
}

fn over(studio: &Studio, [x, y, w, h]: Bounds) -> bool {
    studio
        .cursor
        .is_some_and(|p| (x..x + w).contains(&p.x) && (y..y + h).contains(&p.y))
}
pub(in crate::launcher) fn over_entry(studio: &Studio) -> bool {
    over(studio, ENTRY)
}
pub(in crate::launcher) fn hit(studio: &Studio) -> Option<Control> {
    controls()
        .into_iter()
        .find(|(_, area)| over(studio, *area))
        .map(|(c, _)| c)
}

pub(super) fn setup(
    commands: &mut Commands,
    font: Option<Handle<Font>>,
    bold: Option<Handle<Font>>,
) {
    let root = commands
        .spawn((
            Overlay,
            GlobalZIndex(15),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: px(1040),
                height: px(560),
                ..default()
            },
            BackgroundColor(color("#0D141F")),
        ))
        .id();
    let keys = controls();
    let mut paint = |bounds, radius, tint: &str, control: Option<Control>| {
        let mut e = commands.spawn((
            ChildOf(root),
            block(bounds, radius),
            BackgroundColor(color(tint)),
        ));
        if let Some(c) = control {
            e.insert(Surface(c));
        }
    };
    paint([40., 23., 34., 34.], 9., SEA, None);
    paint([40., 83., 550., 252.], 13., CARD, None);
    paint([605., 83., 395., 252.], 13., CARD, None);
    paint([40., 349., 960., 72.], 11., "#1B3043", None);
    paint([40., 349., 5., 72.], 2., "#72BDE3", None);
    paint([61., 133., 507., 1.], 0., "#324556", None);
    paint([625., 133., 352., 1.], 0., "#324556", None);
    for (key, area) in &keys {
        paint(*area, 8., "#26394B", Some(*key));
    }
    let mut label = |bounds, size: f32, tint: &str, center: bool, line: Line| {
        let mut box_node = block(bounds, 0.);
        if center {
            box_node.justify_content = JustifyContent::Center;
        }
        let mut style = TextFont::from_font_size(FontSize::Px(size));
        let face = if size >= 17. {
            bold.as_ref().or(font.as_ref())
        } else {
            font.as_ref()
        };
        if let Some(font) = face {
            style = style.with_font(font.clone());
        }
        let parent = commands.spawn((ChildOf(root), box_node)).id();
        commands.spawn((
            ChildOf(parent),
            Text::new(""),
            style,
            TextColor(color(tint)),
            TextLayout::justify(if center {
                Justify::Center
            } else {
                Justify::Left
            }),
            line,
        ));
    };
    use Line::{Cli, Fixed, Notice, Policy, Role, Source, Target, Value};
    label([40., 21., 34., 35.], 23., INK, true, Fixed("R", "R"));
    label(
        [87., 15., 215., 49.],
        22.,
        TEXT,
        false,
        Fixed("AI 설정 · 자율 실행", "AI settings & run"),
    );
    label(
        [621., 351., 184., 25.],
        13.,
        MUTED,
        false,
        Fixed("라운드당 AI 행동 한도", "AI turns per round"),
    );
    label(
        [62., 93., 164., 33.],
        18.,
        TEXT,
        false,
        Fixed("역할별 AI", "Providers"),
    );
    for i in 0..2 {
        label(
            [204. + 180. * i as f32, 93., 180., 33.],
            13.,
            MUTED,
            true,
            Cli(i),
        );
    }
    for i in 0..4 {
        let y = 143. + i as f32 * 46.;
        label([61., y, 160., 38.], 16., PALE, false, Role(i));
    }
    label(
        [626., 93., 140., 33.],
        18.,
        TEXT,
        false,
        Fixed("실행 조건", "Run settings"),
    );
    label(
        [756., 93., 222., 33.],
        12.,
        MUTED,
        true,
        Fixed(
            "Shift  ±1회    Ctrl  ±1,000회",
            "Shift  ±1 run    Ctrl  ±1,000",
        ),
    );
    for (i, (ko, en)) in [
        ("최대 라운드", "Round limit"),
        ("목표 통과율", "Target pass rate"),
        ("테스트 횟수", "Trials per round"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 143. + i as f32 * 46.;
        label([627., y, 182., 38.], 15., PALE, false, Fixed(ko, en));
        label([854., y, 86., 38.], 17., TEXT, true, Value(i));
    }
    label(
        [627., 281., 182., 38.],
        15.,
        PALE,
        false,
        Fixed("검증된 수정안", "Verified changes"),
    );
    label([662., 377., 102., 35.], 17., TEXT, true, Value(3));
    label([65., 354., 538., 33.], 17., TEXT, false, Target);
    label([65., 386., 538., 27.], 13., PALE, false, Source);
    label([43., 427., 957., 27.], 14., WARN, false, Notice);
    label([43., 453., 957., 26.], 14., MUTED, false, Policy);
    for (key, bounds) in keys {
        let size = match key {
            Adjust(..) => 19.,
            Run => 17.,
            _ => 15.,
        };
        label(bounds, size, TEXT, true, Line::Button(key));
    }
}

fn enabled(s: &Studio, c: Control) -> bool {
    if s.ai.busy() {
        return c == Run && !s.ai.stopping();
    }
    match c {
        Clear => s.ai.design.is_some(),
        History => s.report.is_some(),
        Run => s.project.is_some() || s.ai.design.is_some(),
        _ => true,
    }
}

fn chosen(s: &Studio, c: Control) -> bool {
    match c {
        Assign(i, provider) => s.ai.role(i) == provider,
        Live => s.ai.settings.live,
        Observe(mode) => s.ai.settings.mode == mode,
        Apply => s.ai.settings.apply,
        _ => false,
    }
}

fn button_text(s: &Studio, c: Control) -> String {
    let tr = |ko: &'static str, en: &'static str| s.tr(ko, en);
    match c {
        Back => tr("돌아가기   Esc", "Back    Esc"),
        Live if s.ai.settings.live => tr("Live Play   켜짐", "Live Play   ON"),
        Live => tr("Live Play   꺼짐", "Live Play   OFF"),
        Observe(mode) => mode.label(),
        Assign(_, p) => p.label(),
        Adjust(_, true) => "+",
        Adjust(_, false) => "-",
        Apply if s.ai.settings.apply => tr("승인 후 자동 적용", "Apply approved"),
        Apply => tr("제안만 저장", "Propose only"),
        Clear if s.ai.design.is_none() => tr("기획서 놓기", "Drop .md here"),
        Clear => tr("선택 해제", "Clear design"),
        Reload => tr("다시 불러오기", "Reload"),
        Save if s.ai.dirty => tr("설정 저장  *", "Save settings  *"),
        Save => tr("설정 저장", "Save settings"),
        History => tr("리포트 열기   F10", "Report   F10"),
        Run if s.ai.stopping() => tr("중단 처리 중", "Stopping"),
        Run if s.ai.busy() => tr("자율 실행 중단 요청", "Request stop"),
        Run if s.ai.settings.live && s.ai.design.is_some() => tr(
            "기획서로 제작 후 Live Play 시작",
            "Create and start Live Play",
        ),
        Run if s.ai.settings.live => tr(
            "현재 프로젝트에서 Live Play 시작",
            "Start Live Play on project",
        ),
        Run if s.ai.design.is_some() => tr("기획서로 자율 실행 시작", "Run from design"),
        Run => tr("현재 프로젝트로 자율 실행 시작", "Run on open project"),
    }
    .into()
}

fn short_path(path: &std::path::Path) -> String {
    let value = path.to_string_lossy().replace(['\r', '\n', '\t'], " ");
    if value.chars().count() > 39 {
        let end = value.chars().rev().take(36).collect::<String>();
        format!("...{}", end.chars().rev().collect::<String>())
    } else {
        value
    }
}

fn line_content(s: &Studio, line: &Line) -> (String, Option<&'static str>) {
    let tr = |ko: &'static str, en: &'static str| s.tr(ko, en);
    let m = &s.ai;
    match *line{
        Line::Fixed(ko,en)=>(tr(ko,en).into(),None),
        Line::Cli(i)=>{
            let installed=m.installed[i];
            let state=if installed{tr("감지","Found")}else{tr("미감지","Missing")};
            (format!("{}  /  {state}",CLI[i].label()),Some(if installed{SEA}else{WARN}))
        }
        Line::Role(i)=>{
            let names=[tr("제작","Create"),tr("테스트","Test"),tr("수정","Repair"),tr("재검증","Verify")];
            let active=m.busy() && m.progress["stage"]==["create","test","repair","verify"][i];
            (format!("0{}     {}",i+1,names[i]),Some(if active{SEA}else{PALE}))
        }
        Line::Value(i)=>{
            let v=&m.settings;
            (match i{0=>v.rounds.to_string(),1=>format!("{}%",v.target),3=>v.turns.to_string(),_=>v.runs.to_string()},None)
        }
        Line::Target=>{
            let title=if s.hovering && !m.busy(){
                tr("기획서 또는 프로젝트를 여기에 놓으세요","Drop a design or project here").into()
            }else if let Some(path)=&m.design{
                format!("{}    /    {}",tr("새 프로젝트","New project"),trim(&path.file_name().unwrap_or_default().to_string_lossy(),30))
            }else if let Some(p)=&s.project{
                format!("{}    /    {}",tr("현재 프로젝트","Open project"),trim(&p.title,30))
            }else{tr("기획서(.md) 또는 프로젝트 폴더를 놓으세요","Drop a Markdown design or project folder").into()};
            (title,None)
        }
        Line::Source=>{
            let body=if let Some(path)=&m.design{short_path(path)}
                else if let Some(project)=&s.project{short_path(&project.root)}
                else{tr("새 게임은 제작부터, 기존 프로젝트는 테스트부터 시작합니다.","New designs start with creation. Existing projects start with testing.").into()};
            (body,None)
        }
        Line::Notice=>{
            let data=match (m.settings.live,m.settings.mode){
                (false,_)=>tr("일괄 검사","Batch"),
                (true,Mode::Hybrid)=>tr("Hybrid  /  게임 화면과 상태","Hybrid  /  Game frames and state"),
                (true,Mode::State)=>tr("State  /  상태와 이벤트만","State  /  State and events only"),
                (true,Mode::Vision)=>tr("Vision  /  게임 화면과 조작 안내","Vision  /  Frames and controls"),
            };
            (format!("{data}    ·    {}",tr("기획서, 게임 규칙, 검사 기록도 외부 AI로 전송됩니다. 호출 비용이 발생할 수 있습니다.",
            "Design, rules and test data also go to external AI. Calls may incur charges.")),None)
        }
        Line::Policy=>(
            if m.settings.apply{tr("엔진과 검증 AI가 모두 승인한 변경만 현재 프로젝트에 적용합니다. 패키지는 별도로 빌드합니다.",
                "Only changes approved by the engine and verifier are applied. Packaging is separate.")}
            else{tr("수정안은 후보로 저장합니다. 원본에 자동 적용하지 않습니다.  F7 AutoPlay는 로컬 전용입니다.",
                "Proposals are saved for review. No automatic changes. F7 AutoPlay stays local.")}.into(),None),
        Line::Button(c)=>{
            let tone=if c==Run && enabled(s,c){INK}
                else if chosen(s,c){TEXT}
                else if !enabled(s,c){"#869CAE"}else{PALE};
            (button_text(s,c),Some(tone))
        }
    }
}

pub(in crate::launcher) fn update(
    studio: Res<Studio>,
    mut overlay: Single<&mut Node, With<Overlay>>,
    mut panels: Query<(&Surface, &mut BackgroundColor)>,
    mut labels: Query<(&Line, &mut Text, &mut TextColor)>,
) {
    let display = if studio.ai.open {
        Display::Flex
    } else {
        Display::None
    };
    if overlay.display != display {
        overlay.display = display;
    }
    if !studio.ai.open {
        return;
    }
    let hover = hit(&studio);
    for (surface, mut bg) in &mut panels {
        let c = surface.0;
        let hovered = hover == Some(c) && enabled(&studio, c);
        let tone = if c == Live && studio.ai.settings.live {
            if hovered { "#29779B" } else { "#1C6290" }
        } else if c == Run && studio.ai.busy() {
            if hovered { "#FFE5B9" } else { WARN }
        } else if c == Run && enabled(&studio, c) {
            if hovered { "#B7F9DD" } else { SEA }
        } else if chosen(&studio, c) {
            if c == Apply {
                "#875335"
            } else if hovered {
                "#306A65"
            } else {
                "#21605A"
            }
        } else if !enabled(&studio, c) {
            "#1A2A39"
        } else if hovered {
            "#36516C"
        } else {
            "#25384B"
        };
        if bg.0 != color(tone) {
            bg.0 = color(tone);
        }
    }
    for (line, mut text, mut fg) in &mut labels {
        let (body, tone) = line_content(&studio, line);
        if text.0 != body {
            text.0 = body;
        }
        if let Some(tone) = tone
            && fg.0 != color(tone)
        {
            fg.0 = color(tone);
        }
    }
}

pub(super) fn progress(s: &Studio) -> (String, String) {
    let tr = |ko: &'static str, en: &'static str| s.tr(ko, en);
    let m = &s.ai;
    let v = &m.progress;
    let time = m.seconds();
    let cfg = &m.settings;
    let round = v["round"].as_u64().unwrap_or_default();
    let stage = match v["stage"].as_str() {
        Some("create") => format!("{}  /  {}", tr("게임 제작", "Create"), cfg.create.label()),
        Some("play") => format!(
            "Live Play  /  {}  ·  {} {}/{}",
            cfg.test.label(),
            tr("행동", "Turn"),
            v["turn"].as_u64().unwrap_or_default(),
            cfg.turns
        ),
        Some("test") => format!("{}  /  {}", tr("테스트", "Test"), cfg.test.label()),
        Some("repair") => format!("{}  /  {}", tr("수정안 생성", "Repair"), cfg.repair.label()),
        Some("verify") => format!("{}  /  {}", tr("재검증", "Verify"), cfg.verify.label()),
        Some("apply") => tr("수정 적용", "Applying").into(),
        Some("done") => tr("기록 저장", "Saving results").into(),
        _ => tr("실행 준비", "Preparing").into(),
    };
    let status = format!(
        "{stage}    ·    {}  {round}/{}    ·    {:02}:{:02}",
        tr("라운드", "Round"),
        cfg.rounds,
        time / 60,
        time % 60
    );
    let detail = if m.stopping() {
        tr(
            "중단을 요청했습니다. 현재 작업이 안전하게 끝날 때까지 기다립니다.",
            "Stop requested. Waiting for a safe checkpoint.",
        )
        .into()
    } else if let Some(reason) = v["reason"].as_str().filter(|r| !r.is_empty()) {
        trim(reason, 44)
    } else {
        tr(
            "작업 중에는 창을 열어 두세요. 안전한 단계에서 중단할 수 있습니다.",
            "Keep this window open. You can request a stop at a safe checkpoint.",
        )
        .into()
    };
    (status, detail)
}

pub(in crate::launcher) fn ready(frame: &::image::RgbImage) -> bool {
    if frame.dimensions() != (1040, 672) {
        return false;
    }
    let mut heading = 0;
    let mut settings = 0;
    for (x, y, p) in frame.enumerate_pixels() {
        let [r, g, b] = p.0;
        if r > 155 && g > 155 && b > 155 {
            if (85..320).contains(&x) && (15..65).contains(&y) {
                heading += 1;
            }
            if (625..980).contains(&x) && (142..315).contains(&y) {
                settings += 1;
            }
        }
    }
    heading > 65 && settings > 110
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_action_has_an_exclusive_click_target() {
        let all = controls();
        let mut studio = Studio::default();
        for (id, [x, y, w, h]) in &all {
            assert!(*x >= 0. && *y >= 0. && *x + *w <= 1040. && *y + *h <= 560.);
            studio.cursor = Some(Vec2::new(*x + *w / 2., *y + *h / 2.));
            assert_eq!(hit(&studio), Some(*id));
            for (other, [l, t, width, height]) in &all {
                if id != other {
                    assert!(
                        *l + *width <= *x || *t + *height <= *y || *x + *w <= *l || *y + *h <= *t
                    );
                }
            }
        }
        assert!(!enabled(&studio, Run));
        assert!(!enabled(&studio, History));
        assert!(enabled(&studio, Save));
    }
}
