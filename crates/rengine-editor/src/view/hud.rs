use super::*;
use bevy::text::FontSize;

#[derive(Resource)]
pub(super) struct Widgets(Vec<Widget>);
const FILE_NOTICE: &str = "local_file_notice";

fn contains(w: &Widget, p: Vec2) -> bool {
    crate::live_frame::contains(w, p.to_array())
}

impl Widgets {
    pub fn covers(&self, view: &View, window: &Window) -> bool {
        window.cursor_position().is_some_and(|p| {
            let p = p / window.size();
            self.0.iter().any(|w| visible(w, view) && contains(w, p))
        })
    }

    pub fn hit(&self, view: &View, window: &Window) -> Option<&Widget> {
        let p = window.cursor_position()? / window.size();
        self.0
            .iter()
            .rev()
            .find(|w| !w.action.is_empty() && visible(w, view) && contains(w, p))
    }
}

fn visible(w: &Widget, view: &View) -> bool {
    if view.review.is_some() {
        w.phase == "review"
    } else if view.access.opened() || w.phase == access::MENU {
        view.access.opened() && w.phase == access::MENU
    } else if w.phase == access::CAPTION {
        view.snapshot.phase == "playing"
            && view.access.caption().is_some()
            && view.snapshot.vars.get("paused") != Some(&1)
            && !view.snapshot.vars.get("panel").is_some_and(|v| *v > 0)
    } else if w.phase == FILE_NOTICE {
        view.file_notice
            .is_some_and(|(at, _, _)| at.elapsed() < Duration::from_secs(4))
    } else {
        crate::live_frame::visible(w, &view.snapshot)
    }
}

use crate::space::ui::{contents, defaults};
#[derive(Component)]
pub(super) struct Panel(usize);

pub(super) fn setup(
    mut commands: Commands,
    view: Res<View>,
    mut fonts: ResMut<Assets<Font>>,
    mut graphics: ResMut<draw::Graphics>,
    server: Res<AssetServer>,
) {
    let mut widgets = defaults(&view.game);
    widgets.extend(view.game.ui.clone());
    widgets.extend(review::panels());
    if !view.capture {
        widgets.extend(access::Options::widgets(view.game.mechanic == "survival"));
        widgets.push(Widget {
            phase: FILE_NOTICE.into(),
            rect: [0.225, 0.115, 0.55, 0.065],
            font_size: 18.,
            color: "#F1FFF7".into(),
            background: "#135C55F7".into(),
            ..default()
        });
    }
    let font = view
        .game
        .assets
        .iter()
        .find(|a| a.kind == "font")
        .map(|a| {
            let handle = server.load::<Font>(a.path.clone());
            graphics
                .loaded
                .insert(a.path.clone(), handle.clone().untyped());
            handle
        })
        .or_else(|| {
            // Use an installed font locally. It is never copied into packaged projects.
            std::fs::read("C:/Windows/Fonts/malgun.ttf")
                .ok()
                .map(|bytes| fonts.add(Font::from_bytes(bytes)))
        });
    for (i, w) in widgets.iter().enumerate() {
        let [x, y, width, height] = w.rect;
        let mut style = TextFont::from_font_size(FontSize::Vh(w.font_size / 7.2));
        if let Some(handle) = font.as_ref() {
            style = style.with_font(handle.clone());
        }
        let align_left = w.phase == "review" && w.id != "bar";
        commands.spawn((
            Panel(i),
            Node {
                position_type: PositionType::Absolute,
                top: percent(y * 100.),
                left: percent(x * 100.),
                width: percent(width * 100.),
                height: percent(height * 100.),
                overflow: Overflow::clip(),
                align_items: AlignItems::Center,
                justify_content: if align_left {
                    JustifyContent::FlexStart
                } else {
                    JustifyContent::Center
                },
                padding: if align_left {
                    UiRect::horizontal(px(12))
                } else {
                    default()
                },
                border_radius: BorderRadius::all(px(if width >= 1. { 0 } else { 7 })),
                ..default()
            },
            BackgroundColor(color(&w.background)),
            children![(
                Text::new(""),
                style,
                TextColor(color(&w.color)),
                TextLayout::justify(if align_left {
                    Justify::Left
                } else {
                    Justify::Center
                }),
            )],
        ));
    }
    commands.insert_resource(Widgets(widgets));
}

pub(super) fn refresh(
    view: Res<View>,
    ui: Res<Widgets>,
    window: Option<Single<&Window>>,
    mut panels: Query<(&Panel, &mut Node, &mut BackgroundColor, &Children)>,
    mut text: Query<(&mut Text, &mut TextFont, &mut TextColor)>,
) {
    let mouse = window
        .as_ref()
        .and_then(|w| w.cursor_position().map(|p| p / w.size()));
    for (panel, mut node, mut background, children) in &mut panels {
        let w = &ui.0[panel.0];
        let show = visible(w, &view);
        let mut bg = color(&w.background);
        if show {
            let body = if let Some(r) = &view.review {
                r.label(&view.game, w, &mut bg)
            } else if w.phase == access::MENU {
                view.access
                    .label(w, view.game.mechanic == "survival", &mut bg)
            } else if w.phase == access::CAPTION {
                format!("[ {} ]", view.access.caption().unwrap_or_default())
            } else if w.phase == FILE_NOTICE
                && let Some((_, msg, failed)) = view.file_notice
            {
                if failed {
                    bg = color("#823635F7");
                }
                msg.to_owned()
            } else {
                view.access
                    .hint(w, contents(&w.text, &view.game, &view.snapshot))
            };
            let fg = view.access.foreground(w, &mut bg);
            if !w.action.is_empty() && mouse.is_some_and(|p| contains(w, p)) {
                bg = bg.mix(&Color::WHITE, 0.18);
            }
            if background.0 != bg {
                background.0 = bg;
            }
            if let Ok((mut value, mut font, mut tint)) = text.get_mut(children[0]) {
                let size = if w.phase == "review" {
                    w.font_size
                } else {
                    view.access.font_size(w, &body)
                } / 7.2;
                if !matches!(font.font_size,FontSize::Vh(current) if current==size) {
                    font.font_size = FontSize::Vh(size);
                }
                if tint.0 != fg {
                    tint.0 = fg;
                }
                if value.0 != body {
                    value.0 = body;
                }
            }
        }
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_menu_only_replaces_its_own_phase() {
        let mut game = Game::default();
        game.ui.push(Widget {
            phase: "title".into(),
            ..default()
        });
        let fallback = defaults(&game);
        assert!(!fallback.iter().any(|w| w.phase == "title"));
        assert!(
            fallback
                .iter()
                .any(|w| w.phase == "won" && w.action == "retry")
        );
    }

    #[test]
    fn adjacent_buttons_have_distinct_boundaries() {
        let w = Widget {
            rect: [0., 0., 0.5, 1.],
            ..default()
        };
        assert!(contains(&w, Vec2::new(0., 0.)));
        assert!(!contains(&w, Vec2::new(0.5, 0.)));
    }
}
