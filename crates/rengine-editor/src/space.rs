//! Camera, projected bounds and collision probes shared by the renderer and headless editor.
use crate::{
    model::{Actor, Game},
    sim::Snapshot,
};
use bevy::prelude::{Quat, Transform, Vec2, Vec3};
use serde_json::{Value, json};
pub(crate) mod glb;
pub(crate) mod ui;
pub use glb::check_bindings;
pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;

/// Only the survival camera uses world-space zoom independent of player yaw.
pub(crate) fn quarter_height(snapshot: &Snapshot) -> f32 {
    snapshot
        .vars
        .get("zoom")
        .copied()
        .unwrap_or(18)
        .clamp(12, 28) as f32
}

pub(crate) fn camera_hidden(game: &Game, actor: &Actor) -> bool {
    (game.mode == "first_person" && actor.kind == "player")
        || (game.mechanic == "survival"
            && matches!(actor.kind.as_str(), "player" | "npc")
            && actor.tags.iter().any(|t| t == "anchor"))
}

pub fn game_camera(game: &Game, snapshot: &Snapshot) -> Transform {
    let Some(player) = snapshot.actors.iter().find(|a| a.kind == "player") else {
        return Transform::default();
    };
    let pos = Vec3::from_array(player.pos);
    if game.mechanic == "survival" {
        let angle = snapshot.vars.get("camera_yaw").copied().unwrap_or(45) as f32;
        let orientation = Quat::from_rotation_y(-angle.to_radians())
            * Quat::from_rotation_x(-38_f32.to_radians());
        let chest = pos + Vec3::Y * player.size[1] * 0.18;
        return Transform::from_translation(chest + orientation * Vec3::Z * 48.)
            .with_rotation(orientation);
    }
    let yaw = Quat::from_rotation_y(-snapshot.yaw.to_radians());
    let pitch = Quat::from_rotation_x(snapshot.pitch.to_radians());
    match game.mode.as_str() {
        "first_person" => Transform::from_translation(pos + Vec3::Y * player.size[1] * 0.30)
            .with_rotation(yaw * pitch),
        "third_person" => {
            let target = pos + Vec3::Y * player.size[1] * 0.30;
            let desired = pos + yaw * pitch * Vec3::new(0., 4., 7.);
            // Pull the camera in front of the nearest wall. Account for the near plane
            // so that the camera does not peek through a corner while turning.
            let t = snapshot
                .actors
                .iter()
                .filter(|a| a.kind == "solid")
                .filter_map(|a| hit(a, target, desired, Vec3::splat(0.24), 3))
                .fold(1f32, f32::min);
            Transform::from_translation(target.lerp(desired, t.max(0.01)))
                .looking_at(target, Vec3::Y)
        }
        _ if player.tags.iter().any(|t| t == "fixed_camera") => Transform::from_xyz(0., 0., 10.),
        _ => Transform::from_xyz(pos.x, pos.y, 10.0),
    }
}

/// Invert the same orthographic transform as the scene and the headless
/// observation. Use the walk plane under the player, never a hidden actor.
#[cfg(any(feature = "render", test))]
pub(crate) fn quarter_aim(
    game: &Game,
    snapshot: &Snapshot,
    cursor_px: Vec2,
    viewport: Vec2,
) -> Option<f32> {
    if game.mechanic != "survival" || !cursor_px.is_finite() || viewport.min_element() <= 0. {
        return None;
    }
    let player = snapshot.actors.iter().find(|a| a.kind == "player")?;
    let feet = Vec3::from_array(player.pos) - Vec3::Y * player.size[1] * 0.5;
    let camera = game_camera(game, snapshot);
    let pixel = (cursor_px - viewport * 0.5) * (quarter_height(snapshot) / viewport.y);
    let origin = camera.translation + camera.rotation * Vec3::new(pixel.x, -pixel.y, 0.);
    let direction = camera.rotation * Vec3::NEG_Z;
    let point = origin + direction * ((feet.y - origin.y) / direction.y);
    let delta = point - feet;
    (delta.x * delta.x + delta.z * delta.z > 0.25 * 0.25)
        .then(|| delta.x.atan2(-delta.z).to_degrees().rem_euclid(360.))
}

const NEAR: f32 = 0.05;
const SCREEN: Vec2 = Vec2::new(WIDTH as f32, HEIGHT as f32);

// Open slabs allow touching an adjacent floor/wall without blocking tangential travel.
// Inflating the obstacle by the moving body's half-size converts the sweep to a ray.
fn hit(a: &Actor, from: Vec3, to: Vec3, size: Vec3, dims: usize) -> Option<f32> {
    let delta = to - from;
    let offset = from - Vec3::from_array(a.pos);
    let radius = (size + Vec3::from_array(a.size)) * 0.5;
    let (mut near, mut far) = (0f32, 1f32);
    for k in 0..dims {
        if delta[k].abs() < 1e-6 {
            if offset[k].abs() >= radius[k] - 1e-4 {
                return None;
            }
        } else {
            let lo = (-radius[k] - offset[k]) / delta[k];
            let hi = (radius[k] - offset[k]) / delta[k];
            near = near.max(lo.min(hi));
            far = far.min(lo.max(hi));
            if near >= far {
                return None;
            }
        }
    }
    Some(near)
}

fn point(req: &Value, key: &str) -> crate::Result<Vec3> {
    let v: [f32; 3] =
        serde_json::from_value(req[key].clone()).map_err(|_| format!("{key} must be [x,y,z]"))?;
    let v = Vec3::from_array(v);
    if !v.is_finite() {
        return Err(format!("{key} must be finite").into());
    }
    Ok(v)
}

pub fn query(game: &Game, request: &Value) -> crate::Result<Value> {
    let dims = if game.is_3d() { 3 } else { 2 };
    let ignore = match request.get("ignore") {
        None => "",
        Some(Value::String(s)) if game.actor(s).is_some() => s,
        _ => return Err("ignore must identify an existing actor".into()),
    };
    let actors = game.actors.iter().filter(|a| a.id != ignore);
    let solids = actors.clone().filter(|a| a.kind == "solid");
    let mut result = json!({});
    if request.get("min").is_some() || request.get("max").is_some() {
        let lo = point(request, "min")?;
        let hi = point(request, "max")?;
        if (0..dims).any(|k| lo[k] > hi[k]) {
            return Err("min must not exceed max".into());
        }
        let ids: Vec<_> = actors
            .filter(|a| {
                (0..dims).all(|k| {
                    a.pos[k] - a.size[k] * 0.5 <= hi[k] && a.pos[k] + a.size[k] * 0.5 >= lo[k]
                })
            })
            .map(|a| &a.id)
            .collect();
        result["actors"] = json!(ids);
    }
    if request.get("ground").is_some() {
        let p = point(request, "ground")?;
        let floor = solids
            .clone()
            .filter_map(|a| {
                let y = a.pos[1] + a.size[1] * 0.5;
                (y <= p.y
                    && (p.x - a.pos[0]).abs() <= a.size[0] * 0.5
                    && (dims == 2 || (p.z - a.pos[2]).abs() <= a.size[2] * 0.5))
                    .then_some((&a.id, y))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        result["ground"] = json!(floor.map(|(id, y)| json!({"id":id,"height":y,"distance":p.y-y})));
    }
    if request.get("from").is_some() || request.get("to").is_some() || request.get("size").is_some()
    {
        let from = point(request, "from")?;
        let to = point(request, "to")?;
        let size = if request.get("size").is_some() {
            point(request, "size")?
        } else {
            Vec3::ZERO
        };
        if size.min_element() < 0. {
            return Err("size must be nonnegative".into());
        }
        let mut hits: Vec<_> = solids
            .filter_map(|a| hit(a, from, to, size, dims).map(|t| (&a.id, t)))
            .collect();
        hits.sort_by(|a, b| a.1.total_cmp(&b.1));
        result["clear"] = json!(hits.is_empty());
        result["hits"] = json!(
            hits.iter()
                .map(|(id, t)| json!({
                    "id":id,"fraction":t,"center":from.lerp(to,*t).to_array()
                }))
                .collect::<Vec<_>>()
        );
    }
    if result == json!({}) {
        return Err("supply min/max, from/to, or ground".into());
    }
    result["dimensions"] = json!(dims);
    result["method"] = json!("axis_aligned_authored_bounds");
    Ok(result)
}

fn rotation(a: &Actor, spatial: bool) -> Quat {
    if spatial {
        Quat::from_rotation_y(-a.yaw.to_radians())
    } else {
        Quat::from_rotation_z(a.yaw.to_radians())
    }
}

/// Clip all twelve box edges at the near plane before perspective division. A
/// large wall may cross the frustum even when every corner lies outside it.
fn bounds(
    game: &Game,
    camera: &Transform,
    a: &Actor,
    ortho_height: Option<f32>,
) -> Option<(Vec2, Vec2)> {
    let p = Vec3::from_array(a.pos);
    let r = rotation(a, game.is_3d());
    let half = Vec3::from_array(a.size) * 0.5;
    let view = camera.rotation.inverse();
    let corners: [Vec3; 8] = std::array::from_fn(|i| {
        let sign = |mask: usize| if i & mask != 0 { 1. } else { -1. };
        view * ((p - camera.translation) + r * (half * Vec3::new(sign(1), sign(2), sign(4))))
    });
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    let focal = 0.5 * SCREEN.y / (game.fov.to_radians() * 0.5).tan();
    let mut add = |v: Vec3| {
        let k = match ortho_height {
            Some(height) => SCREEN.y / height,
            None => focal / (-v.z).max(NEAR),
        };
        let pixel = SCREEN * 0.5 + Vec2::new(v.x, -v.y) * k;
        lo = lo.min(pixel);
        hi = hi.max(pixel);
    };
    for (i, &v) in corners.iter().enumerate() {
        if !game.is_3d() {
            add(v);
            continue;
        }
        if v.z > -NEAR {
            continue;
        }
        add(v);
        for axis in [1, 2, 4] {
            let b = corners[i ^ axis];
            if b.z > -NEAR {
                add(v.lerp(b, (-NEAR - v.z) / (b.z - v.z)));
            }
        }
    }
    lo.is_finite().then_some((lo, hi))
}

fn occlusion(game: &Game, camera: &Transform, actor: &Actor, solids: &[&Actor]) -> Value {
    let mut blockers = std::collections::BTreeMap::new();
    let center = Vec3::from_array(actor.pos);
    let size = Vec3::from_array(actor.size);
    let yaw = rotation(actor, game.is_3d());
    let mut clear = 0;
    for (u, v) in [(0., 0.), (-0.4, 0.4), (0.4, 0.4), (-0.4, -0.4), (0.4, -0.4)] {
        let p = center + yaw * (size * Vec3::new(u, v, 0.));
        let origin = if game.mechanic == "survival" {
            // Parallel rays originate at different places on the near plane.
            let back = camera.rotation * Vec3::Z;
            p + back * ((camera.translation - p).dot(back) - NEAR)
        } else if game.is_3d() {
            camera.translation
        } else {
            Vec3::new(p.x, p.y, p.z + 1.)
        };
        let first = solids
            .iter()
            .copied()
            .filter(|a| a.id != actor.id)
            .filter_map(|a| {
                if game.is_3d() {
                    hit(a, origin, p, Vec3::ZERO, 3).map(|t| (&a.id, t))
                } else if a.pos[2] > p.z && hit(a, p, p, Vec3::ZERO, 2).is_some() {
                    Some((&a.id, -a.pos[2]))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = first {
            *blockers.entry(id).or_insert(0) += 1;
        } else {
            clear += 1;
        }
    }
    json!({"samples":5,"clear":clear,"blockers":blockers,"fully_blocked":clear==0})
}

pub fn observe(game: &Game, snapshot: &Snapshot) -> Value {
    let camera = game_camera(game, snapshot);
    let ortho_height = if game.mechanic == "survival" {
        Some(quarter_height(snapshot))
    } else {
        (!game.is_3d()).then_some(game.view_height)
    };
    let solids: Vec<_> = snapshot
        .actors
        .iter()
        .filter(|a| a.kind == "solid")
        .collect();
    let objects: Vec<_> = snapshot
        .actors
        .iter()
        .map(|a| {
            let rect = bounds(game, &camera, a, ortho_height);
            let projected = rect.map(|(l, h)| [l.x, l.y, h.x - l.x, h.y - l.y]);
            let clipped =
                rect.is_some_and(|(l, h)| l.min_element() < 0. || (h - SCREEN).max_element() > 0.);
            let in_frame =
                rect.is_some_and(|(l, h)| h.min_element() > 0. && (SCREEN - l).min_element() > 0.);
            let hidden = camera_hidden(game, a);
            json!({"id":a.id,"kind":a.kind,"rect_px":projected,"behind_near_plane":rect.is_none(),
            "in_frame":in_frame && !hidden, "clipped":clipped, "camera_hidden":hidden,
            "occlusion":(in_frame && !hidden).then(||occlusion(game,&camera,a,&solids))})
        })
        .collect();
    let defaults = ui::defaults(game);
    let hud: Vec<_> = defaults
        .iter()
        .chain(&game.ui)
        .enumerate()
        .filter(|(_, w)| crate::live_frame::visible(w, snapshot))
        .filter_map(|(i, w)| {
            let text = ui::contents(&w.text, game, snapshot);
            if w.text == "{message}" && text.is_empty() {
                return None;
            }
            let id = if i < defaults.len() {
                format!("default.{i}")
            } else {
                w.id.clone()
            };
            let [x, y, width, height] = w.rect;
            let rect = [
                x * SCREEN.x,
                y * SCREEN.y,
                width * SCREEN.x,
                height * SCREEN.y,
            ];
            Some(json!({"id":id,"text":text,"rect_px":rect,"action":w.action,
                "clipped":x<0.||y<0.||x+width>1.||y+height>1.}))
        })
        .collect();
    json!({
        "camera":{"mode":game.mode,"position":camera.translation.to_array(),"rotation_xyzw":camera.rotation.to_array(),
        "vertical_fov_deg":ortho_height.is_none().then_some(game.fov),"view_height":ortho_height},
        "resolution":[WIDTH,HEIGHT],"observed_tick":snapshot.tick,"phase":snapshot.phase,
        "method":"projected_box_and_five_solid_rays","objects":objects,"hud":hud
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Simulation;

    fn stage() -> Game {
        Game {
            mode: "first_person".into(),
            title: "Room".into(),
            actors: vec![
                Actor {
                    id: "pilot".into(),
                    kind: "player".into(),
                    ..Default::default()
                },
                Actor {
                    id: "wall".into(),
                    kind: "solid".into(),
                    pos: [0., 0., -3.],
                    size: [3., 3., 1.],
                    ..Default::default()
                },
                Actor {
                    id: "floor".into(),
                    kind: "solid".into(),
                    pos: [0., -1., -4.],
                    size: [20., 1., 20.],
                    ..Default::default()
                },
                Actor {
                    id: "key".into(),
                    kind: "goal".into(),
                    pos: [0., 0., -6.],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn third_person_camera_stays_on_players_side_of_wall() {
        let mut stage = stage();
        stage.mode = "third_person".into();
        stage.actors[1].pos = [0., 1., 3.];
        let pose = game_camera(&stage, &Simulation::new(&stage).snapshot());
        assert!(pose.translation.z > 2. && pose.translation.z < 2.5);
        stage.actors[1].pos[0] = 4.;
        let pose = game_camera(&stage, &Simulation::new(&stage).snapshot());
        assert_eq!(pose.translation.z, 7.);
    }

    #[test]
    fn swept_box_detects_clearance_not_just_center_ray() {
        let stage = stage();
        let mut request = json!({"from":[1.8,0,0],"to":[1.8,0,-6],"ground":[2,2,0],
                               "min":[-1,0,-6],"max":[1,0,-5]});
        let result = query(&stage, &request).unwrap();
        assert_eq!(result["clear"], true);
        assert_eq!(result["ground"]["id"], "floor");
        assert_eq!(result["actors"], json!(["key"]));
        request["size"] = json!([1, 1, 1]);
        let result = query(&stage, &request).unwrap();
        assert_eq!(result["hits"][0]["id"], "wall");
        assert_eq!(result["hits"][0]["center"][2], -2.0);
        assert_eq!(result["hits"].as_array().unwrap().len(), 1);
        request["size"] = json!([-1, 1, 1]);
        assert!(query(&stage, &request).is_err());
    }

    #[test]
    fn camera_visibility_distinguishes_blocked_goal_and_offscreen_goal() {
        let mut stage = stage();
        let goal = |game: &Game| {
            let shot = observe(game, &Simulation::new(game).snapshot());
            shot["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == "key")
                .unwrap()
                .clone()
        };
        assert_eq!(goal(&stage)["occlusion"]["blockers"]["wall"], 5);
        stage.actors[1].pos[0] = 6.;
        assert_eq!(goal(&stage)["occlusion"]["clear"], 5);
        stage.actors[0].yaw = 180.;
        assert_eq!(goal(&stage)["in_frame"], false);
        assert!(goal(&stage)["rect_px"].is_null());
    }

    #[test]
    fn orthographic_scale_and_hud_share_capture_size() {
        let mut game = stage();
        game.mode = "topdown".into();
        game.view_height = 12.;
        game.ui.push(crate::model::Widget {
            phase: "title".into(),
            text: "{title} / {health}".into(),
            rect: [0., 0., 0.5, 0.5],
            ..Default::default()
        });
        let shot = observe(&game, &Simulation::new(&game).snapshot());
        let actor = shot["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == "pilot")
            .unwrap();
        assert_eq!(actor["rect_px"], json!([610., 330., 60., 60.]));
        assert_eq!(shot["hud"][0]["rect_px"], json!([0., 0., 640., 360.]));
        assert_eq!(shot["hud"][0]["text"], "Room / 3");
    }

    #[test]
    fn quarter_turns_and_zoom_round_trip_a_ground_target_independent_of_facing() {
        let mut game = stage();
        game.mode = "third_person".into();
        let mut s = Simulation::new(&game).snapshot();
        game.mechanic = "survival".into();
        let player = s.actors.iter_mut().find(|a| a.id == "pilot").unwrap();
        player.tags.push("anchor".into());
        player.pos = [2., 3., -1.];
        player.size[1] = 2.;
        let feet = Vec3::new(2., 2., -1.);
        let key = s.actors.iter_mut().find(|a| a.id == "key").unwrap();
        key.pos = (feet + Vec3::X * 4.).to_array();
        let center = |v: &Value| {
            let r = |i: usize| v["rect_px"][i].as_f64().unwrap() as f32;
            Vec2::new(r(0) + r(2) * 0.5, r(1) + r(3) * 0.5)
        };
        for angle in [45, 135, 225, 315] {
            s.vars.insert("camera_yaw".into(), angle);
            let camera = game_camera(&game, &s);
            s.yaw += 90.;
            assert_eq!(game_camera(&game, &s), camera);
            for height in [12, 18, 28] {
                s.vars.insert("zoom".into(), height);
                let shot = observe(&game, &s);
                assert!(shot["camera"]["vertical_fov_deg"].is_null());
                assert_eq!(shot["camera"]["view_height"].as_f64(), Some(height as f64));
                let objects = shot["objects"].as_array().unwrap();
                let anchor = objects.iter().find(|a| a["id"] == "pilot").unwrap();
                assert_eq!(anchor["camera_hidden"], true);
                let key = objects.iter().find(|a| a["id"] == "key").unwrap();
                let p = center(key);
                for scale in [1., 1.5] {
                    let aim = quarter_aim(&game, &s, p * scale, SCREEN * scale).unwrap();
                    assert!((aim - 90.).abs() < 0.001);
                }
                let local = camera.rotation.inverse() * (feet - camera.translation);
                let dead = SCREEN * 0.5 + Vec2::new(local.x, -local.y) * SCREEN.y / height as f32;
                assert_eq!(quarter_aim(&game, &s, dead, SCREEN), None);
            }
        }
    }
}
