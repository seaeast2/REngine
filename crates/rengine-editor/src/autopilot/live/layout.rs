//! Quantifiable UI problems in phases the player actually saw. Exclude
//! intentionally transparent panels, repeated bindings and inactive views.
use super::*;
use crate::model::Widget;
use std::collections::BTreeSet;

fn luminance(color: &str) -> Option<f32> {
    let raw = color.strip_prefix('#')?;
    if !raw.is_ascii() || !(raw.len() == 6 || (raw.len() == 8 && raw.ends_with("ff"))) {
        return None;
    }
    let mut l = 0.;
    for (i, weight) in [0.2126, 0.7152, 0.0722].into_iter().enumerate() {
        let c = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).ok()? as f32 / 255.;
        l += weight
            * if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
    }
    Some(l)
}

fn collides(a: &Widget, b: &Widget) -> bool {
    if a.id == b.id
        || a.action.is_empty()
        || b.action.is_empty()
        || a.action == b.action
        || (a.phase != "all" && b.phase != "all" && a.phase != b.phase)
    {
        return false;
    }
    let [x, y, w, h] = a.rect;
    let [u, v, s, t] = b.rect;
    let area = ((x + w).min(u + s) - x.max(u)).max(0.) * ((y + h).min(v + t) - y.max(v)).max(0.);
    area > 0.2 * (w * h).min(s * t)
}

#[derive(Default)]
pub(super) struct Audit {
    pub keys: BTreeSet<(String, String)>,
    pub findings: Vec<Value>,
    pub fixes: Vec<Value>,
}

pub(super) fn audit(game: &Game, seen: &BTreeSet<String>) -> Audit {
    let mut out = Audit::default();
    let mut ui = game.ui.clone();
    for (index, w) in game.ui.iter().enumerate() {
        if w.phase != "all" && !seen.contains(&w.phase) {
            continue;
        }
        if !w.text.trim().is_empty()
            && let (Some(bg), Some(fg)) = (luminance(&w.background), luminance(&w.color))
        {
            let ratio = (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05);
            if ratio < 2.0 {
                let color = if bg > 0.18 { "#000000" } else { "#ffffff" };
                out.keys.insert((w.id.clone(), String::new()));
                out.findings.push(json!({"kind":"text_contrast","id":w.id,"phase":w.phase,"rect":w.rect,"ratio":ratio}));
                if out.fixes.len() < 8 {
                    out.fixes.push(json!({"op":"set","collection":"ui","id":w.id,"path":"/color","value":color}));
                }
            }
        }
        if w.action.is_empty() {
            continue;
        }
        let mut collision = false;
        for other in game
            .ui
            .iter()
            .take(index)
            .filter(|a| collides(w, a) && (a.phase == "all" || seen.contains(&a.phase)))
        {
            collision = true;
            out.keys.insert((w.id.clone(), other.id.clone()));
            if out.findings.len() < 64 {
                out.findings.push(json!({"kind":"overlapping_buttons","id":w.id,"other":other.id,"phase":w.phase,"rect":w.rect,"other_rect":other.rect}));
            }
        }
        if !collision || out.fixes.len() >= 8 {
            continue;
        }
        // The later control is displaced only to an adjacent vacant slot.
        // Keep action, text, phase and dimensions fixed.
        let [x, y, width, height] = w.rect;
        let mut next = w.clone();
        for (dx, dy) in [
            (0., height + 0.018),
            (0., -height - 0.018),
            (width + 0.012, 0.),
            (-width - 0.012, 0.),
        ] {
            next.rect = [x + dx, y + dy, width, height];
            if dx.abs() > 0.35
                || dy.abs() > 0.35
                || x + dx < 0.
                || y + dy < 0.
                || x + dx + width > 1.
                || y + dy + height > 1.
            {
                continue;
            }
            if ui.iter().any(|v| {
                if v.id == w.id
                    || (v.phase != "all" && next.phase != "all" && next.phase != v.phase)
                {
                    return false;
                }
                let [l, t, a, b] = v.rect;
                x + dx < l + a && x + dx + width > l && y + dy < t + b && y + dy + height > t
            }) {
                continue;
            }
            ui[index].rect = next.rect;
            out.fixes.push(
                json!({"op":"set","collection":"ui","id":w.id,"path":"/rect","value":next.rect}),
            );
            break;
        }
    }
    out.findings.truncate(64);
    out
}

#[test]
fn repair_must_resolve_a_visible_problem_and_preserve_button_bindings() {
    let mut g = Game::default();
    let a = Widget {
        id: "a".into(),
        text: "OK".into(),
        action: "go".into(),
        rect: [0.3, 0.2, 0.2, 0.1],
        color: "#eeeeee".into(),
        background: "#eeeeee".into(),
        ..Default::default()
    };
    g.ui = vec![
        a.clone(),
        Widget {
            id: "b".into(),
            action: "back".into(),
            color: "#000000".into(),
            ..a
        },
    ];
    assert!(audit(&g, &BTreeSet::from(["won".into()])).keys.is_empty());
    let phases = BTreeSet::from(["playing".into()]);
    let result = audit(&g, &phases);
    assert_eq!(result.keys.len(), 2);
    let improved = crate::edit::apply(Path::new("."), &g, &json!(result.fixes)).unwrap();
    assert!(audit(&improved, &phases).keys.is_empty());
    assert_eq!(improved.ui[1].action, "back");
}
