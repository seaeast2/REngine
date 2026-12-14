use crate::{
    Result, assets,
    model::{Actor, Game},
    motion, required,
};
use serde_json::{Value, json};
use std::path::Path;

pub const COLLECTIONS: &[&str] = &[
    "actors",
    "prefabs",
    "ui",
    "rigs",
    "effects",
    "assets",
    "scenarios",
];

fn collection<'a>(data: &'a mut Value, name: &str) -> Result<&'a mut Vec<Value>> {
    if !COLLECTIONS.contains(&name) {
        return Err(format!("unknown collection {name}").into());
    }
    data.get_mut(name)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| format!("missing array {name}").into())
}

fn change(data: &mut Value, cmd: &Value, op: &str) -> Result<()> {
    let name = cmd
        .get("collection")
        .map(|_| required(cmd, "collection"))
        .transpose()?;
    if name == Some("assets") && op != "remove" {
        return Err("use import_asset for assets".into());
    }
    if op == "add" {
        let value = cmd.get("value").ok_or("expected value")?;
        let array = collection(data, name.ok_or("expected collection")?)?;
        let id = required(value, "id")?;
        if array.iter().any(|v| v["id"] == id) {
            return Err(format!("duplicate id {id}").into());
        }
        array.push(value.clone());
        return Ok(());
    }
    let target = if let Some(name) = name {
        let array = collection(data, name)?;
        let id = required(cmd, "id")?;
        let i = array
            .iter()
            .position(|v| v["id"] == id)
            .ok_or_else(|| format!("missing {name}/{id}"))?;
        if op == "remove" {
            array.remove(i);
            return Ok(());
        }
        &mut array[i]
    } else {
        if op == "remove" || cmd.get("id").is_some() {
            return Err("expected collection".into());
        }
        data
    };
    let path = required(cmd, "path")?;
    if !path.starts_with('/') || name.is_none() && path.split('/').nth(1) == Some("assets") {
        return Err(format!("invalid or protected path {path}").into());
    }
    let value = cmd.get("value").ok_or("expected value")?.clone();
    // Optional settings are omitted from non-survival games on disk. Expand a
    // typed object here so a subsequent pointer can address any default field.
    if name.is_none() && op == "set" {
        if path == "/survival" {
            let settings: Option<crate::sim::survival::Settings> = serde_json::from_value(value)?;
            target["survival"] = json!(settings);
            return Ok(());
        }
        if path.starts_with("/survival/") && target["survival"].is_null() {
            target["survival"] = json!(crate::sim::survival::Settings::default());
        }
    }
    let field = target
        .pointer_mut(path)
        .ok_or_else(|| format!("unknown field {path}"))?;
    if op == "append" {
        field
            .as_array_mut()
            .ok_or("expected array at path")?
            .push(value);
    } else {
        *field = value;
    }
    Ok(())
}

fn prefab(data: &mut Value, cmd: &Value, op: &str) -> Result<()> {
    let name = required(cmd, "prefab")?;
    let template = collection(data, "prefabs")?
        .iter()
        .find(|v| v["id"] == name)
        .ok_or("missing prefab")?
        .clone();
    let old: Actor = serde_json::from_value(template)?;
    let actors = collection(data, "actors")?;
    if op == "sync_prefab" {
        let fields = cmd["fields"]
            .as_array()
            .ok_or("choose fields to propagate (array)")?;
        let from = serde_json::to_value(old)?;
        for field in fields {
            let key = field.as_str().ok_or("expected field name")?;
            if matches!(key, "id" | "prefab" | "parent" | "pos") || from.get(key).is_none() {
                return Err(format!("cannot propagate {key}").into());
            }
            for actor in actors.iter_mut().filter(|v| v["prefab"] == name) {
                actor[key] = from[key].clone();
            }
        }
        return Ok(());
    }
    let id = required(cmd, "id")?;
    let mut points = Vec::new();
    if op == "instantiate" {
        points.push(serde_json::from_value::<[f32; 3]>(cmd["pos"].clone())?);
    } else if op == "paint_grid" {
        let origin: [f32; 3] = serde_json::from_value(cmd["pos"].clone())?;
        let [w, h]: [u32; 2] = serde_json::from_value(cmd["count"].clone())?;
        let cell: [f32; 2] = serde_json::from_value(cmd["cell"].clone())?;
        if w == 0 || h == 0 || w as u64 * h as u64 > 4096 || cell.iter().any(|n| *n <= 0.) {
            return Err("grid requires 1..4096 cells and positive spacing".into());
        }
        let other = if cmd["plane"] == "xz" { 2 } else { 1 };
        for j in 0..h {
            for i in 0..w {
                let mut pos = origin;
                pos[0] += cell[0] * i as f32;
                pos[other] += cell[1] * j as f32;
                points.push(pos);
            }
        }
    } else {
        let path: Vec<[f32; 3]> = serde_json::from_value(cmd["points"].clone())?;
        let spacing: f32 = serde_json::from_value(cmd["spacing"].clone())?;
        if spacing < 0.001 || path.len() < 2 {
            return Err("scatter_path requires spacing >= 0.001 and at least two points".into());
        }
        let mut distance = 0.;
        for pair in path.windows(2) {
            let a = bevy::math::Vec3::from(pair[0]);
            let b = bevy::math::Vec3::from(pair[1]);
            let len = a.distance(b);
            if !len.is_finite() {
                return Err("path too long".into());
            }
            while distance < len {
                if points.len() >= 4096 {
                    return Err("too many path placements".into());
                }
                points.push(a.lerp(b, distance / len).to_array());
                distance += spacing;
            }
            distance -= len;
        }
        if points.is_empty() {
            return Err("empty path".into());
        }
    }
    for (i, pos) in points.into_iter().enumerate() {
        let mut actor = old.clone();
        actor.id = if op == "instantiate" {
            id.into()
        } else {
            format!("{id}-{i}")
        };
        actor.prefab = name.into();
        actor.pos = pos;
        if let Some(zone) = cmd.get("zone") {
            actor.zone = serde_json::from_value(zone.clone())?
        }
        actors.push(serde_json::to_value(actor)?);
    }
    Ok(())
}

fn apply_one(root: &Path, data: &mut Value, cmd: &Value) -> Result<()> {
    let op = required(cmd, "op")?;
    match op {
        "set" | "append" | "add" | "remove" => change(data, cmd, op)?,
        "instantiate" | "sync_prefab" | "paint_grid" | "scatter_path" => prefab(data, cmd, op)?,
        "terrain_grid" | "terrain_brush" | "road_spline" => {
            let mut game = serde_json::from_value(data.take())?;
            crate::terrain::edit(&mut game, cmd)?;
            *data = serde_json::to_value(game)?;
        }
        "import_asset" => {
            let asset = assets::import(root, serde_json::from_value(cmd["value"].clone())?)?;
            let list = collection(data, "assets")?;
            list.retain(|item| item["id"] != asset.id);
            list.push(serde_json::to_value(asset)?);
        }
        "extract_rig" => {
            let id = required(cmd, "asset")?;
            let asset = collection(data, "assets")?
                .iter()
                .find(|v| v["id"] == id && v["kind"] == "model")
                .ok_or("unknown GLB asset")?;
            let file = assets::local_file(root, required(asset, "path")?, "assets")?;
            let rig = motion::extract_rig(
                &std::fs::read(file)?,
                cmd["skin"].as_u64().unwrap_or(0) as usize,
                required(cmd, "id")?,
            )?;
            collection(data, "rigs")?.push(serde_json::to_value(rig)?);
        }
        "translate" => {
            let ids: Vec<String> = serde_json::from_value(cmd["ids"].clone())?;
            let by: [f32; 3] = serde_json::from_value(cmd["by"].clone())?;
            let snap = cmd["snap"].as_f64().unwrap_or(0.) as f32;
            if !snap.is_finite() || snap < 0. {
                return Err("invalid snap".into());
            }
            let actors = collection(data, "actors")?;
            for id in ids {
                let item = actors
                    .iter_mut()
                    .find(|v| v["id"] == id)
                    .ok_or_else(|| format!("no actor {id}"))?;
                let mut a: Actor = serde_json::from_value(item.clone())?;
                for p in std::iter::once(&mut a.pos).chain(a.path.iter_mut()) {
                    for i in 0..3 {
                        p[i] += by[i];
                        if snap > 0. {
                            p[i] = (p[i] / snap).round() * snap
                        }
                    }
                }
                *item = serde_json::to_value(a)?;
            }
        }
        _ => return Err(format!("unknown operation {op}").into()),
    }
    if data["actors"].as_array().is_some_and(|a| a.len() > 20_000) {
        return Err("actor limit 20000".into());
    }
    Ok(())
}

pub fn apply(root: &Path, game: &Game, operations: &Value) -> Result<Game> {
    let ops = operations.as_array().ok_or("operations must be an array")?;
    if ops.len() > 2048 {
        return Err("operation limit 2048".into());
    }
    let mut data = serde_json::to_value(game)?;
    data["mechanic"] = json!(game.mechanic);
    if data.get("scenarios").is_none() {
        data["scenarios"] = json!([])
    }
    for (index, cmd) in ops.iter().enumerate() {
        apply_one(root, &mut data, cmd).map_err(|e| format!("operations[{index}] {e}"))?;
        // Expand defaults immediately so the next command can address optional fields.
        if cmd["op"] == "add" {
            let name = required(cmd, "collection")?;
            let list = collection(&mut data, name)?;
            let entry = list.last_mut().unwrap();
            macro_rules! expand {
                ($ty:ty) => {
                    serde_json::to_value(serde_json::from_value::<$ty>(entry.clone())?)?
                };
            }
            *entry = match name {
                "actors" | "prefabs" => expand!(Actor),
                "ui" => expand!(crate::model::Widget),
                "scenarios" => expand!(crate::evidence::Scenario),
                "rigs" => expand!(motion::Rig),
                "effects" => expand!(motion::Effect),
                _ => unreachable!(),
            };
        }
    }
    Ok(serde_json::from_value(data)?)
}

pub fn diff(before: &Game, after: &Game) -> Value {
    let mut a = json!(before);
    let mut b = json!(after);
    a["mechanic"] = json!(before.mechanic);
    b["mechanic"] = json!(after.mechanic);
    a["survival"] = json!(before.survival);
    b["survival"] = json!(after.survival);
    a["scenarios"] = json!(before.scenarios);
    b["scenarios"] = json!(after.scenarios);
    let mut diff = json!({});
    for (key, v) in b.as_object().unwrap() {
        if a[key] == *v {
            continue;
        }
        if COLLECTIONS.contains(&key.as_str()) {
            let objects = |x: &Value| {
                x[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| (o["id"].as_str().unwrap().to_string(), o.clone()))
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            let old = objects(&a);
            let new = objects(&b);
            diff[key] = json!({"added":new.keys().filter(|k| !old.contains_key(*k)).collect::<Vec<_>>(),
                "removed":old.keys().filter(|k| !new.contains_key(*k)).collect::<Vec<_>>(),
                "modified":new.iter().filter(|(k,v)| old.get(*k).is_some_and(|prev|prev!=*v)).map(|(k,_)|k).collect::<Vec<_>>()});
        } else {
            diff[key] = json!({"before":a[key],"after":v})
        }
    }
    diff
}

#[cfg(test)]
mod survival_edits {
    use super::*;
    #[test]
    fn optional_settings_support_pointer_edits_replacement_and_removal() {
        let root = Path::new(".");
        let initial = Game::default();
        let settings = apply(
            root,
            &initial,
            &json!([
                {"op":"set","path":"/survival/angle","value":85},
                {"op":"set","path":"/survival/range","value":12}
            ]),
        )
        .unwrap();
        assert_eq!(settings.survival.as_ref().unwrap().angle, 85.);
        let edited = apply(
            root,
            &settings,
            &json!([
                {"op":"set","path":"/survival","value":{"days":7}},
                {"op":"set","path":"/survival/angle","value":100}
            ]),
        )
        .unwrap();
        assert_eq!(edited.survival.as_ref().unwrap().days, 7);
        assert!(
            apply(
                root,
                &edited,
                &json!([
                    {"op":"set","path":"/survival/bad_field","value":true}
                ])
            )
            .is_err()
        );
        let cleared = apply(
            root,
            &edited,
            &json!([{"op":"set","path":"/survival","value":null}]),
        )
        .unwrap();
        assert_eq!(diff(&edited, &cleared)["survival"]["before"]["days"], 7);
        assert!(cleared.survival.is_none());
        assert_eq!(diff(&initial, &cleared), json!({}));
    }
}
