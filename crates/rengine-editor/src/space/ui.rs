use crate::{
    model::{Game, Widget},
    sim::{self, Snapshot},
};
pub(crate) fn contents(template: &str, game: &Game, s: &Snapshot) -> String {
    if let Some(text) = s.labels.get(template) {
        return text.clone();
    }
    let elapsed = s.elapsed as f32 / sim::HZ as f32;
    let seconds = if game.time_limit > 0. {
        (game.time_limit - elapsed).ceil().max(0.) as u32
    } else {
        elapsed as u32
    };
    let mut text = template.to_owned();
    for (key, value) in &s.vars {
        if text.contains('{') {
            text = text.replace(&format!("{{{key}}}"), &value.to_string());
        } else {
            break;
        }
    }
    text.replace("{score}", &s.score.to_string())
        .replace("{health}", &s.health.to_string())
        .replace("{goals}", &s.goals.to_string())
        .replace("{total}", &s.total.to_string())
        .replace("{time}", &seconds.to_string())
        .replace("{title}", &game.title)
        .replace("{message}", &s.message)
}

pub(crate) fn defaults(game: &Game) -> Vec<Widget> {
    if game.mechanic == "survival" {
        return sim::survival::widgets(game);
    }
    let mut widgets = vec![];
    let missing = |phase| !game.ui.iter().any(|w| w.phase == phase);
    let mut label =
        |phase: &str, text: &str, rect: [f32; 4], font: f32, fg: &str, bg: &str, action: &str| {
            widgets.push(Widget {
                phase: phase.into(),
                text: text.into(),
                rect,
                font_size: font,
                color: fg.into(),
                background: bg.into(),
                action: action.into(),
                ..Default::default()
            })
        };
    let controls = match game.mode.as_str() {
        "platformer" => "A D  /  Move       Space  /  Jump       E  /  Interact",
        "third_person" | "first_person" => {
            "W A S D  /  Move       Right drag  /  Look       E  /  Interact"
        }
        _ => "W A S D  /  Move       E  /  Interact",
    };
    for (phase, title, subtitle, button, action, accent) in [
        (
            "title",
            "{title}",
            controls,
            "ENTER     /     Play",
            "start",
            "#76f4ce",
        ),
        (
            "won",
            "Level complete",
            "Score   {score}       Objectives   {goals} / {total}",
            "R     /     Replay",
            "retry",
            "#76f4ce",
        ),
        (
            "lost",
            "Try again",
            "Score   {score}       Objectives   {goals} / {total}",
            "R     /     Retry",
            "retry",
            "#ffac88",
        ),
    ] {
        if !missing(phase) {
            continue;
        }
        label(phase, "", [0., 0., 1., 1.], 15., "#ffffff", "#06112394", "");
        label(
            phase,
            "",
            [0.18, 0.24, 0.64, 0.52],
            15.,
            "#ffffff",
            "#0c182df2",
            "",
        );
        label(
            phase,
            "",
            [0.47, 0.315, 0.06, 0.006],
            15.,
            "#ffffff",
            accent,
            "",
        );
        label(
            phase,
            title,
            [0.21, 0.345, 0.58, 0.14],
            48.,
            "#ffffff",
            "#00000000",
            "",
        );
        label(
            phase,
            subtitle,
            [0.2, 0.485, 0.60, 0.075],
            19.,
            "#bfccdf",
            "#00000000",
            "",
        );
        label(
            phase,
            button,
            [0.39, 0.605, 0.22, 0.078],
            22.,
            "#082134",
            accent,
            action,
        );
    }
    if missing("playing") {
        label(
            "playing",
            "HP   {health}       Score   {score}       Goals   {goals} / {total}",
            [0.026, 0.04, 0.37, 0.073],
            19.,
            "#ffffff",
            "#0c182de5",
            "",
        );
        label(
            "playing",
            "{time} s",
            [0.875, 0.04, 0.099, 0.073],
            20.,
            "#9cf7df",
            "#0c182de5",
            "",
        );
        label(
            "playing",
            "{message}",
            [0.19, 0.855, 0.62, 0.083],
            21.,
            "#ffffff",
            "#0c182dec",
            "",
        );
    }
    widgets
}
