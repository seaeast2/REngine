//! A complete short scenario for editing and replaying the survival mechanic.
//! It uses only regular actors and can be packaged without sample project files.
use super::*;
use crate::sim::{Controls, Replay, Step, survival::Settings};

pub(super) fn create() -> Game {
    let mut game = Game {
        title: "자정의 급수소".into(),
        mode: "third_person".into(),
        mechanic: "survival".into(),
        speed: 2.4,
        health: 100,
        background: "#102035".into(),
        view_height: 15.,
        survival: Some(Settings {
            start_minute: 23 * 60 + 57,
            end_minute: 0,
            objective_ml: 500,
            half_extent: 12.,
            range: 14.,
            tide: false,
            night: false,
            ..Default::default()
        }),
        replay: demo(),
        ..Default::default()
    };
    let mut make =
        |id: &str, kind: &str, tags: &str, pos: [f32; 3], size: [f32; 3], color: &str| {
            game.actors.push(Actor {
                id: id.into(),
                kind: kind.into(),
                tags: tags.split_whitespace().map(String::from).collect(),
                pos,
                size,
                color: color.into(),
                shape: if matches!(kind, "player" | "npc") {
                    "cylinder"
                } else {
                    "box"
                }
                .into(),
                ..Default::default()
            });
        };
    make(
        "hero",
        "player",
        "resident",
        [0., 0.9, -3.9],
        [0.6, 1.8, 0.6],
        "#f1d491",
    );
    make(
        "alley",
        "prop",
        "A01",
        [0., -0.1, 0.],
        [24., 0.1, 24.],
        "#414958",
    );
    make(
        "tiles",
        "prop",
        "A01",
        [0., -0.025, 0.],
        [12., 0.05, 10.],
        "#667d80",
    );
    make(
        "roof",
        "prop",
        "A03 roof",
        [0., 3.1, 0.],
        [12., 0.2, 10.],
        "#435059",
    );
    let wall = "#a69b89";
    for (id, x) in [("north_west", -3.6), ("north_east", 3.6)] {
        make(
            id,
            "solid",
            "A02 opaque",
            [x, 1.5, -5.],
            [4.8, 3., 0.16],
            wall,
        );
    }
    make(
        "west",
        "solid",
        "A02 opaque",
        [-6., 1.5, 0.],
        [0.16, 3., 10.],
        wall,
    );
    make(
        "east",
        "solid",
        "A02 opaque",
        [6., 1.5, 0.],
        [0.16, 3., 10.],
        wall,
    );
    make(
        "south_west",
        "solid",
        "A02 opaque",
        [-3.4, 1.5, 5.],
        [5.2, 3., 0.16],
        wall,
    );
    make(
        "south_east",
        "solid",
        "A02 opaque",
        [3.4, 1.5, 5.],
        [5.2, 3., 0.16],
        wall,
    );
    make(
        "entry",
        "solid",
        "A04 interactive opaque",
        [0., 1.25, 5.],
        [1.6, 2.5, 0.16],
        "#956240",
    );
    make(
        "sill",
        "solid",
        "A02 opaque",
        [0., 0.34, -5.],
        [2.4, 0.68, 0.14],
        wall,
    );
    make(
        "window",
        "solid",
        "A07 interactive glass",
        [0., 1.55, -5.],
        [2.4, 1.74, 0.08],
        "#8ecada",
    );
    make(
        "curtain",
        "prop",
        "A08 interactive opaque",
        [0., 1.55, -4.88],
        [2.4, 1.84, 0.04],
        "#b36548",
    );
    make(
        "tank",
        "solid",
        "W02 interactive",
        [1.05, 0.6, -3.9],
        [0.7, 1.2, 0.7],
        "#3cbdd2",
    );
    make(
        "shelf",
        "solid",
        "F03 interactive opaque",
        [-3.8, 1.1, 0.],
        [2.2, 2.2, 0.6],
        "#906446",
    );
    make(
        "basket",
        "prop",
        "V01 interactive dynamic",
        [-2., 0.35, -1.],
        [0.8, 0.7, 0.6],
        "#d7a454",
    );
    make(
        "spring",
        "solid",
        "W01 interactive",
        [3.7, 0.9, 1.1],
        [1.2, 1.8, 0.8],
        "#6ab9c7",
    );
    make(
        "jug",
        "prop",
        "W04 interactive item dynamic",
        [2.5, 0.35, 1.1],
        [0.55, 0.7, 0.55],
        "#d9e6ed",
    );
    make(
        "walker",
        "npc",
        "L01 dynamic",
        [0., 0.9, -9.],
        [0.65, 1.8, 0.65],
        "#bc6758",
    );
    make(
        "lurker",
        "npc",
        "L01 dynamic",
        [-3., 0.9, 8.],
        [0.65, 1.8, 0.65],
        "#b77d62",
    );
    game
}

fn demo() -> Replay {
    let step = |ticks, input| Step { ticks, input };
    let interact = Controls {
        interact: true,
        ..Default::default()
    };
    Replay {
        steps: vec![
            step(
                1,
                Controls {
                    start: true,
                    ..Default::default()
                },
            ),
            step(1, interact.clone()), // Open the curtain. The glass still blocks movement.
            step(30, Controls::default()),
            step(
                10,
                Controls {
                    aim_yaw: Some(90.),
                    ..Default::default()
                },
            ),
            step(1, interact),
            step(
                1,
                Controls {
                    button: "confirm".into(),
                    ..Default::default()
                },
            ),
            step(136, Controls::default()),
        ],
        expect: ["start", "interact:curtain", "interact:tank", "won"]
            .into_iter()
            .map(String::from)
            .collect(),
        phase: "won".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_template_reveals_the_alley_and_stores_half_a_liter() {
        let game = crate::template::create("survival", 1).unwrap();
        let errors = sim::validate(&game);
        assert!(errors.is_empty(), "{errors:?}");
        let before = sim::replay_at(&game, 1).unwrap();
        let after = sim::replay_at(&game, 32).unwrap();
        assert!(
            !before
                .actors
                .iter()
                .any(|a| a.id == "walker" || a.id == "lurker")
        );
        assert!(after.actors.iter().any(|a| a.id == "walker"));
        assert!(!after.actors.iter().any(|a| a.id == "lurker"));
        let result = sim::replay(&game).unwrap();
        assert_eq!(result.phase, "won");
        assert_eq!(result.score, 500);
    }
}
