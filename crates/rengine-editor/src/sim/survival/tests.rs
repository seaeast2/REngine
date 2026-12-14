use super::*;
mod devices;
mod first_day;
mod long_run;

#[test]
fn scenario_buttons_persist_per_run_and_retries_reset_consumables() {
    let mut g = test_game();
    g.actors.extend([
        object(
            "undead",
            "L01",
            "npc",
            [0., 0.9, -4.],
            [0.6, 1.8, 0.6],
            &["dynamic"],
        ),
        object(
            "tap",
            "W01",
            "prop",
            [0., 0.9, -1.],
            [0.4; 3],
            &["interactive"],
        ),
    ]);
    let original = g.survival.as_ref().unwrap().seed;
    let mut sim = Simulation::new(&g);
    let click = |sim: &mut Simulation, button: &str| {
        tap(
            sim,
            Controls {
                button: button.to_owned(),
                ..Default::default()
            },
        )
    };
    for action in [
        "world.role",
        "world.water",
        "world.level",
        "world.crowd",
        "world.crowd",
        "world.seed",
    ] {
        click(&mut sim, action);
        assert_eq!(sim.snapshot().phase, "title");
    }
    let pending = sim.save();
    click(&mut sim, "world.default");
    assert_eq!(state(&sim).world_seed(), original);
    sim.load(&pending).unwrap();
    click(&mut sim, "endless");
    assert_eq!(state(&sim).inventory.water("tap"), 7000);
    assert_eq!(state(&sim).world_seed(), original + 1);
    assert!(state(&sim).agents.is_empty());
    assert!(sim.state.hidden.contains("undead"));
    assert!(!visible(&sim, "undead"));
    let save = sim.save();
    sim.load(&save).unwrap();
    click(&mut sim, "retry");
    assert_eq!(state(&sim).settings.days, 0);
    assert_eq!(state(&sim).world_seed(), original + 1);
    assert_eq!(state(&sim).inventory.water("tap"), 7000);
    sim.state.health = 0;
    wait(&mut sim, 1);
    assert_eq!(sim.snapshot().phase, "lost");
    click(&mut sim, "retry_seed");
    assert_eq!(sim.snapshot().phase, "playing");
    assert_eq!(state(&sim).world_seed(), original + 2);
    assert_eq!(state(&sim).settings.seed, original);
    let untouched = start(&g);
    assert_eq!(state(&untouched).inventory.water("tap"), 8000);
    assert_eq!(state(&untouched).agents.len(), 1);
}

#[test]
fn ground_batches_match_individual_rays_on_both_layers() {
    let mut g = test_game();
    g.survival.as_mut().unwrap().range = 7.;
    g.actors[0].pos = [-1.63, 0.9, -0.32];
    g.actors.extend([
        object(
            "barrier",
            "A02",
            "solid",
            [0., 1., -2.5],
            [2.4, 2., 0.2],
            &["opaque"],
        ),
        object(
            "slab",
            "A13",
            "prop",
            [-3., 3.5, -3.],
            [1.6, 0.2, 3.],
            &["opaque"],
        ),
        object("tiles", "A01", "prop", [-1., 0., 1.], [4., 0.08, 5.], &[]),
    ]);
    let mut sim = start(&g);
    for yaw in [0., -67., 120., 180.] {
        tap(
            &mut sim,
            Controls {
                aim_yaw: Some(yaw),
                ..Default::default()
            },
        );
        wait(&mut sim, 19);
        let s = state(&sim);
        let frame = sim.snapshot();
        let mut raster = BTreeMap::new();
        for a in frame.actors.iter().filter(|a| tag(a, "ground")) {
            let layer = i32::from(a.pos[1] > 2.);
            let bounds = |i: usize| {
                let start = ((a.pos[i] - a.size[i] * 0.5) * 4.).round() as i32;
                start..start + (a.size[i] * 4.).round() as i32
            };
            for x in bounds(0) {
                for z in bounds(2) {
                    assert!(raster.insert((x, z, layer), !tag(a, "memory")).is_none());
                }
            }
        }
        for x in -40..36 {
            for z in -34..35 {
                for l in 0..=1 {
                    let p = Vec3::new(
                        (x as f32 + 0.5) * 0.25,
                        0.02 + 3.6 * l as f32,
                        (z as f32 + 0.5) * 0.25,
                    );
                    let expected =
                        (l == 0 || s.scene.bridge(p)) && s.sight.cone.sees(&s.scene, p, "");
                    assert_eq!(expected, vision::seen(&s.sight.floor, x, z, l));
                    assert_eq!(
                        raster.get(&(x, z, l)).copied(),
                        vision::seen(&s.memory.floors, x, z, l).then_some(expected)
                    );
                }
            }
        }
    }
}

#[test]
fn cutaway_roof_blocks_the_sky_but_not_the_window() {
    let mut g = test_game();
    g.actors.push(object(
        "roof",
        "A03",
        "prop",
        [0., 3., 0.],
        [8., 0.2, 8.],
        &["roof", "opaque"],
    ));
    let mut above = target("canopy", 0., -2.);
    above.pos[1] = 4.;
    g.actors.extend([above, target("street", 0., -5.)]);
    let sim = start(&g);
    assert!(!visible(&sim, "roof"));
    assert!(!visible(&sim, "canopy"));
    assert!(visible(&sim, "street"));
}

fn object(id: &str, k: &str, ty: &str, xyz: [f32; 3], dim: [f32; 3], extra: &[&str]) -> Actor {
    let mut tags = vec![k.to_string()];
    tags.extend(extra.iter().map(|t| t.to_string()));
    Actor {
        id: id.into(),
        kind: ty.into(),
        pos: xyz,
        size: dim,
        tags,
        ..Default::default()
    }
}
fn test_game() -> Game {
    Game {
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
        actors: vec![object(
            "hero",
            "player",
            "player",
            [0., 0.9, 0.],
            [0.65, 1.8, 0.65],
            &[],
        )],
        ..Default::default()
    }
}
fn tap(sim: &mut Simulation, c: Controls) {
    sim.step(&c);
}
fn wait(sim: &mut Simulation, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&Controls::default());
    }
}
fn start(g: &Game) -> Simulation {
    assert!(
        super::super::validate(g).is_empty(),
        "{:?}",
        super::super::validate(g)
    );
    let mut sim = Simulation::new(g);
    tap(
        &mut sim,
        Controls {
            start: true,
            ..Default::default()
        },
    );
    sim
}
fn visible(sim: &Simulation, id: &str) -> bool {
    sim.snapshot().actors.iter().any(|a| a.id == id)
}
fn target(id: &str, x: f32, z: f32) -> Actor {
    object(id, "I16", "prop", [x, 1.55, z], [0.08; 3], &["dynamic"])
}
fn state(s: &Simulation) -> &State {
    s.state.survival.as_ref().unwrap()
}
fn action(sim: &mut Simulation) {
    tap(
        sim,
        Controls {
            interact: true,
            ..Default::default()
        },
    );
}

#[test]
fn cone_has_closed_boundaries_no_rear_bubble() {
    let sim = start(&test_game());
    let c = state(&sim).sight.cone;
    for (angle, d, expected) in [
        (54.9, 10., true),
        (55., 10., true),
        (55.1, 10., false),
        (0., 20., true),
        (0., 20.01, false),
        (90., 0.5, false),
        (180., 0.5, false),
    ] {
        for side in [-1., 1.] {
            assert_eq!(
                c.accepts(c.eye + flat(dir(angle * side)) * d),
                expected,
                "{angle} {d}"
            );
        }
    }
}
#[test]
fn blind_side_is_not_in_snapshot_or_hit_list_but_still_collides() {
    let empty = start(&test_game());
    let mut g = test_game();
    g.actors.push(object(
        "secret",
        "V01",
        "solid",
        [0., 0.5, 0.8],
        [0.6, 1., 0.6],
        &["interactive", "dynamic"],
    ));
    let mut sim = start(&g);
    assert_eq!(
        serde_json::to_value(sim.snapshot()).unwrap(),
        serde_json::to_value(empty.snapshot()).unwrap()
    );
    assert!(!state(&sim).sight.targets.iter().any(|id| id == "secret"));
    assert!(
        state(&sim)
            .scene
            .blocked(Vec3::new(0., 0.9, 0.4), 0.325, 1.8, "")
    );
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(180.),
            ..Default::default()
        },
    );
    wait(&mut sim, 19);
    assert!(visible(&sim, "secret"));
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(0.),
            ..Default::default()
        },
    );
    wait(&mut sim, 19);
    assert!(!visible(&sim, "secret"));
}

#[test]
fn curtain_opens_and_closes_without_deleting_window_or_leaking_rear_item() {
    let mut g = test_game();
    g.actors.extend([
        object(
            "blind",
            "A08",
            "prop",
            [0., 1., -0.72],
            [2., 2., 0.05],
            &["interactive", "opaque"],
        ),
        object(
            "glass",
            "A07",
            "solid",
            [0., 1., -0.92],
            [2., 2., 0.05],
            &["interactive", "glass"],
        ),
        object(
            "beyond",
            "I16",
            "prop",
            [0., 1.3, -1.15],
            [0.1; 3],
            &["interactive", "dynamic"],
        ),
    ]);
    let mut sim = start(&g);
    assert!(!visible(&sim, "beyond"));
    action(&mut sim);
    wait(&mut sim, 29);
    assert!(!visible(&sim, "beyond"));
    wait(&mut sim, 1);
    assert!(visible(&sim, "beyond"));
    assert!(!state(&sim).sight.targets.contains(&"beyond".to_string()));
    action(&mut sim);
    wait(&mut sim, 30);
    assert!(!visible(&sim, "beyond"));
}
#[test]
fn camera_rotation_never_rotates_sensor_and_height_tests_use_real_sight_lines() {
    let mut g = test_game();
    g.actors.extend([
        object(
            "shelf",
            "A11",
            "solid",
            [0., 0.63, -1.],
            [2., 1.26, 0.1],
            &["opaque"],
        ),
        target("top", 0., -2.),
        target("back", 0., 2.),
    ]);
    let mut sim = start(&g);
    for i in 0..12 {
        tap(
            &mut sim,
            Controls {
                rotate: 1,
                zoom: if i < 4 { 1 } else { -1 },
                ..Default::default()
            },
        );
        assert!(visible(&sim, "top"));
        assert!(!visible(&sim, "back"));
        assert_eq!(sim.state.yaw, 0.);
    }
    sim.change("top", |a| a.pos[1] = 0.5);
    assert!(!visible(&sim, "top"));
}
#[test]
fn stair_slab_blocks_the_other_floor() {
    let mut g = test_game();
    let mut high = target("up", 0., -4.);
    high.pos[1] = 4.;
    g.actors.extend([
        high,
        object(
            "slab",
            "A13",
            "solid",
            [0., 3.5, -3.6],
            [5., 0.2, 3.],
            &["opaque"],
        ),
    ]);
    let sim = start(&g);
    assert!(!visible(&sim, "up"));
}
#[test]
fn night_light_and_turn_boundaries() {
    let mut g = test_game();
    let cfg = g.survival.as_mut().unwrap();
    cfg.start_minute = 1200;
    cfg.night = true;
    g.actors.push(target("far", 0., -9.));
    let mut sim = start(&g);
    assert!(!visible(&sim, "far"));
    tap(
        &mut sim,
        Controls {
            button: "flashlight".into(),
            ..Default::default()
        },
    );
    assert!(visible(&sim, "far"));
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(90.),
            ..Default::default()
        },
    );
    wait(&mut sim, 9);
    assert!(!visible(&sim, "far"));
}
#[test]
fn holding_e_never_triggers_a_second_action() {
    let mut g = test_game();
    g.actors.push(object(
        "door",
        "A06",
        "solid",
        [0., 1., -1.],
        [1., 2., 0.12],
        &["interactive", "glass"],
    ));
    let mut sim = start(&g);
    for _ in 0..21 {
        tap(
            &mut sim,
            Controls {
                hold: true,
                ..Default::default()
            },
        );
    }
    wait(&mut sim, 1);
    assert_eq!(state(&sim).panel, 2);
    assert!(state(&sim).job.is_none());
    tap(
        &mut sim,
        Controls {
            button: "cancel".into(),
            ..Default::default()
        },
    );
    for _ in 0..20 {
        tap(
            &mut sim,
            Controls {
                hold: true,
                ..Default::default()
            },
        );
    }
    wait(&mut sim, 61);
    assert!(state(&sim).open.contains("door"));
}
#[test]
fn actual_partial_transfer_survives_reload_and_turning_away() {
    let mut g = test_game();
    g.actors.extend([
        object(
            "jug",
            "W04",
            "prop",
            [0., 0.45, -0.52],
            [0.42, 0.8, 0.42],
            &["item", "interactive", "dynamic"],
        ),
        object(
            "spout",
            "W01",
            "solid",
            [0., 0.7, -1.28],
            [0.5, 1.4, 0.5],
            &["interactive"],
        ),
        object(
            "tank",
            "W02",
            "solid",
            [1.1, 0.6, 0.],
            [0.6, 1.2, 0.6],
            &["interactive"],
        ),
    ]);
    let mut sim = start(&g);
    action(&mut sim);
    wait(&mut sim, 60);
    assert_eq!(state(&sim).inventory.held(), Some("W04"));
    action(&mut sim);
    wait(&mut sim, 240);
    assert_eq!(state(&sim).inventory.water("jug"), 4000);
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(90.),
            ..Default::default()
        },
    );
    wait(&mut sim, 9);
    action(&mut sim);
    wait(&mut sim, 14);
    assert_eq!(state(&sim).inventory.water("tank"), 0);
    wait(&mut sim, 1);
    assert_eq!(state(&sim).inventory.water("tank"), 250);
    wait(&mut sim, 15);
    assert_eq!(state(&sim).inventory.water("tank"), 500);
    let save = sim.save();
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(-90.),
            ..Default::default()
        },
    );
    wait(&mut sim, 20);
    assert_eq!(state(&sim).inventory.water("tank"), 500);
    assert_eq!(state(&sim).inventory.water("jug"), 3500);
    let mut other = Simulation::new(&g);
    other.load(&save).unwrap();
    wait(&mut other, 30);
    assert_eq!(state(&other).inventory.water("tank"), 1000);
    assert_eq!(state(&other).inventory.water("jug"), 3000);
    let good = other.save();
    let mut corrupt: serde_json::Value = serde_json::from_str(&save).unwrap();
    for (field, value) in [
        ("code", serde_json::json!("toggle")),
        ("remaining", serde_json::json!(0)),
        ("ticks", serde_json::json!(0)),
        ("end", serde_json::json!([90., 0., 90.])),
    ] {
        let mut invalid = corrupt.clone();
        invalid[1]["survival"]["job"][field] = value;
        assert!(other.load(&invalid.to_string()).is_err(), "{field}");
        assert_eq!(other.save(), good);
    }
    let mut edited = corrupt.clone();
    edited[1]["survival"]["settings"]["range"] = serde_json::json!(40.);
    assert!(other.load(&edited.to_string()).is_err());
    assert_eq!(other.save(), good);
    corrupt[1]["survival"]["job"]["id"] = "missing".into();
    assert!(other.load(&corrupt.to_string()).is_err());
    assert_eq!(other.save(), good);
}

#[test]
fn water_depth_and_clock_are_independent_of_camera() {
    let mut g = test_game();
    g.survival.as_mut().unwrap().start_minute = 1170;
    let mut sim = start(&g);
    assert_eq!(state(&sim).depth(), 0.);
    wait(&mut sim, 30 * 60);
    assert!((state(&sim).depth() - 0.65).abs() < 0.0001);
    sim.state.survival.as_mut().unwrap().pump = 5400;
    assert_eq!(state(&sim).depth(), 0.1);
    wait(&mut sim, 5400);
    assert!((state(&sim).depth() - 0.65).abs() < 0.0001);
}
#[test]
fn loss_when_dying_on_deadline() {
    let mut g = test_game();
    g.survival = Some(Settings {
        start_minute: 359,
        days: 1,
        objective_ml: 0,
        ..Default::default()
    });
    let mut sim = start(&g);
    wait(&mut sim, 58);
    assert_eq!(sim.state.phase, "playing");
    sim.state.health = 0;
    wait(&mut sim, 1);
    assert_eq!(sim.state.phase, "lost");
    let mut success = start(&g);
    wait(&mut success, 59);
    assert_eq!(success.state.phase, "won");
}

// Boundary checks use the same public input path as a live player.
#[test]
fn door_sweep_and_remembered_pose_are_independent_of_current_geometry() {
    let mut g = test_game();
    g.actors.extend([
        object(
            "door",
            "A04",
            "solid",
            [0., 1., -1.],
            [1.4, 2., 0.12],
            &["interactive", "opaque"],
        ),
        object(
            "basket",
            "V01",
            "solid",
            [0., 0.45, -1.7],
            [0.6, 0.9, 0.6],
            &["interactive", "dynamic"],
        ),
    ]);
    let mut sim = start(&g);
    action(&mut sim);
    wait(&mut sim, 30);
    assert!(!state(&sim).open.contains("door"));
    sim.change("basket", |a| a.pos[0] = 4.);
    action(&mut sim);
    wait(&mut sim, 30);
    assert!(state(&sim).open.contains("door"));
    let opened = sim
        .snapshot()
        .actors
        .into_iter()
        .find(|a| a.id == "door")
        .unwrap();
    assert!(opened.size[2] > opened.size[0]);
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(180.),
            ..Default::default()
        },
    );
    wait(&mut sim, 19);
    let mut s = sim.state.survival.take().unwrap();
    s.open.remove("door");
    s.rebuild(&sim);
    s.perceive(&sim);
    sim.state.survival = Some(s);
    let remembered = sim
        .snapshot()
        .actors
        .into_iter()
        .find(|a| a.id == "door")
        .unwrap();
    assert!(tag(&remembered, "memory"));
    assert_eq!(remembered.pos, opened.pos);
    assert_eq!(remembered.size, opened.size);
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(0.),
            ..Default::default()
        },
    );
    wait(&mut sim, 19);
    let closed = sim
        .snapshot()
        .actors
        .into_iter()
        .find(|a| a.id == "door")
        .unwrap();
    assert_eq!(closed.pos, [0., 1., -1.]);
    assert!(!tag(&closed, "memory"));
}

#[test]
fn only_floating_cargo_can_reach_the_net() {
    let mut g = test_game();
    g.survival.as_mut().unwrap().start_minute = 1200;
    g.actors.extend([
        object(
            "road",
            "W07",
            "prop",
            [0., 0., -8.],
            [36., 0.02, 4.],
            &["interactive"],
        ),
        object(
            "dry",
            "W04",
            "prop",
            [0., 0.4, 2.],
            [0.5, 0.8, 0.5],
            &["item", "interactive", "dynamic"],
        ),
        object(
            "cargo",
            "W04",
            "prop",
            [1., 0.4, -8.],
            [0.5, 0.8, 0.5],
            &["item", "interactive", "dynamic"],
        ),
    ]);
    let mut sim = start(&g);
    wait(&mut sim, 60);
    assert_eq!(sim.actor("dry").pos, [0., 0.4, 2.]);
    assert!(state(&sim).adrift.contains("cargo"));
    let save = sim.save();
    let mut other = Simulation::new(&g);
    other.load(&save).unwrap();
    other.state.survival.as_mut().unwrap().pump = 100;
    wait(&mut other, 60);
    assert_eq!(other.actor("cargo").pos, [0., 0.4, 24.]);
    assert!(state(&other).adrift.is_empty());
    assert_eq!(other.actor("dry").pos, [0., 0.4, 2.]);
}

#[test]
fn gate_cannot_close_through_an_occupant() {
    let mut g = test_game();
    g.actors.push(object(
        "gate",
        "W09",
        "solid",
        [0., 0.65, -1.],
        [2., 1.3, 0.25],
        &["interactive"],
    ));
    let mut sim = start(&g);
    sim.state.survival.as_mut().unwrap().pump = 3;
    wait(&mut sim, 1);
    assert!(state(&sim).open.contains("gate"));
    sim.change("hero", |a| a.pos[2] = -1.);
    wait(&mut sim, 3);
    assert!(state(&sim).open.contains("gate"));
    sim.change("hero", |a| a.pos[2] = 0.);
    wait(&mut sim, 1);
    assert!(!state(&sim).open.contains("gate"));
}

#[test]
fn ladder_resume_keeps_exact_endpoint_and_allows_midway_retreat() {
    let mut g = test_game();
    g.actors[0].pos = [-10.88, 0.9, 0.];
    g.actors.extend([
        object(
            "ladder",
            "A12",
            "prop",
            [-10., 1.8, 0.],
            [0.25, 3.6, 0.7],
            &["interactive"],
        ),
        object(
            "bridge",
            "A13",
            "prop",
            [0., 3.47, 0.],
            [20., 0.26, 2.6],
            &["opaque"],
        ),
    ]);
    let mut sim = start(&g);
    tap(
        &mut sim,
        Controls {
            aim_yaw: Some(90.),
            ..Default::default()
        },
    );
    wait(&mut sim, 9);
    action(&mut sim);
    wait(&mut sim, 90);
    let save = sim.save();
    assert!(sim.actor("hero").pos[1] > 1.);
    tap(
        &mut sim,
        Controls {
            button: "cancel".into(),
            ..Default::default()
        },
    );
    assert_eq!(sim.actor("hero").pos, g.actors[0].pos);
    sim.load(&save).unwrap();
    wait(&mut sim, 150);
    assert_eq!(sim.actor("hero").pos[1], 4.5);
    assert!(state(&sim).job.is_none());
}

#[test]
fn menu_models_disappear_before_player_observation() {
    let mut g = test_game();
    let prop = Actor {
        pos: [-3., 1., 2.],
        ..Default::default()
    };
    g.survival.as_mut().unwrap().title_models.push(prop);
    let mut sim = Simulation::new(&g);
    assert!(visible(&sim, "title.0"));
    tap(
        &mut sim,
        Controls {
            start: true,
            ..Default::default()
        },
    );
    assert!(!visible(&sim, "title.0"));
    assert!(!sim.save().contains("title_models"));
}

#[test]
fn drop_shortcut_never_discards_personal_equipment() {
    let mut sim = start(&test_game());
    let items = state(&sim).inventory.list();
    tap(
        &mut sim,
        Controls {
            button: "drop".into(),
            ..Default::default()
        },
    );
    assert!(state(&sim).job.is_none());
    assert_eq!(state(&sim).inventory.list(), items);
}
