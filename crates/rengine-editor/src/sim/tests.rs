use super::*;

fn actor(id: &str, kind: &str, x: f32, y: f32, z: f32) -> Actor {
    Actor {
        id: id.into(),
        kind: kind.into(),
        pos: [x, y, z],
        ..Actor::default()
    }
}

fn route(mode: &str) -> Game {
    let mut game = Game {
        title: "Test Route".into(),
        mode: mode.into(),
        replay: example_replay(mode),
        actors: vec![actor("p", "player", 0., 0.5, 0.)],
        ..Default::default()
    };
    let is_3d = game.is_3d();
    let at = |id: &str, kind: &str, offset: f32| {
        if is_3d {
            actor(id, kind, 0., 0.5, -offset)
        } else {
            actor(id, kind, offset, 0.5, 0.)
        }
    };
    game.actors
        .extend([at("gem", "goal", 4.), at("end", "exit", 7.)]);
    if mode == "platformer" {
        game.actors.push(Actor {
            size: [24., 1., 1.],
            ..actor("ground", "solid", 5., -0.5, 0.)
        });
    }
    game
}

#[test]
fn replay_measures_blockers_and_success_on_the_same_input() {
    for mode in ["topdown", "platformer", "first_person", "third_person"] {
        let mut game = route(mode);
        let (x, z) = if game.is_3d() { (0., -2.) } else { (2., 0.) };
        game.actors.push(actor("blocker", "solid", x, 0.5, z));
        assert!(replay(&game).unwrap_err().contains("blocker"));
        game.actors.pop();
        assert_eq!(replay_at(&game, 0).unwrap().phase, "title");
        let success = replay(&game).unwrap();
        assert_eq!(success.phase, "won");
        assert_eq!(success.goals, 1);
        assert_eq!(success.score, 1);
        assert_eq!(success.tick, 241);
        assert_eq!(replay_at(&game, 3).unwrap().tick, 3);
    }
}

#[test]
fn streamed_delivery_survives_restart_and_district_reload() {
    let game = delivery_game();
    let expected = replay(&game).unwrap();
    assert_eq!(expected.score, 100);
    assert!(expected.flags.contains("gate"));
    assert!(!expected.zones.contains("port"));
    assert!(expected.zones.contains("market"));
    let mut run = Simulation::new(&game);
    let mut restored = false;
    for step in &game.replay.steps {
        for _ in 0..step.ticks {
            run.step(&step.input);
            if run.state.tick == 125 {
                let saved = run.save();
                let mut changed = game.clone();
                changed.actors[0].pos[0] = 3.;
                assert!(Simulation::new(&changed).load(&saved).is_err());
                run = Simulation::new(&game);
                run.load(&saved).unwrap();
                assert_eq!(run.state.vehicle, "van");
                assert!(run.state.flags.contains("parcel"));
                assert!(!run.zones.contains("port"));
                let mut back = Simulation::new(&game);
                back.load(&saved).unwrap();
                for _ in 0..90 {
                    back.step(&Controls {
                        y: -1.,
                        ..Default::default()
                    });
                }
                assert!(back.zones.contains("port"));
                assert!(back.active.contains_key("parcel"));
                assert!(!back.visible().any(|a| a.id == "parcel"));
                restored = true;
            }
        }
    }
    assert!(restored);
    assert_eq!(
        serde_json::to_value(run.snapshot()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn first_person_turn_and_interaction_respect_line_of_sight() {
    let mut game = route("first_person");
    game.actors.extend([
        actor("npc", "npc", 2., 0.5, 0.),
        actor("door", "solid", 1., 0.5, 0.),
    ]);
    let interact = Controls {
        start: true,
        interact: true,
        turn: 90.,
        ..Default::default()
    };
    let mut run = Simulation::new(&game);
    run.step(&interact);
    assert!(!run.state.events.iter().any(|e| e.name == "interact"));
    game.actors.pop();
    let mut run = Simulation::new(&game);
    run.step(&interact);
    assert!(
        run.state
            .events
            .iter()
            .any(|e| e.name == "interact" && e.source == "npc")
    );
    run.step(&Controls {
        y: 1.,
        ..Default::default()
    });
    assert!(run.actor("p").pos[0] > 0.);
}

#[test]
fn timed_rules_and_buttons_can_define_a_new_objective() {
    let mut game = route("topdown");
    game.rules = serde_json::from_str(
        r#"[
        {"on":"tick","after":2,"every":2,"actions":[{"op":"score","value":2}]},
        {"on":"button","source":"buy","once":true,"min_score":4,"actions":[
            {"op":"set","flag":"ticket"},{"op":"message","text":"Admitted"}
        ]},
        {"on":"timer","requires":"ticket","actions":[{"op":"win"}]}
    ]"#,
    )
    .unwrap();
    game.ui.push(crate::model::Widget {
        action: "buy".into(),
        ..Default::default()
    });
    game.time_limit = 0.1;
    assert!(validate(&game).is_empty());
    let mut run = Simulation::new(&game);
    for _ in 0..6 {
        run.step(&Controls {
            start: true,
            button: "buy".into(),
            ..Default::default()
        });
    }
    assert_eq!(run.state.score, 6);
    assert_eq!(run.state.phase, "won");
    assert_eq!(run.state.message, "Admitted");
    run.step(&Controls {
        retry: true,
        ..Default::default()
    });
    assert!(run.state.flags.is_empty());
    for _ in 0..5 {
        run.step(&Controls::default());
    }
    assert_eq!(run.state.phase, "lost");
}

#[test]
fn platform_jump_and_path_following_obey_tick_timing() {
    let mut game = route("platformer");
    game.actors.push(Actor {
        path: vec![[1., 3., 0.]],
        speed: 3.,
        ..actor("bird", "prop", 0., 3., 0.)
    });
    let mut run = Simulation::new(&game);
    run.step(&Controls {
        start: true,
        ..Default::default()
    });
    run.step(&Controls {
        jump: true,
        ..Default::default()
    });
    for _ in 2..20 {
        run.step(&Controls::default());
    }
    assert!(run.actor("p").pos[1] > 1.);
    assert_eq!(run.actor("bird").pos[0], 1.);
    assert!(
        run.state
            .events
            .iter()
            .any(|e| e.name == "arrive" && e.source == "bird")
    );
    for _ in 20..60 {
        run.step(&Controls::default());
    }
    assert!((run.actor("p").pos[1] - 0.5).abs() < 0.001);
}

#[test]
fn malformed_authoring_returns_named_errors_before_running() {
    let mut game = route("topdown");
    game.rules.push(Rule {
        on: "goal".into(),
        source: "ghost".into(),
        actions: vec![
            Action::Clip {
                id: "jump".into(),
                target: "p".into(),
            },
            Action::Effect {
                id: "spark".into(),
                target: "p".into(),
            },
            Action::Hide { target: "p".into() },
        ],
        ..Default::default()
    });
    game.replay.steps[0].ticks = u32::MAX;
    let problem = replay(&game).unwrap_err();
    for word in ["ghost", "jump", "spark", "Hide", "ticks"] {
        assert!(problem.contains(word), "{problem}");
    }
}

#[test]
fn custom_signal_chains_are_ordered_and_bounded() {
    let mut game = route("topdown");
    game.rules=serde_json::from_str(r#"[
        {"on":"goal","actions":[{"op":"emit","signal":"picked"}]},
        {"on":"goal","actions":[{"op":"set","flag":"ready"}]},
        {"on":"signal","source":"picked","requires":"ready","actions":[{"op":"emit","signal":"unlock"}]},
        {"on":"signal","source":"unlock","actions":[{"op":"win"}]}
    ]"#).unwrap();
    game.replay.expect = ["goal", "signal:picked", "signal:unlock", "won"]
        .map(str::to_owned)
        .into();
    assert!(replay(&game).is_ok());
    game.rules[3].actions = vec![Action::Emit {
        signal: "picked".into(),
    }];
    assert!(replay(&game).unwrap_err().contains("signal cycle"));
    game.rules[3].actions = vec![Action::Win];
    game.rules[0].actions = vec![
        Action::Emit {
            signal: "picked".into()
        };
        129
    ];
    assert!(replay(&game).unwrap_err().contains("signal limit"));
}

#[test]
fn teleported_dormant_actor_enters_local_zone_with_persistent_id() {
    let mut game = route("topdown");
    game.stream_radius = 4.;
    game.actors[1].zone = "far".into();
    game.actors[1].pos[0] = 100.;
    game.rules.push(Rule {
        on: "start".into(),
        actions: vec![Action::Move {
            target: "gem".into(),
            pos: [0., 0.5, 0.],
        }],
        ..Default::default()
    });
    let first = replay_at(&game, 0).unwrap();
    assert!(!first.zones.contains("far"));
    let moved = replay_at(&game, 1).unwrap();
    assert!(moved.zones.contains("far"));
    assert_eq!(moved.goals, 1);
    assert_eq!(replay(&game).unwrap().phase, "won");
}
