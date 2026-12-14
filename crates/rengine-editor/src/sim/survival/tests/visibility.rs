use super::*;

fn actor(id: &str, code: &str, kind: &str, at: [f32; 3], size: [f32; 3]) -> Actor {
    Actor {
        id: id.into(),
        kind: kind.into(),
        pos: at,
        size,
        tags: vec![code.into()],
        ..Default::default()
    }
}

fn game(actors: impl IntoIterator<Item = Actor>) -> Simulation {
    let mut game = Game {
        mode: "third_person".into(),
        mechanic: "survival".into(),
        health: 100,
        view_height: 18.,
        speed: 2.4,
        survival: Some(Settings {
            days: 0,
            night: false,
            ..Default::default()
        }),
        actors: vec![actor(
            "hero",
            "I06",
            "player",
            [0., 0.9, 0.],
            [0.65, 1.8, 0.65],
        )],
        ..Default::default()
    };
    game.actors.extend(actors);
    let mut sim = Simulation::new(&game);
    sim.step(&Controls {
        start: true,
        ..Default::default()
    });
    sim
}

// Check rendered geometry independently with single-ray queries, including
// edges and the interior. Neither anonymous slices nor body parts may appear
// as separate entities in the public player observation.
fn checked(sim: &Simulation, id: &str) -> Vec<Actor> {
    let s = sim.state.survival.as_ref().unwrap();
    let c = s.cone(sim);
    let frame = sim.snapshot();
    let observation = observation(&frame);
    let visible = observation["visible"].as_array().unwrap();
    assert!(
        visible
            .iter()
            .all(|a| !a["id"].as_str().unwrap().starts_with("@part/"))
    );
    let belongs = |name: &str| {
        name == id
            || name
                .strip_prefix(id)
                .is_some_and(|tail| tail.starts_with('/'))
    };
    let pieces: Vec<_> = frame
        .actors
        .into_iter()
        .filter(|a| {
            let name =
                a.id.strip_prefix("@part/")
                    .and_then(|s| s.split_once('/'))
                    .map_or(a.id.as_str(), |(_, name)| name);
            belongs(name)
        })
        .collect();
    assert_eq!(
        visible
            .iter()
            .filter(|a| belongs(a["id"].as_str().unwrap()))
            .count(),
        usize::from(!pieces.is_empty())
    );
    assert_eq!(
        pieces.iter().filter(|a| a.id == id).count(),
        usize::from(!pieces.is_empty())
    );
    for a in &pieces {
        if a.id.starts_with("@part/") {
            assert!(a.tags.is_empty() && a.kind == "prop");
        }
        let back = -flat(dir(a.yaw));
        let right = Vec3::new(back.z, 0., -back.x);
        for x in [-0.5, -0.25, 0., 0.25, 0.5] {
            for y in [-0.5, 0., 0.5] {
                for z in [-0.5, 0., 0.5] {
                    let p = pos(a)
                        + right * (x * a.size[0])
                        + Vec3::Y * (y * a.size[1])
                        + back * (z * a.size[2]);
                    assert!(c.sees(&s.scene, p, id), "leak {} at {p:?}", a.id);
                }
            }
        }
    }
    pieces
}

#[test]
fn small_visible_pickup_is_intact_and_keeps_the_original_interaction() {
    let mut pickup = actor("bottle", "W03", "prop", [0.1, 1.18, -0.8], [0.1, 0.22, 0.1]);
    pickup.tags.extend(["interactive".into(), "item".into()]);
    pickup.shape = "cylinder".into();
    let sim = game([pickup.clone()]);
    let parts = checked(&sim, "bottle");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].size, pickup.size);
    assert_eq!(parts[0].pos, pickup.pos);
    assert_eq!(parts[0].shape, pickup.shape);
    assert_eq!(
        sim.state.survival.as_ref().unwrap().sight.targets,
        ["bottle"]
    );
}

#[test]
fn rotated_partial_target_and_cone_are_independent_of_camera_and_previous_frame() {
    let mut cart = actor("cart", "V03", "solid", [0.94, 1., -0.9], [1.5, 0.6, 0.65]);
    cart.yaw = 29.;
    cart.tags.push("interactive".into());
    let mut sim = game([cart]);
    let pieces = checked(&sim, "cart");
    assert!(pieces.len() > 1);
    assert_eq!(sim.state.survival.as_ref().unwrap().sight.targets, ["cart"]);
    sim.state.survival.as_mut().unwrap().camera = 225;
    assert_eq!(
        serde_json::to_value(&pieces).unwrap(),
        serde_json::to_value(checked(&sim, "cart")).unwrap()
    );
    // No extra perceive() or simulation tick is allowed to flush old fragments.
    sim.state.yaw = 180.;
    assert!(checked(&sim, "cart").is_empty());
    assert!(!sim.snapshot().labels.contains_key("@survival.prompt"));
    sim.state.yaw = 0.;
    sim.change("cart", |a| a.pos[2] = 2.);
    assert!(checked(&sim, "cart").is_empty());
    assert!(!sim.snapshot().labels.contains_key("@survival.prompt"));
}

#[test]
fn a_turned_opaque_vehicle_also_blocks_outside_its_old_collision_bounds() {
    let mut van = actor("van", "V05", "solid", [0., 1., -3.], [1., 2., 4.]);
    van.yaw = 90.;
    van.tags.push("opaque".into());
    // x = 1.5 at the turned side, just outside the original narrow hull.
    let item = actor("item", "I16", "prop", [3., 1., -6.], [0.1; 3]);
    let sim = game([van, item]);
    assert!(checked(&sim, "item").is_empty());
}

#[test]
fn light_radius_and_sleep_apply_in_the_current_snapshot() {
    let item = actor("item", "I16", "prop", [0., 1.5, -7.], [0.4, 0.4, 1.6]);
    let mut sim = game([item]);
    assert_eq!(checked(&sim, "item").len(), 1);
    let state = sim.state.survival.as_mut().unwrap();
    state.settings.night = true;
    state.settings.start_minute = 1200;
    let pieces = checked(&sim, "item");
    assert!(!pieces.is_empty());
    assert!(pieces.iter().all(|a| a.pos[2] - a.size[2] * 0.5 >= -7.));
    sim.state.survival.as_mut().unwrap().flash = true;
    assert_eq!(checked(&sim, "item").len(), 1);
    sim.state.survival.as_mut().unwrap().asleep = 1300;
    assert!(checked(&sim, "item").is_empty());
}

#[test]
fn thin_occluder_between_visible_corners_cuts_animal_and_floating_item() {
    for code in ["L08", "W10"] {
        let post = actor("post", "A02", "solid", [0.2, 1., -1.25], [0.04, 2.5, 0.04]);
        let target = actor("sample", code, "prop", [0., 1.45, -2.5], [2., 0.3, 0.25]);
        let sim = game([post, target]);
        let pieces = checked(&sim, "sample");
        assert!(pieces.len() > 1, "{code}");
        for a in &pieces {
            assert!((a.pos[0] - 0.4).abs() > a.size[0] * 0.5);
        }
    }
}

#[test]
fn infected_have_one_id_only_while_a_real_body_part_is_exposed() {
    let infected = actor("walker", "L01", "npc", [0., 0.9, -2.], [0.65, 1.8, 0.65]);
    let clear = game([infected.clone()]);
    assert!(
        checked(&clear, "walker")
            .iter()
            .any(|a| a.id == "walker/footl")
    );
    let wall = actor("wall", "A02", "solid", [0., 0.75, -1.], [2., 1.5, 0.12]);
    let sim = game([infected.clone(), wall.clone()]);
    let visible = checked(&sim, "walker");
    assert!(visible.iter().any(|a| a.id == "walker/head"));
    assert!(!visible.iter().any(|a| a.id.contains("foot")));
    let mut crouching = infected;
    crouching.tags[0] = "L02".into();
    assert!(checked(&game([crouching, wall]), "walker").is_empty());
}

#[test]
fn mounted_player_keeps_own_position_without_revealing_rear_geometry() {
    let mut car = actor("car", "V05", "solid", [0., 0.75, -3.], [2., 1.5, 4.]);
    car.tags.extend(["interactive".into(), "opaque".into()]);
    let rear = actor("trunk", "V08", "prop", [0., 0.7, -0.9], [1.7, 1., 0.1]);
    let mut sim = game([car, rear]);
    let mut s = sim.state.survival.take().unwrap();
    s.vehicle_commit(
        &mut sim,
        &Job {
            id: "car".into(),
            kind: "V05".into(),
            code: "ride.board".into(),
            ..Default::default()
        },
    )
    .unwrap();
    s.perceive(&sim);
    assert_eq!(s.sight.targets, ["car"]);
    sim.state.survival = Some(s);
    let frame = sim.snapshot();
    assert_eq!(frame.vehicle, "car");
    let hero = frame.actors.iter().find(|a| a.kind == "player").unwrap();
    assert_eq!(hero.pos, sim.actor("hero").pos);
    assert!(checked(&sim, "car").len() > 1);
    assert!(checked(&sim, "trunk").is_empty());
    sim.state.yaw = 180.;
    assert!(checked(&sim, "car").len() > 1);
    assert!(!checked(&sim, "trunk").is_empty());
}
