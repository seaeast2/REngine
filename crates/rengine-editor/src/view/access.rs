//! Per-project player preferences. Only a playable window reads this file.
//! Replays still store logical controls and captures always use authored colors.
use super::*;
use KeyCode::*;
use serde::{Deserialize, Serialize};

pub(super) const MENU: &str = "local_settings";
pub(super) const CAPTION: &str = "local_caption";
const FILE: &str = "player-settings.json";
const LOGICAL: [(KeyCode, &str); 16] = [
    (KeyW, "앞"),
    (KeyA, "왼쪽"),
    (KeyS, "뒤"),
    (KeyD, "오른쪽"),
    (KeyE, "행동"),
    (Space, "밀기 · 이탈"),
    (ShiftLeft, "달리기"),
    (ControlLeft, "낮추기"),
    (KeyQ, "카메라 왼쪽"),
    (KeyC, "카메라 오른쪽"),
    (KeyF, "조명"),
    (KeyG, "내려놓기"),
    (Tab, "배낭"),
    (KeyM, "지도"),
    (KeyJ, "일지"),
    (KeyP, "일시 정지"),
];
const ROWS: usize = LOGICAL.len() + 8;
const HELP: &str = "방향키로 이동   ·   Enter 또는 클릭으로 변경   ·   F3 저장   ·   Esc 취소";
// R (retry), K (legacy dash), navigation and function keys stay available.
const ALLOWED: &[KeyCode] = &[
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Space,
    Tab,
    ShiftLeft,
    ControlLeft,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
];

fn name(key: KeyCode) -> String {
    match key {
        ShiftLeft => "Shift".into(),
        ControlLeft => "Ctrl".into(),
        _ => format!("{key:?}")
            .trim_start_matches("Key")
            .trim_start_matches("Digit")
            .to_owned(),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    keys: [String; LOGICAL.len()],
    text: u16,
    contrast: bool,
    toggle: bool,
    fog: u16,
    captions: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keys: LOGICAL.map(|(k, _)| name(k)),
            text: 100,
            contrast: false,
            toggle: false,
            fog: 100,
            captions: false,
        }
    }
}

impl Settings {
    fn mapping(&self) -> Option<[KeyCode; LOGICAL.len()]> {
        if !matches!(self.text, 100 | 125 | 150) || !matches!(self.fog, 80 | 100 | 120) {
            return None;
        }
        let mut keys = LOGICAL.map(|(k, _)| k);
        for (i, v) in self.keys.iter().enumerate() {
            if self.keys[..i].contains(v) {
                return None;
            }
            keys[i] = ALLOWED.iter().copied().find(|k| name(*k) == *v)?;
        }
        Some(keys)
    }

    fn overrides(&self) -> Option<[KeyCode; LOGICAL.len()]> {
        self.mapping()
            .filter(|keys| *keys != LOGICAL.map(|(key, _)| key))
    }

    fn bind(&mut self, i: usize, key: KeyCode) -> bool {
        let key = match key {
            ShiftRight => ShiftLeft,
            ControlRight => ControlLeft,
            _ => key,
        };
        if !ALLOWED.contains(&key) {
            return false;
        }
        let label = name(key);
        if let Some(other) = self.keys.iter().position(|v| *v == label) {
            self.keys.swap(i, other);
        } else {
            self.keys[i] = label;
        }
        true
    }

    fn load(path: &Path) -> crate::Result<Self> {
        if path.is_symlink() {
            return Err("settings path is a symbolic link".into());
        }
        if !path.try_exists()? {
            return Ok(default());
        }
        let meta = path.metadata()?;
        if !meta.is_file() || meta.len() > 16384 {
            return Err("invalid settings file".into());
        }
        let prefs: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        prefs.mapping().ok_or("invalid player preferences")?;
        Ok(prefs)
    }

    fn save(&self, path: &Path) -> crate::Result<()> {
        self.mapping().ok_or("invalid player preferences")?;
        if path.is_symlink() {
            return Err("settings path is a symbolic link".into());
        }
        crate::project::write(path, &crate::project::bytes(self)?)
    }
}

#[derive(Default)]
pub(super) struct Options {
    active: Settings,
    // Cached when settings change, never parse strings during input.
    mapping: Option<[KeyCode; LOGICAL.len()]>,
    draft: Option<Settings>,
    selected: usize,
    waiting: bool,
    tip: &'static str,
    caption: Option<(Instant, &'static str)>,
}

impl Options {
    pub fn load(root: &Path) -> Self {
        match Settings::load(&root.join(FILE)) {
            Ok(active) => Self {
                mapping: active.overrides(),
                active,
                ..default()
            },
            Err(e) => {
                warn!("Ignoring invalid player settings: {e}");
                Self {
                    tip: "설정을 읽지 못해 기본값을 사용합니다",
                    ..default()
                }
            }
        }
    }
    pub fn opened(&self) -> bool {
        self.draft.is_some()
    }
    fn current(&self) -> &Settings {
        self.draft.as_ref().unwrap_or(&self.active)
    }
    pub fn toggled(&self) -> bool {
        self.active.toggle
    }
    pub fn contrast(&self) -> bool {
        self.current().contrast
    }
    pub fn keys<'a>(&'a self, raw: &'a ButtonInput<KeyCode>) -> Buttons<'a> {
        Buttons { raw, options: self }
    }
    fn physical(&self, key: KeyCode) -> KeyCode {
        if let Some(map) = &self.mapping
            && let Some(i) = LOGICAL.iter().position(|(k, _)| *k == key)
        {
            map[i]
        } else {
            key
        }
    }
    pub fn hear(&mut self, id: &str) {
        if !self.active.captions || self.opened() {
            return;
        }
        // Only the audio queue, already filtered by the simulation, may add
        // a caption. Never use an entity id, bearing, count or location.
        let label = match id {
            "footstep" => "발소리",
            "action" => "작업 소리",
            "pump" => "펌프 소리",
            "hit" => "충격음",
            "growl" => "낮은 울음",
            "radio" => "방송",
            "splash" => "물 튀는 소리",
            "alarm" => "경보음",
            _ => "효과음",
        };
        self.caption = Some((Instant::now(), label));
    }
    pub fn caption(&self) -> Option<&'static str> {
        self.caption
            .filter(|(t, _)| t.elapsed() < Duration::from_millis(1100))
            .map(|(_, s)| s)
    }
    pub fn clear_caption(&mut self) {
        self.caption = None;
    }

    fn enabled(row: usize, survival: bool) -> bool {
        survival || !matches!(row, 7 | 10..=13 | 15 | 18 | 19)
    }
    pub fn widgets(survival: bool) -> Vec<Widget> {
        let panel = |id: &str, rect, size, background: &str| Widget {
            phase: MENU.into(),
            id: id.into(),
            rect,
            font_size: size,
            color: "#F4F7FE".into(),
            background: background.into(),
            ..default()
        };
        let mut widgets = vec![
            panel("shade", [0., 0., 1., 1.], 14., "#06121BF8"),
            panel("head", [0.055, 0.045, 0.89, 0.096], 25., "#153040"),
            panel("help", [0.055, 0.856, 0.89, 0.094], 17., "#153040"),
            Widget {
                phase: CAPTION.into(),
                ..panel("sound", [0.38, 0.595, 0.24, 0.057], 18., "#081521EB")
            },
        ];
        for row in 0..ROWS {
            if Self::enabled(row, survival) {
                let x = 0.055 + 0.30 * (row / 8) as f32;
                let y = 0.17 + 0.083 * (row % 8) as f32;
                let id = row.to_string();
                let mut w = panel(&id, [x, y, 0.29, 0.072], 17., "#1B3546");
                w.action = format!("local.{row}");
                widgets.push(w);
            }
        }
        widgets
    }
    pub fn label(&self, w: &Widget, survival: bool, bg: &mut Color) -> String {
        let s = self.current();
        match w.id.as_str() {
            "head" => return "조작 및 접근성     /     설정 중에는 시간이 멈춥니다".into(),
            "help" => {
                return if !self.tip.is_empty() {
                    self.tip
                } else if self.waiting {
                    "새 키를 누르세요   ·   이미 지정된 키는 서로 교환합니다   ·   Esc 돌아가기"
                } else {
                    HELP
                }
                .into();
            }
            "shade" => return String::new(),
            _ => {}
        }
        let Ok(i) = w.id.parse::<usize>() else {
            return String::new();
        };
        let yes = |ok| if ok { "켜짐" } else { "꺼짐" };
        let text = match i {
            16 => format!("글자 크기     {}%", s.text),
            17 => format!("색약 팔레트     {}", yes(s.contrast)),
            18 => format!("달리기 · 낮추기 · 집중 토글     {}", yes(s.toggle)),
            19 => format!("기억 지형 밝기     {}%", s.fog),
            20 => format!("소리 자막     {}", yes(s.captions)),
            21 => "기본값 복원".into(),
            22 => "저장하고 닫기     F3".into(),
            23 => "변경 취소     Esc".into(),
            _ if i < LOGICAL.len() => {
                let label = match (survival, i) {
                    (false, 5) => "점프",
                    (false, 6) => "대시",
                    (false, 14) => "발사",
                    _ => LOGICAL[i].1,
                };
                let key = if self.waiting && i == self.selected {
                    "…"
                } else {
                    &s.keys[i]
                };
                format!("{label}     {key}")
            }
            _ => return String::new(),
        };
        if self.selected == i {
            *bg = color("#14688A");
            format!("▶   {text}")
        } else {
            text
        }
    }
    pub fn handle(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        click: Option<&str>,
        survival: bool,
        slot: &Path,
    ) -> bool {
        let tap = |k| keys.just_pressed(k);
        let Some(s) = self.draft.as_mut() else {
            if !tap(F3) {
                return false;
            }
            self.draft = Some(self.active.clone());
            self.clear_caption();
            self.selected = 16;
            self.waiting = false;
            return true;
        };
        if keys.get_just_pressed().next().is_some() || click.is_some() {
            self.tip = "";
        }
        if self.waiting {
            if tap(Escape) {
                self.waiting = false;
            } else if let Some(&k) = keys.get_just_pressed().next() {
                self.waiting = !s.bind(self.selected, k);
                if self.waiting {
                    self.tip = "예약된 키입니다   ·   영문자, 숫자, Shift, Ctrl, Space, Tab 중 선택   ·   Esc 취소";
                }
            }
            return true;
        }
        if tap(Escape) {
            self.draft = None;
            return true;
        }
        let choice = click
            .and_then(|v| v.strip_prefix("local."))
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&i| i < ROWS && Self::enabled(i, survival));
        if let Some(i) = choice {
            self.selected = i;
        } else if tap(F3) {
            self.selected = 22;
        } else if !tap(Enter) {
            let shift = if tap(ArrowUp) {
                ROWS - 1
            } else if tap(ArrowDown) {
                1
            } else if tap(ArrowLeft) {
                ROWS - 8
            } else if tap(ArrowRight) {
                8
            } else {
                return true;
            };
            loop {
                self.selected = (self.selected + shift) % ROWS;
                if Self::enabled(self.selected, survival) {
                    break;
                }
            }
            return true;
        }
        match self.selected {
            16 => {
                s.text = match s.text {
                    100 => 125,
                    125 => 150,
                    _ => 100,
                }
            }
            17 => s.contrast = !s.contrast,
            18 => s.toggle = !s.toggle,
            19 => {
                s.fog = match s.fog {
                    100 => 120,
                    120 => 80,
                    _ => 100,
                }
            }
            20 => s.captions = !s.captions,
            21 => *s = default(),
            22 => match s.save(&slot.with_file_name(FILE)) {
                Ok(()) => {
                    self.mapping = s.overrides();
                    self.active = s.clone();
                    self.draft = None;
                }
                Err(e) => {
                    warn!("Settings save failed: {e}");
                    self.tip =
                        "저장 실패   ·   폴더 권한과 여유 공간을 확인한 뒤 F3으로 다시 시도하세요";
                }
            },
            23 => self.draft = None,
            _ => self.waiting = true,
        }
        true
    }
}

pub(super) struct Buttons<'a> {
    raw: &'a ButtonInput<KeyCode>,
    options: &'a Options,
}

impl Options {
    pub fn actor_color(&self, actor: &Actor) -> Color {
        let mut base = color(&actor.color);
        if self.active.contrast {
            base = match actor.color.as_str() {
                "#ED803E" | "#F4A93E" | "#FFE085" => color("#FFDE55"),
                "#95A488" => color("#70B8FF"),
                "#58C4C9" => color("#42C5FF"),
                _ => base,
            };
        }
        // Only remembered static geometry emitted by presentation may change.
        // Unexplored cells have no renderable geometry at all.
        if (self.active.contrast || self.active.fog != 100)
            && actor.tags.iter().any(|t| t == "memory")
        {
            let mut c = base.to_srgba();
            let scale = self.active.fog as f32 / 100.;
            c.red = (c.red * scale * if self.active.contrast { 0.64 } else { 1. }).min(1.);
            c.green = (c.green * scale).min(1.);
            c.blue = (c.blue * scale * if self.active.contrast { 1.4 } else { 1. }).min(1.);
            return c.into();
        }
        base
    }
    pub fn hint(&self, w: &Widget, body: String) -> String {
        // Only translate known control hints. Never modify player text, item
        // names, journal entries, measurements, dates or save messages.
        if self.mapping.is_none()
            || !(matches!(
                w.text.as_str(),
                "가방 Tab"
                    | "지도 M"
                    | "일지 J"
                    | "@survival.tide"
                    | "@survival.hands"
                    | "@survival.keys"
                    | "@survival.status"
                    | "@survival.paused"
                    | "@survival.prompt"
            ) || w.text.starts_with("WASD 이동")
                || w.text.contains("/  Move"))
        {
            return body;
        }
        let mut out = String::with_capacity(body.len());
        let mut s = body.as_str();
        while !s.is_empty() {
            let n = s.bytes().take_while(u8::is_ascii_alphanumeric).count();
            if n == 0 {
                let ch = s.chars().next().unwrap();
                out.push(ch);
                s = &s[ch.len_utf8()..];
                continue;
            }
            let (word, tail) = s.split_at(n);
            s = tail;
            if word == "WASD" {
                out.push_str(&self.active.keys[..4].join("/"));
            } else if let Some(i) = LOGICAL.iter().position(|(k, _)| name(*k) == word) {
                out.push_str(&self.active.keys[i]);
            } else {
                out.push_str(word);
            }
        }
        out
    }
    pub fn font_size(&self, w: &Widget, body: &str) -> f32 {
        let requested = w.font_size * self.current().text as f32 / 100.;
        if body.is_empty()
            || (self.current().text == 100 && w.phase != MENU && self.mapping.is_none())
        {
            return w.font_size;
        }
        // Keep the authored click rectangle fixed. Limit large multi-line or
        // translated labels to whole pixel font sizes to avoid unbounded atlases.
        let longest = body
            .lines()
            .map(|s| {
                s.chars()
                    .map(|c| {
                        if c.is_whitespace() {
                            0.36
                        } else if c.is_ascii() {
                            0.65
                        } else {
                            1.02
                        }
                    })
                    .sum::<f32>()
            })
            .fold(1., f32::max);
        let columns = w.rect[2] * WIDTH as f32 * 0.955 / longest;
        let rows = w.rect[3] * HEIGHT as f32 / (body.lines().count().max(1) as f32 * 1.39);
        requested.min(columns.min(rows).floor().max(1.))
    }
    pub fn foreground(&self, w: &Widget, bg: &mut Color) -> Color {
        if !self.contrast() || matches!(w.phase.as_str(), MENU | "review") {
            return color(&w.color);
        }
        let c = bg.to_srgba();
        if c.alpha < 0.5 {
            return Color::WHITE;
        }
        if c.red * 0.25 + c.green * 0.64 + c.blue * 0.11 > 0.52 {
            *bg = color("#FFDF66");
            color("#051425")
        } else {
            *bg = if w.action.is_empty() {
                color("#061222F9")
            } else {
                color("#0C396A")
            };
            Color::WHITE
        }
    }
}

impl Buttons<'_> {
    fn test(&self, key: KeyCode, check: impl std::ops::Fn(KeyCode) -> bool) -> bool {
        let p = self.options.physical(key);
        check(p)
            || (p == ShiftLeft && check(ShiftRight))
            || (p == ControlLeft && check(ControlRight))
    }
    pub fn pressed(&self, key: KeyCode) -> bool {
        self.test(key, |k| self.raw.pressed(k))
    }
    pub fn just_pressed(&self, key: KeyCode) -> bool {
        self.test(key, |k| self.raw.just_pressed(k))
    }
}

#[derive(Default)]
pub(super) struct Toggles {
    dash: bool,
    crouch: bool,
    focus: bool,
}
impl Toggles {
    pub fn update(&mut self, dash: bool, crouch: bool, focus: bool, movement: &mut Controls) {
        if dash {
            self.dash = !self.dash;
            self.crouch = false;
            self.focus = false;
        } else if crouch || focus {
            self.dash = false;
            self.crouch ^= crouch;
            self.focus ^= focus;
        }
        movement.dash = self.dash;
        movement.crouch = self.crouch;
        movement.focus = self.focus;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(k: KeyCode) -> ButtonInput<KeyCode> {
        let mut b = ButtonInput::default();
        b.press(k);
        b
    }

    #[test]
    fn settings_save_separately_and_reopen_with_logical_hints() {
        let root = std::env::temp_dir().join(format!("rengine-settings-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("save.json");
        let mut prefs = Options::load(&root);
        assert!(prefs.mapping.is_none());
        assert!(prefs.handle(&press(F3), None, true, &path));
        prefs.handle(&press(Enter), None, true, &path);
        prefs.handle(&default(), Some("local.4"), true, &path);
        prefs.handle(&press(KeyF), None, true, &path);
        prefs.handle(&press(F3), None, true, &path);
        assert!(!prefs.opened() && !path.exists());
        let mut reloaded = Options::load(&root);
        assert_eq!(reloaded.active.text, 125);
        assert!(reloaded.keys(&press(KeyF)).just_pressed(KeyE));
        assert!(reloaded.keys(&press(KeyE)).pressed(KeyF));
        assert!(!reloaded.keys(&press(KeyE)).pressed(KeyE));
        let w = Widget {
            text: "@survival.prompt".into(),
            ..default()
        };
        assert_eq!(reloaded.hint(&w, "E   물 2 L   F".into()), "F   물 2 L   E");
        reloaded.handle(&press(F3), None, true, &path);
        reloaded.handle(&default(), Some("local.21"), true, &path);
        reloaded.handle(&press(Escape), None, true, &path);
        assert_eq!(reloaded.active, prefs.active);
        std::fs::write(root.join(FILE), b"{bad").unwrap();
        assert_eq!(Options::load(&root).active, Settings::default());
        std::fs::remove_file(root.join(FILE)).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn bindings_keep_aliases_and_reject_reserved_or_duplicate_keys() {
        let mut p = Options::default();
        assert!(p.keys(&press(ShiftRight)).pressed(ShiftLeft));
        assert!(p.keys(&press(ControlRight)).pressed(ControlLeft));
        assert!(p.active.bind(0, ControlRight));
        p.mapping = p.active.overrides();
        assert!(p.keys(&press(ControlRight)).pressed(KeyW));
        assert!(!p.keys(&press(ControlRight)).pressed(ControlLeft));
        for k in [F1, F3, F5, F9, Escape, Enter, KeyR, KeyK, ArrowLeft] {
            assert!(!p.active.bind(1, k));
        }
        p.active.keys[3] = "F5".into();
        assert!(p.active.mapping().is_none());
        p.active.keys[3] = "A".into();
        assert!(p.active.mapping().is_none());
    }

    #[test]
    fn large_labels_keep_one_hit_target_and_do_not_cover_neighbors() {
        let mut p = Options::default();
        let rows = Options::widgets(true);
        let buttons: Vec<_> = rows.iter().filter(|w| !w.action.is_empty()).collect();
        assert_eq!(buttons.len(), ROWS);
        for s in [100, 125, 150] {
            p.active.text = s;
            for w in &buttons {
                let [x, y, width, height] = w.rect;
                let point = [x + width * 0.5, y + height * 0.5];
                assert_eq!(
                    buttons
                        .iter()
                        .filter(|b| crate::live_frame::contains(b, point))
                        .count(),
                    1
                );
                assert_eq!(p.font_size(w, "배낭"), w.font_size * s as f32 / 100.);
            }
        }
        assert!(
            Options::widgets(false)
                .iter()
                .all(|w| w.action != "local.19")
        );
    }

    #[test]
    fn toggles_cancel_conflicting_stances() {
        let mut t = Toggles::default();
        let mut input = Controls::default();
        t.update(false, true, true, &mut input);
        t.update(false, false, false, &mut input);
        assert!(input.focus && input.crouch && !input.dash);
        t.update(true, false, false, &mut input);
        assert!(input.dash && !input.focus && !input.crouch);
        t.update(true, false, false, &mut input);
        assert!(!input.dash);
    }

    #[test]
    fn fog_brightness_only_changes_remembered_static_surfaces() {
        let mut p = Options::default();
        p.active.fog = 120;
        let mut actor = Actor {
            color: "#183C50".into(),
            tags: vec!["ground".into()],
            ..default()
        };
        let base = color(&actor.color);
        assert_eq!(p.actor_color(&actor), base);
        actor.tags.push("memory".into());
        assert!(p.actor_color(&actor).to_srgba().red > base.to_srgba().red);
        p.hear("growl");
        assert_eq!(p.caption(), None);
        p.active.captions = true;
        assert_eq!(p.caption(), None);
        p.hear("pump");
        assert_eq!(p.caption(), Some("펌프 소리"));
        p.clear_caption();
        assert_eq!(p.caption(), None);
    }
}
