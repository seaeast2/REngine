use super::*;
use crate::model::Widget;
use crate::motion::Effect;

mod rigs;
mod street;

/// A two-district courier route built entirely from normal authored actors and
/// event bindings. Neither the renderer nor the simulation checks its title.
pub fn delivery_game() -> Game {
    let mut game = Game {
        title: "Dawn Courier".into(),
        mode: "third_person".into(),
        speed: 4.,
        time_limit: 120.,
        stream_radius: 11.,
        background: "#91D3EF".into(),
        rigs: vec![rigs::character(true), rigs::character(false), rigs::van()],
        effects: vec![Effect {
            id: "receipt".into(),
            count: 26,
            lifetime: 44,
            period: 48,
            velocity: [0., 3.4, 0.],
            spread: [2.7, 1.2, 2.7],
            gravity: [0., -5., 0.],
            color: "#FFEC5C".into(),
            end_color: "#68FDD200".into(),
            ..Default::default()
        }],
        ..Game::default()
    };
    let body = |id: &str, kind: &str, zone: &str, pos, size, color: &str| Actor {
        id: id.into(),
        kind: kind.into(),
        zone: zone.into(),
        pos,
        size,
        color: color.into(),
        ..Default::default()
    };
    game.actors = vec![
        Actor {
            rig: "courier".into(),
            ..body(
                "rider",
                "player",
                "",
                [0., 0.8, 0.],
                [0.8, 1.6, 0.8],
                "#00000000",
            )
        },
        Actor {
            speed: 12.,
            rig: "mailvan".into(),
            ..body(
                "van",
                "vehicle",
                "",
                [0., 0.45, -3.8],
                [1.75, 0.9, 2.2],
                "#00000000",
            )
        },
        body(
            "parcel",
            "prop",
            "port",
            [1.65, 2.2, 0.],
            [0.55; 3],
            "#ffc34b",
        ),
        Actor {
            rig: "host".into(),
            clip: "wave".into(),
            yaw: -136.,
            ..body(
                "dispatch",
                "npc",
                "port",
                [1.65, 0.9, 0.],
                [0.9, 1.8, 0.9],
                "#00000000",
            )
        },
        Actor {
            rig: "host".into(),
            clip: "wave".into(),
            yaw: -136.,
            ..body(
                "receiver",
                "npc",
                "market",
                [1.65, 0.9, -35.],
                [0.9, 1.8, 0.9],
                "#00000000",
            )
        },
        Actor {
            tags: vec!["locked".into()],
            ..body(
                "gate",
                "exit",
                "market",
                [0., 0.065, -38.],
                [4., 0.13, 2.],
                "#68f3b1",
            )
        },
    ];
    street::decorate(&mut game.actors);
    let clip = |target: &str, id: &str| Action::Clip {
        target: target.into(),
        id: id.into(),
    };
    let message = |s: &str| Action::Message { text: s.into() };
    let bind = |on: &str, source: &str, actions: Vec<Action>| Rule {
        on: on.into(),
        source: source.into(),
        actions,
        ..Rule::default()
    };
    game.rules = vec![
        bind(
            "start",
            "",
            vec![message(
                "Collect the parcel from the dispatcher on your right.",
            )],
        ),
        Rule {
            once: true,
            ..bind(
                "interact",
                "dispatch",
                vec![
                    Action::Set {
                        flag: "parcel".into(),
                    },
                    Action::Hide {
                        target: "parcel".into(),
                    },
                    clip("rider", "walk"),
                    clip("dispatch", ""),
                    Action::Effect {
                        id: "receipt".into(),
                        target: "dispatch".into(),
                    },
                    message("Walk to the yellow van and press E to drive."),
                ],
            )
        },
        bind(
            "mount",
            "van",
            vec![
                clip("van", "roll"),
                clip("rider", "seat"),
                message("Cross the bridge. Park at the market with E."),
            ],
        ),
        bind(
            "dismount",
            "van",
            vec![
                clip("van", ""),
                clip("rider", "walk"),
                message("Walk to the shopkeeper and press E to deliver."),
            ],
        ),
        Rule {
            requires: "parcel".into(),
            once: true,
            ..bind(
                "interact",
                "receiver",
                vec![
                    Action::Set {
                        flag: "gate".into(),
                    },
                    Action::Clear {
                        flag: "parcel".into(),
                    },
                    Action::Score { value: 100 },
                    clip("receiver", ""),
                    Action::Effect {
                        id: "receipt".into(),
                        target: "receiver".into(),
                    },
                    message("Parcel delivered. Cross the mint finish line!"),
                ],
            )
        },
    ];
    game.ui = vec![
        Widget {
            id: "route".into(),
            text: "COASTAL POST".into(),
            rect: [0.028, 0.045, 0.155, 0.066],
            font_size: 17.,
            color: "#143446".into(),
            background: "#FFD783".into(),
            ..Default::default()
        },
        Widget {
            id: "mission".into(),
            text: "{message}".into(),
            rect: [0.19, 0.045, 0.52, 0.066],
            background: "#102F43EC".into(),
            font_size: 20.,
            ..Default::default()
        },
        Widget {
            id: "clock".into(),
            text: "{time} s".into(),
            rect: [0.877, 0.045, 0.095, 0.066],
            color: "#FCDA92".into(),
            background: "#102F43EC".into(),
            font_size: 21.,
            ..Default::default()
        },
        Widget {
            id: "use".into(),
            text: "E    /    Interact".into(),
            action: "interact".into(),
            rect: [0.809, 0.867, 0.163, 0.076],
            background: "#FFDB86".into(),
            color: "#16354A".into(),
            font_size: 21.,
            ..Default::default()
        },
        Widget {
            id: "destination".into(),
            text: "PIER   /   MARKET".into(),
            rect: [0.028, 0.867, 0.162, 0.076],
            background: "#102F43EC".into(),
            color: "#ABF6E3".into(),
            font_size: 17.,
            ..Default::default()
        },
    ];
    for (phase, title, summary, button, action) in [
        (
            "title",
            "Dawn Courier",
            "WASD to move    /    E to interact    /    Right drag to look",
            "ENTER    /    Start route",
            "start",
        ),
        (
            "won",
            "Signed and delivered",
            "One parcel delivered      +{score} points",
            "R    /    New shift",
            "retry",
        ),
        (
            "lost",
            "Shift over",
            "The market closed. Try the route again.",
            "R    /    Retry",
            "retry",
        ),
    ] {
        for (id, text, rect, font_size, fg, bg, command) in [
            (
                "panel",
                "",
                [0.24, 0.259, 0.52, 0.46],
                18.,
                "#FFFFFF",
                "#102F43EF",
                "",
            ),
            (
                "line",
                "COASTAL POST    /    ROUTE  01",
                [0.26, 0.316, 0.48, 0.04],
                17.,
                "#8FE5D4",
                "#00000000",
                "",
            ),
            (
                "heading",
                title,
                [0.26, 0.375, 0.48, 0.105],
                44.,
                "#FFF1D1",
                "#00000000",
                "",
            ),
            (
                "hint",
                summary,
                [0.255, 0.483, 0.49, 0.07],
                18.,
                "#DAF4FE",
                "#00000000",
                "",
            ),
            (
                "action",
                button,
                [0.373, 0.586, 0.254, 0.074],
                21.,
                "#102F43",
                "#FFD783",
                action,
            ),
        ] {
            game.ui.push(Widget {
                id: format!("{phase}-{id}"),
                text: text.into(),
                phase: phase.into(),
                rect,
                font_size,
                color: fg.into(),
                background: bg.into(),
                action: command.into(),
            });
        }
    }
    let forward = |ticks| Step {
        ticks,
        input: Controls {
            y: 1.,
            ..Default::default()
        },
    };
    let interact = || Step {
        ticks: 1,
        input: Controls {
            interact: true,
            ..Default::default()
        },
    };
    game.replay = Replay {
        steps: vec![
            Step {
                ticks: 1,
                input: Controls {
                    start: true,
                    ..Default::default()
                },
            },
            interact(),
            forward(30),
            interact(),
            forward(150),
            interact(),
            forward(45),
            interact(),
            forward(50),
        ],
        expect: [
            "interact:dispatch",
            "mount:van",
            "dismount:van",
            "interact:receiver",
            "exit:gate",
            "won",
        ]
        .map(str::to_owned)
        .into(),
        phase: "won".into(),
    };
    game
}
