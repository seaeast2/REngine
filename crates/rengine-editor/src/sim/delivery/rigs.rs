use crate::motion::{Bone, Clip, Key, Rig};
use std::collections::BTreeMap;

const INK: &str = "#142B40";
const IVORY: &str = "#FFF1C7";
const SUN: &str = "#FFB12D";
const RED: &str = "#F25342";
const SEA: &str = "#168785";
type Point = [f32; 3];

fn part(id: &str, parent: &str, offset: Point, size: Point, color: &str) -> Bone {
    Bone {
        id: id.into(),
        parent: parent.into(),
        offset,
        size,
        color: color.into(),
        ..Default::default()
    }
}

fn key(tick: u32, rot: Point) -> Key {
    Key {
        tick,
        rot,
        ..Default::default()
    }
}
fn shift(tick: u32, y: f32) -> Key {
    Key {
        tick,
        offset: [0., y, 0.],
        ..Default::default()
    }
}

pub(super) fn character(courier: bool) -> Rig {
    let coat = if courier { SEA } else { RED };
    let skin = "#C98861";
    let mut bones = vec![
        part("root", "", [0.; 3], [0.; 3], ""),
        part("jacket", "root", [0., 0.02, 0.], [0.49, 0.52, 0.34], coat),
        part("sash", "root", [0., -0.17, 0.], [0.51, 0.09, 0.35], INK),
        part("scarf", "root", [0., 0.27, 0.], [0.52, 0.11, 0.41], IVORY),
        part("face", "root", [0., 0.495, 0.], [0.46, 0.44, 0.44], skin),
        part(
            "hair",
            "face",
            [0., 0.03, 0.14],
            [0.49, 0.34, 0.21],
            "#4D3641",
        ),
        part("hat", "face", [0., 0.175, 0.], [0.55, 0.18, 0.53], coat),
        part("peak", "face", [0., 0.10, -0.148], [0.56, 0.066, 0.45], INK),
        part(
            "badge",
            "face",
            [0., 0.187, -0.268],
            [0.19, 0.08, 0.018],
            SUN,
        ),
    ];
    let mut tracks = BTreeMap::new();
    let mut seated = BTreeMap::from([(
        "root".into(),
        vec![Key {
            offset: [0., 0.055, -0.47],
            ..Default::default()
        }],
    )]);
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        let arm = format!("arm{i}");
        let leg = format!("leg{i}");
        bones.extend([
            part(
                &format!("eye{i}"),
                "face",
                [s * 0.11, -0.034, -0.228],
                [0.044, 0.088, 0.025],
                INK,
            ),
            Bone {
                center: [0., -0.155, 0.],
                ..part(
                    &arm,
                    "root",
                    [s * 0.31, 0.21, 0.],
                    [0.135, 0.35, 0.23],
                    coat,
                )
            },
            part(
                &format!("hand{i}"),
                &arm,
                [0., -0.40, 0.],
                [0.132, 0.16, 0.20],
                skin,
            ),
            Bone {
                center: [0., -0.23, 0.],
                ..part(&leg, "root", [s * 0.13, -0.21, 0.], [0.20, 0.47, 0.26], INK)
            },
            part(
                &format!("shoe{i}"),
                &leg,
                [0., -0.50, -0.036],
                [0.216, 0.145, 0.345],
                "#472C39",
            ),
            part(
                &format!("sole{i}"),
                &leg,
                [0., -0.553, -0.04],
                [0.224, 0.055, 0.35],
                IVORY,
            ),
        ]);
        if courier {
            tracks.insert(
                leg.clone(),
                vec![
                    key(0, [20. * s, 0., 0.]),
                    key(20, [-20. * s, 0., 0.]),
                    key(40, [20. * s, 0., 0.]),
                ],
            );
            tracks.insert(
                arm.clone(),
                vec![
                    key(0, [-18. * s, 0., 0.]),
                    key(20, [18. * s, 0., 0.]),
                    key(40, [-18. * s, 0., 0.]),
                ],
            );
        }
        seated.insert(leg, vec![key(0, [65., 0., 0.])]);
        seated.insert(arm, vec![key(0, [78., 0., 0.])]);
    }
    let mut clips = vec![];
    if courier {
        bones.extend([
            part("pack", "root", [0., 0.01, 0.25], [0.40, 0.44, 0.21], SUN),
            part(
                "flap",
                "pack",
                [0., 0.13, 0.11],
                [0.42, 0.15, 0.055],
                "#DC7133",
            ),
            part(
                "clasp",
                "pack",
                [0., 0.055, 0.15],
                [0.105, 0.115, 0.024],
                IVORY,
            ),
        ]);
        clips.push(Clip {
            id: "seat".into(),
            duration: 1,
            looping: true,
            tracks: seated,
        });
    } else {
        tracks.insert(
            "arm1".into(),
            vec![
                key(0, [0., 0., 117.]),
                key(20, [0., 0., 145.]),
                key(40, [0., 0., 117.]),
            ],
        );
        tracks.insert(
            "face".into(),
            vec![
                key(0, [0., 0., 0.]),
                key(20, [0., 0., 6.]),
                key(40, [0., 0., 0.]),
            ],
        );
    }
    clips.push(Clip {
        id: if courier { "walk" } else { "wave" }.into(),
        duration: 40,
        looping: true,
        tracks,
    });
    Rig {
        id: if courier { "courier" } else { "host" }.into(),
        bones,
        clips,
        ..Default::default()
    }
}

pub(super) fn van() -> Rig {
    let mut bones = vec![
        part("chassis", "", [0., -0.124, 0.], [1.61, 0.20, 2.32], INK),
        part("body", "", [0., 0.24, 0.], [1.74, 0.59, 2.35], SUN),
        part("stripe", "", [0., 0.39, 0.], [1.76, 0.10, 2.37], IVORY),
        part("cabin", "", [0., 0.847, 0.], [1.60, 0.65, 2.06], "#234963"),
        part(
            "rear_window",
            "",
            [0., 0.875, 1.045],
            [1.38, 0.365, 0.04],
            "#337493",
        ),
        part(
            "window_divider",
            "",
            [0., 0.875, 1.071],
            [0.055, 0.4, 0.035],
            INK,
        ),
        part("roof", "", [0., 1.245, 0.], [1.79, 0.19, 2.29], IVORY),
        part(
            "parcel",
            "",
            [0., 1.52, 0.10],
            [0.95, 0.36, 0.80],
            "#CC753B",
        ),
        part("tape", "parcel", [0., 0., 0.], [0.16, 0.38, 0.82], IVORY),
        part("bumper", "", [0., -0.01, 1.18], [1.79, 0.155, 0.19], INK),
        part("plate", "", [0., 0.055, 1.24], [0.45, 0.165, 0.1], IVORY),
        part("parcel_badge", "", [0., 0.29, 1.2], [0.52, 0.26, 0.06], RED),
    ];
    let mut tracks = BTreeMap::new();
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        bones.extend([
            Bone {
                rot: [0., 0., s * 28.],
                ..part(
                    &format!("envelope-{i}"),
                    "parcel_badge",
                    [s * 0.11, 0.027, 0.035],
                    [0.254, 0.045, 0.025],
                    IVORY,
                )
            },
            part(
                &format!("tail-{i}"),
                "body",
                [s * 0.685, -0.03, 1.195],
                [0.23, 0.29, 0.09],
                "#CB2635",
            ),
            part(
                &format!("signal-{i}"),
                "body",
                [s * 0.686, 0.048, 1.246],
                [0.16, 0.095, 0.045],
                IVORY,
            ),
            part(
                &format!("lamp-{i}"),
                "body",
                [s * 0.645, 0.01, -1.194],
                [0.31, 0.2, 0.085],
                IVORY,
            ),
            part(
                &format!("pillar-{i}"),
                "cabin",
                [s * 0.78, 0., 0.997],
                [0.14, 0.67, 0.115],
                SUN,
            ),
            part(
                &format!("door-{i}"),
                "cabin",
                [s * 0.80, 0., 0.0],
                [0.1, 0.67, 0.09],
                SUN,
            ),
            part(
                &format!("mirror-{i}"),
                "cabin",
                [s * 0.92, -0.1, -0.79],
                [0.25, 0.205, 0.11],
                INK,
            ),
            part(
                &format!("rail-{i}"),
                "roof",
                [s * 0.68, 0.121, 0.],
                [0.065, 0.09, 1.76],
                INK,
            ),
        ]);
        for (j, z) in [-0.73, 0.73].into_iter().enumerate() {
            let hub = format!("hub-{i}-{j}");
            bones.push(part(&hub, "", [s * 0.838, -0.159, z], [0.; 3], ""));
            // Four bars form an octagonal tyre. Only this local hub spins.
            for k in 0..4 {
                bones.push(Bone {
                    rot: [k as f32 * 45., 0., 0.],
                    ..part(
                        &format!("{hub}-tire-{k}"),
                        &hub,
                        [0.; 3],
                        [0.206, 0.55, 0.226],
                        INK,
                    )
                });
            }
            bones.push(part(
                &format!("{hub}-rim"),
                &hub,
                [s * 0.109, 0., 0.],
                [0.023, 0.266, 0.266],
                IVORY,
            ));
            tracks.insert(
                hub,
                (0..=4)
                    .map(|k| key(3 * k, [-90. * k as f32, 0., 0.]))
                    .collect(),
            );
        }
    }
    tracks.insert(
        "parcel".into(),
        vec![shift(0, 0.), shift(6, 0.027), shift(12, 0.)],
    );
    Rig {
        id: "mailvan".into(),
        bones,
        clips: vec![Clip {
            id: "roll".into(),
            duration: 12,
            looping: true,
            tracks,
        }],
        ..Default::default()
    }
}
