use crate::{Result, assets, model::Game, motion, sim};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

fn color(s: &str) -> bool {
    matches!(s.len(), 7 | 9) && s.starts_with('#') && s[1..].bytes().all(|x| x.is_ascii_hexdigit())
}

pub fn check(root: &Path, g: &Game) -> Vec<String> {
    let mut errors = vec![];
    if let Err(e) = crate::space::check_bindings(g) {
        errors.push(e)
    }
    if g.version != 1 || g.title.trim().is_empty() {
        errors.push("expected version 1 and nonempty title".into())
    }
    if !matches!(
        g.mode.as_str(),
        "topdown" | "platformer" | "first_person" | "third_person"
    ) {
        errors.push(format!("mode {} unsupported", g.mode))
    }
    if !color(&g.background)
        || !(10.0..=150.).contains(&g.fov)
        || !(0.1..=10000.).contains(&g.view_height)
    {
        errors.push("invalid background, fov (10..150°), or view_height (0.1..10000)".into())
    }
    macro_rules! ids {
        ($list:ident) => {
            let mut seen = HashSet::new();
            for entry in &g.$list {
                if entry.id.trim().is_empty() || entry.id.len() > 128 || !seen.insert(&entry.id) {
                    errors.push(format!(
                        "{} missing/duplicate/long id {:?}",
                        stringify!($list),
                        entry.id
                    ));
                }
            }
        };
    }
    ids!(actors);
    ids!(prefabs);
    ids!(rigs);
    ids!(effects);
    ids!(assets);
    ids!(ui);
    ids!(scenarios);
    if g.scenarios.len() > 64 {
        errors.push("at most 64 additional scenarios".into())
    }
    let actors: HashMap<_, _> = g.actors.iter().map(|a| (a.id.as_str(), a)).collect();
    let catalog: HashMap<_, _> = g
        .assets
        .iter()
        .map(|a| (a.id.as_str(), a.kind.as_str()))
        .collect();
    if !g.music.is_empty() && catalog.get(g.music.as_str()) != Some(&"audio") {
        errors.push(format!("music requires audio {}", g.music))
    }
    for a in &g.assets {
        match assets::inspect(root, &a.path) {
            Ok((kind, hash, metadata))
                if a.kind == kind && a.hash == hash && a.metadata == metadata => {}
            Ok(_) => errors.push(format!("{} changed, import_asset required", a.id)),
            Err(e) => errors.push(format!("{} {e}", a.id)),
        }
    }
    for a in g.actors.iter().chain(&g.prefabs) {
        if !matches!(
            a.kind.as_str(),
            "player"
                | "goal"
                | "exit"
                | "vehicle"
                | "npc"
                | "pickup"
                | "solid"
                | "trigger"
                | "hazard"
                | "prop"
        ) {
            errors.push(format!("{} unknown actor kind {}", a.id, a.kind))
        }
        if !color(&a.color) || !matches!(a.shape.as_str(), "sphere" | "cylinder" | "box") {
            errors.push(format!("{} invalid shape or color", a.id))
        }
        if !a.asset.is_empty() {
            let kind = catalog.get(a.asset.as_str()).copied();
            if kind != Some("image") && !(kind == Some("model") && g.is_3d()) {
                errors.push(format!("{} missing/incompatible asset {}", a.id, a.asset))
            }
        }
        if !a.prefab.is_empty() && !g.prefabs.iter().any(|p| p.id == a.prefab) {
            errors.push(format!("{} missing prefab {}", a.id, a.prefab))
        }
        if a.size.iter().any(|x| !(0.0001..=1e6).contains(x)) || a.pos.iter().any(|x| x.abs() > 1e6)
        {
            errors.push(format!("{} invalid position or size", a.id))
        }
    }
    let mut finished = HashSet::new();
    for a in &g.actors {
        let mut node = a;
        let mut path = HashSet::new();
        while !node.parent.is_empty() && !finished.contains(&node.id) {
            if !path.insert(&node.id) {
                errors.push(format!("{} hierarchy cycle", node.id));
                break;
            }
            let Some(parent) = actors.get(node.parent.as_str()) else {
                errors.push(format!("{} missing parent {}", node.id, node.parent));
                break;
            };
            node = parent;
        }
        finished.extend(path);
    }
    for w in &g.ui {
        let [x, y, width, height] = w.rect;
        if x < 0.
            || y < 0.
            || width <= 0.
            || height <= 0.
            || x + width > 1.00001
            || y + height > 1.00001
            || !matches!(
                w.phase.as_str(),
                "title" | "playing" | "won" | "lost" | "all"
            )
            || !color(&w.color)
            || !color(&w.background)
            || !(1.0..=300.).contains(&w.font_size)
        {
            errors.push(format!(
                "{} invalid UI phase, color, font size or clipped rect {:?}",
                w.id, w.rect
            ))
        }
    }
    errors.extend(sim::validate(g));
    errors.extend(motion::validate(g));
    errors
}
pub fn ensure(root: &Path, game: &Game) -> Result<()> {
    let errors = check(root, game);
    if !errors.is_empty() {
        return Err(errors.join("\n").into());
    }
    Ok(())
}

pub fn complete(root: &Path, game: &Game) -> Result<sim::Snapshot> {
    ensure(root, game)?;
    let end = sim::replay(game)?;
    crate::evidence::scenarios(game)?;
    if end.phase != "won" || game.replay.steps.is_empty() {
        return Err("build requires a replay reaching won".into());
    }
    Ok(end)
}
