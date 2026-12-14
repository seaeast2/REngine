//! Read-only inspection shares ids, world positions and camera projection with play.
use super::*;

const ROWS: usize = 13;
const ROW_TOP: f32 = 0.22;
const ROW_HEIGHT: f32 = 0.048;

pub(super) struct Review {
    focus: Vec3,
    yaw: f32,
    pitch: f32,
    pub zoom: f32,
    filter: String,
    typing: bool,
    rows: Vec<(usize, usize)>,
    selected: usize,
}

impl Review {
    pub fn new(game: &Game) -> Self {
        let mut panel = Self {
            focus: Vec3::ZERO,
            yaw: 0.65,
            pitch: 0.54,
            zoom: 1.,
            filter: String::new(),
            typing: false,
            rows: vec![],
            selected: 0,
        };
        panel.search(game);
        if let Some(row) = panel
            .rows
            .iter()
            .position(|&(i, _)| game.actors[i].kind == "player")
        {
            panel.select(game, row);
        }
        panel
    }

    /// Frame an exact diagnostic id without hiding its siblings in the hierarchy.
    pub fn focus_id(&mut self, game: &Game, id: &str) -> Result<(), String> {
        let row = self
            .rows
            .iter()
            .position(|&(i, _)| game.actors[i].id == id)
            .ok_or_else(|| format!("unknown review actor {id}"))?;
        self.select(game, row);
        let actor = &game.actors[self.rows[row].0];
        let size = Vec3::from_array(actor.size);
        self.zoom = if game.is_3d() {
            size.length().max(1.4) * 1.4 / (14. * (game.fov.to_radians() * 0.5).tan())
        } else {
            size.truncate().max_element().max(1.4) * 2.8 / game.view_height
        }
        .clamp(0.04, 100.);
        Ok(())
    }

    fn search(&mut self, game: &Game) {
        let needle = self.filter.to_lowercase();
        let mut children = BTreeMap::<&str, Vec<usize>>::new();
        for (i, a) in game.actors.iter().enumerate() {
            children.entry(&a.parent).or_default().push(i);
        }
        let mut stack: Vec<_> = children
            .get("")
            .into_iter()
            .flatten()
            .rev()
            .map(|i| (*i, 0))
            .collect();
        let mut visited = BTreeSet::new();
        self.rows.clear();
        while let Some((i, depth)) = stack.pop() {
            if !visited.insert(i) {
                continue;
            }
            let actor = &game.actors[i];
            if needle.is_empty()
                || [
                    &actor.id,
                    &actor.kind,
                    &actor.zone,
                    &actor.asset,
                    &actor.prefab,
                ]
                .into_iter()
                .chain(&actor.tags)
                .any(|s| s.to_lowercase().contains(&needle))
            {
                self.rows.push((i, depth));
            }
            if let Some(kids) = children.get(actor.id.as_str()) {
                stack.extend(kids.iter().rev().map(|i| (*i, depth + 1)));
            }
        }
        self.select(game, 0);
    }

    fn actor<'a>(&self, game: &'a Game) -> Option<&'a Actor> {
        self.rows.get(self.selected).map(|&(i, _)| &game.actors[i])
    }

    fn select(&mut self, game: &Game, row: usize) {
        self.selected = row.min(self.rows.len().saturating_sub(1));
        if let Some(a) = self.actor(game) {
            self.focus = Vec3::from_array(a.pos);
        }
    }

    fn first(&self) -> usize {
        self.selected / ROWS * ROWS
    }

    pub fn camera(&self, spatial: bool) -> Transform {
        if !spatial {
            return Transform::from_xyz(self.focus.x, self.focus.y, 10.);
        }
        let rotation = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-self.pitch);
        Transform::from_translation(self.focus + rotation * Vec3::Z * 14. * self.zoom)
            .with_rotation(rotation)
    }

    pub fn label(&self, game: &Game, w: &Widget, bg: &mut Color) -> String {
        match w.id.as_str() {
            "search" => {
                let prompt = if self.typing { "|" } else { "" };
                if self.filter.is_empty() && !self.typing {
                    "/    Search id, tag, kind".into()
                } else {
                    format!("/    {}{}", self.filter, prompt)
                }
            }
            "tree" => format!(
                "HIERARCHY     {} / {}",
                if self.rows.is_empty() {
                    0
                } else {
                    self.selected + 1
                },
                self.rows.len()
            ),
            "details" => {
                let Some(a) = self.actor(game) else {
                    return "No matching actors".into();
                };
                let [x, y, z] = a.pos;
                let [sx, sy, sz] = a.size;
                let text = |s: &str| {
                    if s.is_empty() {
                        "-".into()
                    } else {
                        s.to_owned()
                    }
                };
                format!(
                    "{}\n{}    /    {}\n\nPOSITION\n{x:.2}   {y:.2}   {z:.2}\n\nSIZE\n{sx:.2}   {sy:.2}   {sz:.2}\n\nYAW     {:.1}°\n\nParent     {}\nZone        {}\nPrefab     {}\nAsset       {}\nRig           {}\nClip          {}\nEffect       {}\n\n{}",
                    a.id,
                    a.kind,
                    a.shape,
                    a.yaw,
                    text(&a.parent),
                    text(&a.zone),
                    text(&a.prefab),
                    text(&a.asset),
                    text(&a.rig),
                    text(&a.clip),
                    text(&a.effect),
                    a.tags.join("   ")
                )
            }
            _ if w.id.starts_with("row") => {
                let row = self.first() + w.id[3..].parse::<usize>().unwrap_or_default();
                if let Some(&(i, depth)) = self.rows.get(row) {
                    if row == self.selected {
                        *bg = color("#176c69");
                    }
                    format!("{}{}", "    ".repeat(depth.min(4)), game.actors[i].id)
                } else {
                    String::new()
                }
            }
            _ => w.text.clone(),
        }
    }
}

pub(super) fn panels() -> Vec<Widget> {
    let mut widgets = vec![];
    let mut panel = |id: &str, text: &str, rect: [f32; 4], font_size: f32, fg: &str, bg: &str| {
        widgets.push(Widget {
            id: id.into(),
            text: text.into(),
            phase: "review".into(),
            rect,
            font_size,
            color: fg.into(),
            background: bg.into(),
            ..default()
        })
    };
    panel(
        "bar",
        "REngine   /   SCENE                      Tab    Select        /    Search        Right drag    Camera        Wheel    Zoom        F1    Play",
        [0., 0., 1., 0.072],
        17.,
        "#d0eded",
        "#0b1727",
    );
    panel(
        "tree",
        "",
        [0.012, 0.095, 0.205, 0.052],
        15.,
        "#83ebcd",
        "#102037f5",
    );
    panel(
        "search",
        "",
        [0.012, 0.156, 0.205, 0.052],
        15.,
        "#aed0ed",
        "#1a324bf5",
    );
    for i in 0..ROWS {
        panel(
            &format!("row{i}"),
            "",
            [
                0.012,
                ROW_TOP + ROW_HEIGHT * i as f32,
                0.205,
                ROW_HEIGHT - 0.002,
            ],
            16.,
            "#eff6ff",
            "#102037f5",
        );
    }
    panel(
        "inspector",
        "INSPECTOR",
        [0.783, 0.095, 0.205, 0.052],
        15.,
        "#83ebcd",
        "#102037f5",
    );
    panel(
        "details",
        "",
        [0.783, 0.156, 0.205, 0.696],
        16.,
        "#eff6ff",
        "#102037f5",
    );
    widgets
}

pub(super) fn navigate(
    mut view: ResMut<View>,
    mut session: ResMut<Session>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    wheel: Res<AccumulatedMouseScroll>,
    mut events: MessageReader<KeyboardInput>,
    window: Single<&Window>,
    lens: Single<(&Camera, &GlobalTransform), With<Lens>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !session.editable || view.access.opened() {
        return;
    }
    if keys.just_pressed(KeyCode::F1) {
        view.review = if view.review.is_none() {
            Some(Review::new(&view.game))
        } else {
            None
        };
        session.input = default();
        return;
    }
    let view = &mut *view;
    let Some(panel) = &mut view.review else {
        return;
    };
    let game = &view.game;
    if keys.just_pressed(KeyCode::Escape) {
        if panel.typing || !panel.filter.is_empty() {
            panel.filter.clear();
            panel.typing = false;
            panel.search(game);
        } else {
            exit.write(AppExit::Success);
        }
    }
    if keys.just_pressed(KeyCode::Slash) {
        panel.typing = true;
    }
    for event in events.read() {
        if !panel.typing || !event.state.is_pressed() {
            continue;
        }
        match event.key_code {
            KeyCode::Slash => continue,
            KeyCode::Enter => {
                panel.typing = false;
                continue;
            }
            KeyCode::Backspace => {
                panel.filter.pop();
            }
            _ => {
                if let Some(s) = &event.text
                    && panel.filter.len() < 96
                {
                    panel.filter.extend(s.chars().filter(|c| !c.is_control()));
                } else {
                    continue;
                }
            }
        }
        panel.search(game);
    }
    if (keys.just_pressed(KeyCode::Tab)
        || keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::ArrowUp))
        && !panel.rows.is_empty()
    {
        let n = panel.rows.len();
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.just_pressed(KeyCode::ArrowUp);
        panel.select(game, (panel.selected + if shift { n - 1 } else { 1 }) % n);
    }
    panel.zoom = (panel.zoom * (-wheel.delta.y.clamp(-4., 4.) * 0.12).exp()).clamp(0.04, 100.);
    if buttons.pressed(MouseButton::Right) {
        if game.is_3d() {
            panel.yaw -= motion.delta.x * 0.007;
            panel.pitch = (panel.pitch + motion.delta.y * 0.007).clamp(-1.50, 1.50);
        } else {
            panel.focus += Vec3::new(-motion.delta.x, motion.delta.y, 0.)
                * (panel.zoom * game.view_height / window.height().max(1.));
        }
    }
    if buttons.just_pressed(MouseButton::Left)
        && let Some(cursor) = window.cursor_position()
    {
        let p = cursor / window.size();
        if (0.012..0.217).contains(&p.x) && (0.156..0.208).contains(&p.y) {
            panel.typing = true;
        } else if (0.012..0.217).contains(&p.x)
            && (ROW_TOP..ROW_TOP + ROWS as f32 * ROW_HEIGHT).contains(&p.y)
        {
            let row = panel.first() + ((p.y - ROW_TOP) / ROW_HEIGHT) as usize;
            if row < panel.rows.len() {
                panel.select(game, row);
            }
        } else if (0.217..0.783).contains(&p.x) && p.y > 0.072 {
            let (camera, pose) = *lens;
            if let Ok(ray) = camera.viewport_to_world(pose, cursor)
                && let Some((row, _)) = panel
                    .rows
                    .iter()
                    .enumerate()
                    .filter_map(|(row, &(i, _))| {
                        intersection(&game.actors[i], &ray, game.is_3d()).map(|t| (row, t))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
            {
                panel.select(game, row);
            }
        }
    }
}

// Pick in the actor's local box, matching its yaw. 2D uses authored depth for z sorting.
fn intersection(actor: &Actor, ray: &Ray3d, spatial: bool) -> Option<f32> {
    let a = actor.yaw.to_radians();
    let inv = if spatial {
        Quat::from_rotation_y(a)
    } else {
        Quat::from_rotation_z(-a)
    };
    let origin = inv * (ray.origin - Vec3::from_array(actor.pos));
    let dir = inv * ray.direction.as_vec3();
    let mut half = Vec3::from_array(actor.size) * 0.5;
    if !spatial {
        half.z = 0.001;
    }
    let (mut near, mut far) = (0f32, f32::INFINITY);
    for k in 0..3 {
        if dir[k].abs() < 1e-6 {
            if origin[k].abs() > half[k] {
                return None;
            }
        } else {
            let t0 = (-half[k] - origin[k]) / dir[k];
            let t1 = (half[k] - origin[k]) / dir[k];
            near = near.max(t0.min(t1));
            far = far.min(t0.max(t1));
        }
    }
    (near <= far).then_some(near)
}

pub(super) fn outline(view: Res<View>, mut gizmos: Gizmos) {
    let Some(a) = view.review.as_ref().and_then(|r| r.actor(&view.game)) else {
        return;
    };
    let size = Vec3::from_array(a.size);
    let pos = Vec3::from_array(a.pos);
    let c = color("#8cffd9");
    if view.spatial() {
        gizmos.cube(
            Transform::from_translation(pos)
                .with_scale(size * 1.01)
                .with_rotation(Quat::from_rotation_y(-a.yaw.to_radians())),
            c,
        );
    } else {
        gizmos.rect_2d(
            Isometry2d::new(pos.truncate(), Rot2::radians(a.yaw.to_radians())),
            size.truncate() * 1.03,
            c,
        );
    }
    let mut prev = pos;
    for point in &a.path {
        let p = Vec3::from_array(*point);
        if view.spatial() {
            gizmos.line(prev, p, c);
        } else {
            gizmos.line_2d(prev.truncate(), p.truncate(), c);
        }
        prev = p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hierarchy_search_preserves_ids_and_parent_order() {
        let mut game = Game::default();
        game.actors = vec![
            Actor {
                id: "b".into(),
                parent: "a".into(),
                tags: vec!["reward".into()],
                ..default()
            },
            Actor {
                id: "a".into(),
                ..default()
            },
        ];
        let mut r = Review::new(&game);
        assert_eq!(r.rows, vec![(1, 0), (0, 1)]);
        r.filter = "REWARD".into();
        r.search(&game);
        assert_eq!(r.actor(&game).unwrap().id, "b");
    }

    #[test]
    fn focus_id_frames_selection_without_filtering_siblings() {
        let mut game = Game::default();
        game.actors = vec![
            Actor {
                id: "a".into(),
                ..default()
            },
            Actor {
                id: "ab".into(),
                pos: [5., -2., 0.],
                ..default()
            },
        ];
        let mut r = Review::new(&game);
        r.focus_id(&game, "ab").unwrap();
        assert_eq!(r.actor(&game).unwrap().id, "ab");
        assert_eq!(r.camera(false).translation, Vec3::new(5., -2., 10.));
        assert_eq!(r.rows.len(), 2);
        assert!(r.focus_id(&game, "missing").is_err());
    }

    #[test]
    fn parallel_pick_rejects_outside_ray() {
        let ray = Ray3d::new(Vec3::Z * 2., Dir3::NEG_Z);
        let mut actor = Actor::default();
        assert_eq!(intersection(&actor, &ray, true), Some(1.5));
        actor.pos[0] = 2.;
        assert_eq!(intersection(&actor, &ray, true), None);
    }
}
