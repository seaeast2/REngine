//! Replays for regressions and frame evidence are versioned with the playable data.
use crate::{Result, model::Game, package, project, sim, space, validate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    pub replay: sim::Replay,
    pub score: Option<i32>,
    pub health: Option<i32>,
    pub goals: Option<u32>,
    pub flags: Vec<String>,
    pub present: Vec<String>,
    pub absent: Vec<String>,
    pub widgets: Vec<String>,
}

pub fn scenarios(game: &Game) -> Result<Vec<Value>> {
    let mut results = vec![];
    for case in &game.scenarios {
        let mut scenario = game.clone();
        scenario.replay = case.replay.clone();
        let end = sim::replay(&scenario).map_err(|e| format!("scenario {} {e}", case.id))?;
        macro_rules! check {
            ($field:ident) => {
                if let Some(expected) = case.$field
                    && expected != end.$field
                {
                    return Err(format!(
                        "scenario {} at {} expected {} {}, observed {}",
                        case.id,
                        end.tick,
                        stringify!($field),
                        expected,
                        end.$field
                    )
                    .into());
                }
            };
        }
        check!(score);
        check!(health);
        check!(goals);
        for id in &case.flags {
            if !end.flags.contains(id) {
                return Err(format!("scenario {} missing flag {id}", case.id).into());
            }
        }
        for (ids, expected) in [(&case.present, true), (&case.absent, false)] {
            for id in ids {
                if game.actor(id).is_none() || end.actors.iter().any(|a| a.id == *id) != expected {
                    return Err(format!(
                        "scenario {} expected {id} present={expected} at tick {}",
                        case.id, end.tick
                    )
                    .into());
                }
            }
        }
        if !case.widgets.is_empty() {
            let view = space::observe(&scenario, &end);
            for id in &case.widgets {
                if !view["hud"].as_array().is_some_and(|items| {
                    items
                        .iter()
                        .any(|w| w["id"] == *id && w["clipped"] == false)
                }) {
                    return Err(format!(
                        "scenario {} missing or clipped HUD {id} at tick {}",
                        case.id, end.tick
                    )
                    .into());
                }
            }
        }
        results.push(json!({"id":case.id,"tick":end.tick,"phase":end.phase,"score":end.score,"goals":end.goals}));
    }
    Ok(results)
}

pub fn verify(root: &Path, revision: &str, game: &Game, args: &Value) -> Result<Value> {
    validate::ensure(root, game)?;
    let end = sim::replay(game)?;
    if end.phase != "won" {
        return Err("verify_game requires a winning replay".into());
    }
    let checks = scenarios(game)?;
    let mut ticks: Vec<u32> = if let Some(v) = args.get("ticks") {
        serde_json::from_value(v.clone())?
    } else {
        let win = end
            .events
            .iter()
            .find(|e| e.name == "won")
            .map_or(end.tick, |e| e.tick);
        vec![0, (win / 2).max(1), end.tick]
    };
    ticks.sort();
    ticks.dedup();
    if ticks.len() > 16 || ticks.is_empty() {
        return Err("expected 1..16 ticks".into());
    }
    let capture = args["capture"]
        .as_bool()
        .unwrap_or(cfg!(feature = "render"));
    let mut evidence = vec![];
    let mut captured = 0;
    let dir = project::safe_dir(root, ".rengine/evidence")?;
    for tick in ticks {
        let snapshot = sim::replay_at(game, tick)?;
        let view = space::observe(game, &snapshot);
        let mut record = json!({"tick":snapshot.tick,"phase":snapshot.phase,"goals":snapshot.goals,"score":snapshot.score,
            "hud":view["hud"],"revision":revision,"camera":view["camera"]});
        if capture {
            match package::capture(root, revision, tick, args.get("candidate").is_some()) {
                Ok(mut frame) => {
                    inspect_pixels(&mut frame, &view)?;
                    captured += 1;
                    record["frame"] = frame
                }
                Err(e) => record["capture_error"] = json!(e.to_string()),
            }
        }
        let path = dir.join(format!("{revision}-{tick}.json"));
        project::write(
            &path,
            &project::bytes(&json!({"observation":view,"record":record}))?,
        )?;
        record["observation"] = json!(std::path::absolute(path)?);
        evidence.push(record);
    }
    let status = if !capture {
        "skipped"
    } else if captured == evidence.len() {
        "captured"
    } else {
        "failed"
    };
    let failure = evidence.iter().find_map(|r| r.get("capture_error"));
    let report = json!({"revision":revision,"phase":end.phase,"tick":end.tick,"events":end.events,"capture_error":failure,
        "scenarios":checks,"capture_status":status,"observations":evidence});
    project::write(
        &dir.join(format!("{revision}.json")),
        &project::bytes(&report)?,
    )?;
    Ok(report)
}

/// Pixel evidence complements the projected HUD rectangles. Uniform pixels
/// indicate a missing label, but non-uniform pixels alone do not prove legibility.
pub fn inspect_pixels(frame: &mut Value, view: &Value) -> Result<()> {
    let image = image::open(crate::required(frame, "path")?)?.into_rgb8();
    frame["hud_warnings"] = json!(hud_warnings(&image, &view["hud"]));
    Ok(())
}

fn hud_warnings(image: &image::RgbImage, widgets: &Value) -> Vec<Value> {
    let mut issues = vec![];
    for w in widgets.as_array().into_iter().flatten() {
        if w["text"].as_str().is_none_or(|t| t.trim().is_empty()) {
            continue;
        }
        let Ok([x, y, width, height]) = serde_json::from_value::<[f32; 4]>(w["rect_px"].clone())
        else {
            continue;
        };
        // Stay away from rounded corners and antialiasing along the panel edge.
        let x0 = (x + width * 0.09).ceil() as u32;
        let y0 = (y + height * 0.15).ceil() as u32;
        let x1 = ((x + width * 0.91).floor() as u32).min(image.width());
        let y1 = ((y + height * 0.85).floor() as u32).min(image.height());
        let (mut lo, mut hi) = (255u32, 0u32);
        for row in y0..y1 {
            for col in x0..x1 {
                let [r, g, b] = image.get_pixel(col, row).0.map(u32::from);
                let luma = (54 * r + 183 * g + 19 * b) / 256;
                lo = lo.min(luma);
                hi = hi.max(luma);
            }
        }
        let span = hi.saturating_sub(lo);
        if span < 12 {
            issues.push(json!({"id":w["id"],"text":w["text"],"reason":"low_pixel_variation","luma_span":span}))
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    #[test]
    fn uniform_hud_is_flagged_even_with_valid_projection() {
        let mut pixels = image::RgbImage::new(120, 40);
        let hud = serde_json::json!([{"id":"clock","text":"12","rect_px":[0,0,120,40]}]);
        assert_eq!(super::hud_warnings(&pixels, &hud)[0]["id"], "clock");
        pixels.put_pixel(60, 20, image::Rgb([255; 3]));
        assert!(super::hud_warnings(&pixels, &hud).is_empty());
    }
}
