//! Interactive bookshelf for the demo projects. The manifest supplies labels and
//! images only. Play always uses the same local REngine runtime as the launcher.
use super::{Offscreen, capture, ui::color};
use bevy::{
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    text::FontSize,
    window::WindowResolution,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command},
};

#[derive(serde::Deserialize)]
struct Entry {
    name: String,
    title: String,
    genre: String,
    controls: String,
    description: String,
    accent: String,
}
#[derive(Resource)]
struct Library {
    root: PathBuf,
    entries: Vec<Entry>,
    selected: usize,
    cursor: Option<Vec2>,
    running: Option<Child>,
    warning: String,
}
#[derive(Component)]
struct Card(usize);
#[derive(Component)]
struct Caption(bool);

fn bounds(i: usize) -> [f32; 4] {
    [
        34. + 246. * (i % 4) as f32,
        92. + 223. * (i / 4) as f32,
        234.,
        208.,
    ]
}
fn rect([x, y, w, h]: [f32; 4], radius: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        overflow: Overflow::clip(),
        border_radius: BorderRadius::all(px(radius)),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn setup(
    mut commands: Commands,
    lib: Res<Library>,
    mut fonts: ResMut<Assets<Font>>,
    mut images: ResMut<Assets<Image>>,
    target: Option<Res<Offscreen>>,
) {
    let mut cam = commands.spawn((Camera2d, bevy::ui::IsDefaultUiCamera));
    if let Some(t) = target {
        cam.insert(bevy::camera::RenderTarget::Image(t.0.clone().into()));
    }
    let mut font = |s| fs::read(s).ok().map(|b| fonts.add(Font::from_bytes(b)));
    let regular = font("C:/Windows/Fonts/malgun.ttf");
    let bold = font("C:/Windows/Fonts/malgunbd.ttf");
    let label = |commands: &mut Commands, r, text: &str, size, tint: &str| {
        let mut style = TextFont::from_font_size(FontSize::Px(size));
        if let Some(f) = if size >= 18. {
            bold.as_ref().or(regular.as_ref())
        } else {
            regular.as_ref()
        } {
            style = style.with_font(f.clone());
        }
        let parent = commands.spawn((rect(r, 0.), ZIndex(3))).id();
        commands
            .spawn((
                ChildOf(parent),
                Text::new(text),
                style,
                TextColor(color(tint)),
            ))
            .id()
    };
    let panel = |cmd: &mut Commands, r, hex: &str, radius| {
        cmd.spawn((rect(r, radius), BackgroundColor(color(hex))))
            .id()
    };
    let white = "#f5f7ff";
    let muted = "#a4b6d3";
    let mint = "#77f5cf";
    panel(&mut commands, [34., 33., 8., 30.], mint, 2.);
    label(
        &mut commands,
        [57., 21., 435., 50.],
        "REngine   /   Arcade",
        30.,
        white,
    );
    label(
        &mut commands,
        [756., 28., 258., 40.],
        "W A R E H O U S E     •     V O L .  0 1",
        14.,
        mint,
    );
    for (i, entry) in lib.entries.iter().enumerate() {
        let [x, y, w, h] = bounds(i);
        let card = panel(&mut commands, [x, y, w, h], "#233147", 12.);
        commands.entity(card).insert((Card(i), ZIndex(-1)));
        panel(
            &mut commands,
            [x + 2., y + 2., w - 4., h - 4.],
            "#182538",
            11.,
        );
        if let Ok(img) = ::image::open(lib.root.join(format!("{}.png", entry.name))) {
            let thumb = img.thumbnail(456, 256).into_rgba8();
            let tex = Image::new(
                Extent3d {
                    width: thumb.width(),
                    height: thumb.height(),
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                thumb.into_raw(),
                TextureFormat::Rgba8UnormSrgb,
                default(),
            );
            commands.spawn((
                rect([x + 4., y + 4., 226., 127.], 9.),
                ZIndex(2),
                ImageNode::new(images.add(tex)),
            ));
        }
        label(
            &mut commands,
            [x + 14., y + 136., 207., 25.],
            &format!("0{}     {}", i + 1, entry.genre),
            13.,
            &entry.accent,
        );
        label(
            &mut commands,
            [x + 13., y + 158., 212., 40.],
            &entry.title,
            21.,
            white,
        );
    }
    let [x, y, w, h] = bounds(7);
    panel(&mut commands, [x, y, w, h], "#152234", 12.);
    label(
        &mut commands,
        [x + 19., y + 13., 194., 33.],
        "플레이 가이드",
        19.,
        mint,
    );
    for (i, (key, desc)) in [
        ("1 – 7", "게임 선택"),
        ("Enter", "시작"),
        ("F5 / F9", "저장 / 불러오기"),
        ("R", "다시 도전"),
        ("Esc", "게임 종료"),
    ]
    .iter()
    .enumerate()
    {
        let top = y + 52. + 29. * i as f32;
        label(&mut commands, [x + 19., top, 67., 26.], key, 14., white);
        label(&mut commands, [x + 96., top, 134., 26.], desc, 14., muted);
    }
    panel(&mut commands, [34., 555., 972., 88.], "#172638", 12.);
    let title = label(&mut commands, [55., 564., 925., 34.], "", 19., white);
    let hint = label(&mut commands, [55., 601., 925., 29.], "", 16., muted);
    commands.entity(title).insert(Caption(true));
    commands.entity(hint).insert(Caption(false));
}

impl Library {
    fn start(&self) -> crate::Result<Child> {
        let dir = self
            .root
            .join(&self.entries[self.selected].name)
            .canonicalize()?;
        if !dir.starts_with(&self.root) || !dir.join("game.json").is_file() {
            return Err("invalid project".into());
        }
        let mut cmd = Command::new(env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        Ok(cmd.arg("play").arg(dir).spawn()?)
    }
}
fn input(
    mut lib: ResMut<Library>,
    window: Single<&Window>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut quit: MessageWriter<AppExit>,
) {
    use KeyCode::*;
    if let Some(child) = &mut lib.running {
        match child.try_wait() {
            Ok(None) => return,
            Ok(Some(status)) if status.success() => lib.warning.clear(),
            _ => lib.warning = "게임이 정상 종료되지 않았습니다.".into(),
        }
        lib.running = None;
    }
    if !window.focused {
        return;
    }
    if keys.just_pressed(Escape) {
        quit.write(AppExit::Success);
        return;
    }
    let cursor = window.cursor_position();
    let card = (0..lib.entries.len()).find(|&i| {
        let [x, y, w, h] = bounds(i);
        cursor.is_some_and(|p| (x..x + w).contains(&p.x) && (y..y + h).contains(&p.y))
    });
    let click = mouse.just_pressed(MouseButton::Left) && card.is_some();
    if (cursor != lib.cursor || click)
        && let Some(i) = card
    {
        lib.selected = i;
    }
    lib.cursor = cursor;
    let n = lib.entries.len() as i32;
    for (key, delta) in [
        (ArrowRight, 1),
        (ArrowLeft, -1),
        (ArrowUp, -4),
        (ArrowDown, 4),
    ] {
        if keys.just_pressed(key) {
            lib.selected = (lib.selected as i32 + delta).rem_euclid(n) as usize;
        }
    }
    for (i, key) in [Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7]
        .into_iter()
        .take(n as usize)
        .enumerate()
    {
        if keys.just_pressed(key) {
            lib.selected = i;
        }
    }
    if click || keys.just_pressed(Enter) {
        lib.warning.clear();
        match lib.start() {
            Ok(child) => lib.running = Some(child),
            Err(e) => lib.warning = e.to_string(),
        }
    }
}

fn update(
    lib: Res<Library>,
    mut cards: Query<(&Card, &mut BackgroundColor)>,
    mut texts: Query<(&Caption, &mut Text)>,
) {
    let entry = &lib.entries[lib.selected];
    for (card, mut bg) in &mut cards {
        let c = color(if card.0 == lib.selected {
            &entry.accent
        } else {
            "#233147"
        });
        if bg.0 != c {
            bg.0 = c;
        }
    }
    for (kind, mut text) in &mut texts {
        let body = if kind.0 {
            &entry.description
        } else if !lib.warning.is_empty() {
            &lib.warning
        } else {
            &entry.controls
        };
        if text.0 != *body {
            text.0.clone_from(body);
        }
    }
}
pub fn run(root: &Path, shot: Option<&Path>) -> crate::Result<()> {
    let root = root.canonicalize()?;
    let entries: Vec<Entry> = serde_json::from_slice(&fs::read(root.join("games.json"))?)?;
    if !(1..=7).contains(&entries.len()) {
        return Err("expected 1 to 7 games".into());
    }
    for e in &entries {
        if e.name.is_empty()
            || !e
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("invalid demo id".into());
        }
        let image = root.join(format!("{}.png", e.name));
        if ::image::image_dimensions(&image)? != (1280, 720) {
            return Err("expected 1280x720 gameplay frame".into());
        }
    }
    let mut app = App::new();
    let plugins = DefaultPlugins.build().disable::<bevy::audio::AudioPlugin>();
    if shot.is_some() {
        app.add_plugins(
            plugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
        );
    } else {
        app.add_plugins(plugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "REngine Arcade".into(),
                resolution: WindowResolution::new(1040, 672).with_scale_factor_override(1.),
                resizable: false,
                ..default()
            }),
            ..default()
        }))
        .add_systems(Update, input.before(update));
    }
    app.insert_resource(Library {
        root,
        entries,
        selected: 0,
        cursor: None,
        running: None,
        warning: String::new(),
    })
    .insert_resource(ClearColor(color("#0b1422")))
    .add_systems(Startup, setup)
    .add_systems(Update, update);
    if let Some(path) = shot {
        return capture(app, path, |frame| {
            let mut bright = 0;
            let mut tile = 0;
            let mut title = 0;
            for (x, y, p) in frame.enumerate_pixels() {
                if y < 80 && x < 380 && p.0[0] > 185 {
                    bright += 1;
                }
                if (44..244).contains(&x) && (101..215).contains(&y) && p.0[0] > 65 {
                    tile += 1;
                }
                if (47..256).contains(&x) && (250..288).contains(&y) && p.0[0] > 175 {
                    title += 1;
                }
            }
            bright > 150 && tile > 250 && title > 65
        });
    }
    if !app.run().is_success() {
        return Err("Arcade closed with an error".into());
    }
    Ok(())
}
