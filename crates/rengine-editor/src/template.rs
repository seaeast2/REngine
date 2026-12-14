use crate::{
    Result,
    model::{Actor, Game},
    motion,
    sim::{self, Action, Rule},
};

mod survival;

/// Templates produce ordinary authoring data. Gameplay has no template-specific systems.
pub fn create(template: &str, count: u32) -> Result<Game> {
    if template == "survival" {
        return Ok(survival::create());
    }
    if template == "delivery" {
        return Ok(sim::delivery_game());
    }
    if !matches!(
        template,
        "topdown" | "platformer" | "first_person" | "third_person" | "empty"
    ) {
        return Err(format!("unknown template {template}").into());
    }
    if template == "empty" {
        return Ok(Game::default());
    }
    if !(1..=12).contains(&count) {
        return Err("goals must be 1..12".into());
    }
    let mut g = Game {
        title: "Signal Reach".into(),
        mode: template.into(),
        time_limit: 60.,
        rigs: vec![motion::example_rig()],
        effects: vec![motion::example_effect()],
        replay: sim::example_replay(template),
        ..Game::default()
    };
    let spatial = g.is_3d();
    let platform = template == "platformer";
    let pos = |along: f32, side: f32, height: f32| {
        if spatial {
            [side, height, -along]
        } else {
            [along, side + height - 0.5, 0.]
        }
    };
    let make = |id: &str, kind: &str, pos: [f32; 3], size: [f32; 3], color: &str| Actor {
        id: id.into(),
        kind: kind.into(),
        pos,
        size,
        color: color.into(),
        ..Actor::default()
    };
    let player = if spatial {
        [0.8, 1.6, 0.8]
    } else {
        [0.8, 1., 0.8]
    };
    g.actors.push(Actor {
        shape: if spatial { "cylinder" } else { "sphere" }.into(),
        ..make(
            "hero",
            "player",
            pos(0., 0., player[1] * 0.5),
            player,
            "#67f2db",
        )
    });
    g.actors.push(Actor {
        effect: "sparks".into(),
        ..make(
            "gate",
            "exit",
            pos(18., 0., if spatial { 1.4 } else { 0.5 }),
            if spatial {
                [2.8, 2.8, 0.28]
            } else {
                [0.6, 3., 1.]
            },
            "#63fbc0",
        )
    });
    let beacon = Actor {
        rig: "beacon".into(),
        clip: "sway".into(),
        shape: "sphere".into(),
        ..make("relay", "goal", [0.; 3], [0.8; 3], "#ffca54")
    };
    for i in 0..count {
        let along = 18. * (i + 1) as f32 / (count + 1) as f32;
        g.actors.push(Actor {
            id: format!("relay-{}", i + 1),
            pos: pos(along, 0., if spatial { 1.1 } else { 0.5 }),
            prefab: beacon.id.clone(),
            ..beacon.clone()
        });
    }
    g.prefabs.push(beacon);
    g.rules.push(Rule {
        on: "goal".into(),
        actions: vec![
            Action::Effect {
                id: "sparks".into(),
                target: "hero".into(),
            },
            Action::Message {
                text: "Signal acquired".into(),
            },
        ],
        ..Rule::default()
    });
    if spatial {
        g.background = "#7fa6bf".into();
        g.actors.push(make(
            "deck",
            "prop",
            [0., -0.25, -9.],
            [12., 0.5, 42.],
            "#385669",
        ));
        for side in [-1., 1.] {
            g.actors.push(make(
                &format!("wall-{side}"),
                "solid",
                [side * 5.5, 0.6, -9.],
                [0.4, 1.2, 40.],
                "#243254",
            ));
            for i in 0..12 {
                let value = ((i * 7) % 5) as f32;
                let h = 2. + value;
                let distance = i as f32 * 3. - 5.;
                g.actors.push(make(
                    &format!("pier-{side}-{i}"),
                    "solid",
                    pos(distance, side * 4.6, h / 2.),
                    [1., h, 1.],
                    "#1a3047",
                ));
                g.actors.push(make(
                    &format!("glow-{side}-{i}"),
                    "prop",
                    pos(distance, side * 4.05, 1.5),
                    [0.1, 0.18, 1.1],
                    "#ffd076",
                ));
                g.actors.push(make(
                    &format!("stripe-{side}-{i}"),
                    "prop",
                    pos(distance, side * 1.9, 0.015),
                    [0.08, 0.03, 1.9],
                    "#8bd5ce",
                ));
            }
        }
    } else {
        if platform {
            g.actors.push(make(
                "floor",
                "solid",
                [9., -1., 0.],
                [42., 1., 1.],
                "#255274",
            ));
        }
        for (i, y) in [-4.5, 4.5].into_iter().enumerate() {
            g.actors.push(make(
                &format!("rail-{i}"),
                "solid",
                [9., y, -1.],
                [42., 0.3, 1.],
                "#1e405b",
            ));
        }
        for i in 0..36 {
            let x = i as f32 - 9.;
            for side in [-1., 1.] {
                let y = if i % 2 == 0 { 2.5 } else { 3.5 };
                g.actors.push(make(
                    &format!("lane-{i}-{side}"),
                    "prop",
                    [x, y * side, -1.],
                    if i % 4 == 0 {
                        [0.1, 0.5, 1.]
                    } else {
                        [0.1, 0.1, 1.]
                    },
                    "#2a5470",
                ));
            }
        }
    }
    Ok(g)
}
