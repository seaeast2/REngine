//! Window input for a fixed orthographic camera. Aim is an absolute world
//! heading in replays, so playback never needs the original display or pointer.
use super::*;

pub(super) struct Input<'a> {
    pub keys: &'a access::Buttons<'a>,
    pub buttons: &'a ButtonInput<MouseButton>,
    pub window: &'a Window,
    pub moved: bool,
    pub wheel: f32,
    pub ui: &'a hud::Widgets,
}

impl Input<'_> {
    pub fn update(
        &self,
        view: &View,
        edge: &mut Controls,
        movement: &mut Controls,
        toggles: &mut access::Toggles,
    ) {
        use KeyCode::*;
        let pressed = |key| self.keys.pressed(key);
        let tap = |key| self.keys.just_pressed(key);
        let clicked = self.buttons.just_pressed(MouseButton::Left);
        let widget = clicked.then(|| self.ui.hit(view, self.window)).flatten();
        let shot = &view.snapshot;
        if shot.phase != "playing" {
            *toggles = default();
            *movement = default();
            if let Some(w) = widget {
                edge.button.clone_from(&w.action);
            }
            edge.start |= shot.phase == "title" && tap(Enter);
            edge.retry |=
                matches!(shot.phase.as_str(), "won" | "lost") && (tap(Enter) || tap(KeyR));
            return;
        }

        let panel = shot.vars.get("panel").is_some_and(|v| *v > 0);
        let paused = shot.vars.get("paused") == Some(&1);
        let cursor = self.window.cursor_position();
        // Static HUD regions must suppress aiming too, even if they have no action.
        let over_ui = self.ui.covers(view, self.window);
        let action = if let Some(w) = widget {
            Some(w.action.as_str())
        } else if tap(KeyP) {
            Some("pause")
        } else if tap(Escape) {
            Some("cancel")
        } else if paused {
            None
        } else if tap(Enter) || (clicked && !over_ui) {
            Some("confirm")
        } else if panel && self.wheel != 0. {
            Some(if self.wheel > 0. { "prev" } else { "next" })
        } else {
            [
                (Tab, "inventory"),
                (KeyM, "map"),
                (KeyJ, "journal"),
                (KeyF, "flashlight"),
                (KeyG, "drop"),
                (ArrowDown, "next"),
                (ArrowUp, "prev"),
            ]
            .into_iter()
            .find_map(|(key, name)| tap(key).then_some(name))
        };
        if let Some(name) = action {
            edge.button = name.to_owned();
        }
        if panel || paused || edge.button == "pause" {
            *toggles = default();
            *movement = default();
            edge.aim_yaw = None;
            return;
        }

        edge.rotate = (edge.rotate + i32::from(tap(KeyC)) - i32::from(tap(KeyQ))).clamp(-1, 1);
        if !over_ui && self.wheel != 0. {
            edge.zoom = if self.wheel > 0. { -1 } else { 1 };
        }
        edge.jump |= tap(Space);
        // Buffer a sub-tick press once. Held keys continue on every catch-up
        // tick, but E never also generates a second "interact" command.
        movement.hold = pressed(KeyE);
        if view.access.toggled() {
            toggles.update(
                tap(ShiftLeft),
                tap(ControlLeft),
                !over_ui && self.buttons.just_pressed(MouseButton::Right),
                movement,
            );
        } else {
            movement.dash = pressed(ShiftLeft);
            movement.crouch = pressed(ControlLeft);
            movement.focus = !over_ui && self.buttons.pressed(MouseButton::Right);
        }
        movement.turn = ((pressed(ArrowRight) as i32 - pressed(ArrowLeft) as i32) * 3) as f32;
        edge.hold |= movement.hold || tap(KeyE);
        edge.dash |= movement.dash;
        edge.crouch |= movement.crouch;
        edge.focus |= movement.focus;
        if over_ui || edge.rotate != 0 || edge.zoom != 0 || movement.turn != 0. {
            edge.aim_yaw = None;
        } else if self.moved {
            edge.aim_yaw = cursor
                .and_then(|p| crate::space::quarter_aim(&view.game, shot, p, self.window.size()));
        }
    }
}
