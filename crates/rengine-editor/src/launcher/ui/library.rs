use super::*;

#[derive(Component)]
pub(in crate::launcher) struct Overlay;
#[derive(Component)]
pub(in crate::launcher) enum Line {
    Heading,
    Name,
    Summary,
    Target,
    Page,
    Cell(usize, usize),
    Control(usize),
}
#[derive(Component)]
pub(in crate::launcher) enum Surface {
    Row(usize),
    Control(usize),
}

fn button(i: usize) -> Bounds {
    let (x, w) = [
        (40., 122.),
        (177., 74.),
        (356., 74.),
        (448., 235.),
        (695., 305.),
    ][i];
    [x, 492., w, 52.]
}
fn row(i: usize) -> Bounds {
    [40., 211. + i as f32 * 22., 960., 22.]
}
fn hit(studio: &Studio, [x, y, w, h]: Bounds) -> bool {
    studio
        .cursor
        .is_some_and(|p| (x..x + w).contains(&p.x) && (y..y + h).contains(&p.y))
}
pub(in crate::launcher) fn over(studio: &Studio, i: usize) -> bool {
    hit(studio, button(i))
}
pub(in crate::launcher) fn row_at(studio: &Studio) -> Option<usize> {
    (0..12).find(|&i| hit(studio, row(i)))
}

// Preserve the filename and extension when a long Unicode path needs clipping.
fn suffix(path: &str, limit: usize) -> String {
    let mut units = 0;
    let mut start = 0;
    for (i, c) in path.char_indices().rev() {
        units += if c.is_ascii() { 1 } else { 2 };
        if units > limit {
            start = i + c.len_utf8();
            break;
        }
    }
    let text = path[start..].replace(['\r', '\n', '\t'], " ");
    if start > 0 {
        format!("...{text}")
    } else {
        text
    }
}

pub(super) fn setup(
    commands: &mut Commands,
    banner: Handle<Image>,
    font: Option<Handle<Font>>,
    bold: Option<Handle<Font>>,
) {
    // The overlay covers only the workspace. Keep the brand and paged
    // diagnostics strip identical in both modes.
    let root = commands
        .spawn((
            Overlay,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: px(1040),
                height: px(560),
                ..default()
            },
            GlobalZIndex(10),
        ))
        .id();
    let mut paint = |area, radius, tint: &str, slot: Option<Surface>| {
        let mut e = commands.spawn((
            ChildOf(root),
            block(area, radius),
            BackgroundColor(color(tint)),
        ));
        if let Some(slot) = slot {
            e.insert(slot);
        }
    };
    paint([0., 67., 1040., 493.], 0., "#0D141F", None);
    paint([40., 177., 960., 32.], 5., "#253749", None);
    for i in 0..12 {
        paint(row(i), 0., "#172431", Some(Surface::Row(i)));
    }
    for i in 0..5 {
        paint(button(i), 8., "#253749", Some(Surface::Control(i)));
    }
    commands.spawn((
        ChildOf(root),
        block([640., 76., 360., 90.], 12.),
        ImageNode::new(banner),
    ));

    let mut label = |area, size, slot: Line| {
        let mut style = TextFont::from_font_size(FontSize::Px(size));
        let handle = if size >= 17. {
            bold.as_ref().or(font.as_ref())
        } else {
            font.as_ref()
        };
        if let Some(handle) = handle {
            style = style.with_font(handle.clone());
        }
        let mut node = block(area, 0.);
        if matches!(slot, Line::Control(_) | Line::Page) {
            node.justify_content = JustifyContent::Center;
        }
        let container = commands.spawn((ChildOf(root), node)).id();
        commands.spawn((
            ChildOf(container),
            Text::new(""),
            style,
            TextColor(color(TEXT)),
            slot,
        ));
    };
    label([40., 71., 585., 22.], 13., Line::Heading);
    label([40., 95., 588., 35.], 23., Line::Name);
    label([40., 133., 587., 29.], 16., Line::Summary);
    label([657., 84., 327., 26.], 14., Line::Target);
    label([255., 494., 97., 47.], 14., Line::Page);
    for i in 0..5 {
        label(button(i), 15., Line::Control(i));
    }
    for i in 0..=12 {
        let top = if i == 12 { 181. } else { row(i)[1] };
        for (column, (x, width)) in [(53., 65.), (126., 144.), (276., 588.), (875., 116.)]
            .into_iter()
            .enumerate()
        {
            label([x, top, width, 22.], 14., Line::Cell(i, column));
        }
    }
}

pub(in crate::launcher) fn update(
    studio: Res<Studio>,
    mut overlay: Single<&mut Node, With<Overlay>>,
    mut panels: Query<(&Surface, &mut BackgroundColor)>,
    mut labels: Query<(&Line, &mut Text, &mut TextColor)>,
) {
    let Some(a) = &studio.archive else {
        if overlay.display != Display::None {
            overlay.display = Display::None;
        }
        return;
    };
    if overlay.display != Display::Flex {
        overlay.display = Display::Flex;
    }
    let tr = |ko: &'static str, en: &'static str| studio.tr(ko, en);
    let enabled = |i: usize| {
        studio.job.is_none()
            && match i {
                1 => a.offset > 0,
                2 => a.can_next(),
                3 => a.can_import(),
                4 => a.can_batch(),
                _ => true,
            }
    };
    let hover = row_at(&studio);
    for (slot, mut bg) in &mut panels {
        let tint = match slot {
            Surface::Control(i) if !enabled(*i) => "#1B2735",
            Surface::Control(4) if over(&studio, 4) => "#B7F9DD",
            Surface::Control(4) => SEA,
            Surface::Control(i) if over(&studio, *i) => "#33516A",
            Surface::Control(_) => "#223748",
            Surface::Row(i) if Some(a.offset + i) == a.selected => "#194D4D",
            Surface::Row(i) if Some(*i) == hover && *i < a.listing.items.len() => "#213D52",
            Surface::Row(i) if i % 2 == 0 => "#162532",
            Surface::Row(_) => "#111E2B",
        };
        if bg.0 != color(tint) {
            bg.0 = color(tint);
        }
    }
    for (slot, mut text, mut fg) in &mut labels {
        let (next, tint): (String, &str) = match slot {
            Line::Heading => (
                tr(
                    "에셋 가져오기     /     로컬 파일",
                    "IMPORT ASSETS     /     LOCAL ARCHIVE",
                )
                .into(),
                SEA,
            ),
            Line::Name => (
                suffix(
                    &a.path.file_name().unwrap_or_default().to_string_lossy(),
                    39,
                ),
                TEXT,
            ),
            Line::Summary => {
                let target = studio
                    .project
                    .as_ref()
                    .map(|p| suffix(&p.title, 24))
                    .unwrap_or_else(|| tr("파일 옆 새 프로젝트", "New adjacent project").into());
                let summary = if studio.korean {
                    format!(
                        "전체 {}     지원 {}     /     대상   {target}",
                        a.listing.total, a.listing.supported
                    )
                } else {
                    format!(
                        "{} files    {} supported    /    To   {target}",
                        a.listing.total, a.listing.supported
                    )
                };
                (summary, TEXT)
            }
            Line::Target => (tr("로컬 처리", "Local only").into(), SEA),
            Line::Page => (
                format!(
                    "{} / {}",
                    if a.len() == 0 { 0 } else { 1 + a.offset / 12 },
                    a.len().div_ceil(12)
                ),
                TEXT,
            ),
            Line::Control(i) => {
                let label = match i {
                    0 => tr("닫기  Esc", "Close  Esc").into(),
                    1 => tr("이전", "Prev").into(),
                    2 => tr("다음", "Next").into(),
                    3 => tr("선택 파일 가져오기    Enter", "Import selected    Enter").into(),
                    _ if a.listing.supported == 0 => {
                        tr("지원 파일 없음", "No supported files").into()
                    }
                    _ if !a.can_batch() => tr("일괄 처리 완료", "Batch complete").into(),
                    _ => format!(
                        "{}  {}–{}    Ctrl+Enter",
                        tr("일괄 가져오기", "Import"),
                        a.batch + 1,
                        a.batch_end()
                    ),
                };
                (
                    label,
                    if !enabled(*i) {
                        "#73879B"
                    } else if *i == 4 {
                        INK
                    } else {
                        TEXT
                    },
                )
            }
            Line::Cell(12, j) => (
                [
                    "#",
                    tr("유형", "TYPE"),
                    tr("패키지 내 경로", "ARCHIVE PATH"),
                    tr("상태", "STATUS"),
                ][*j]
                    .into(),
                MUTED,
            ),
            Line::Cell(i, j) => {
                if let Some(item) = a.listing.items.get(*i) {
                    let n = a.offset + i;
                    match j {
                        0 => ((n + 1).to_string(), MUTED),
                        1 => (
                            suffix(&item.kind, 15),
                            if item.supported { SEA } else { WARN },
                        ),
                        2 => (suffix(&item.path, 66), TEXT),
                        _ if !item.supported => (tr("미지원", "Unsupported").into(), WARN),
                        _ if a.done.contains(&n) => (tr("가져옴", "Imported").into(), MUTED),
                        _ if Some(n) == a.selected => (tr("선택됨", "Selected").into(), SEA),
                        _ => (tr("가져오기 가능", "Available").into(), MUTED),
                    }
                } else {
                    (String::new(), MUTED)
                }
            }
        };
        if text.0 != next {
            text.0 = next;
        }
        if fg.0 != color(tint) {
            fg.0 = color(tint);
        }
    }
}
