use super::*;
const CREAM: &str = "#FFEBC0";
const MARINE: &str = "#19455F";
const BRICK: &str = "#E3563E";

fn prop(id: &str, zone: &str, pos: [f32; 3], size: [f32; 3], color: &str) -> Actor {
    Actor {
        id: id.into(),
        zone: zone.into(),
        pos,
        size,
        color: color.into(),
        ..Actor::default()
    }
}
fn round(id: &str, pos: [f32; 3], size: [f32; 3], color: &str) -> Actor {
    Actor {
        shape: "sphere".into(),
        ..prop(id, "", pos, size, color)
    }
}

/// Both shops have their checkout on the road side and a striped sunshade
/// over the end windows. Decorations share the building's streaming group.
fn shop(out: &mut Vec<Actor>, zone: &str, side: f32, z: f32, tint: &str) {
    let key = format!("{zone}-{}", if side < 0. { 0 } else { 1 });
    let x = 6. * side;
    let awning = if zone == "port" { "#189C96" } else { BRICK };
    out.push(Actor {
        kind: "solid".into(),
        ..prop(&key, zone, [x, 2., z], [4., 4., 9.], tint)
    });
    let mut add = |part: &str, x: f32, y: f32, depth: f32, size, color: &str| {
        out.push(prop(
            &format!("{key}-{part}"),
            zone,
            [x, y, z + depth],
            size,
            color,
        ))
    };
    add("foot", x, 0.22, 0., [4.09, 0.45, 9.09], MARINE);
    add("cornice", x, 4., 0., [4.42, 0.23, 9.44], CREAM);
    add("roof", x, 4.31, 0., [4.21, 0.42, 9.21], awning);
    add("attic", x, 4.72, -0.18, [3.54, 0.41, 7.7], tint);
    add("chimney", x + side, 5.05, 2.45, [0.64, 1.31, 0.72], MARINE);
    add("pot", x + side, 5.76, 2.45, [0.82, 0.17, 0.90], CREAM);
    add("frame", x, 1.9, 4.515, [3.19, 2.32, 0.12], CREAM);
    add("glass", x, 1.92, 4.61, [2.92, 2.08, 0.11], MARINE);
    add("sill", x, 0.85, 4.7, [3.35, 0.18, 0.47], CREAM);
    for n in 0..3 {
        let dx = (n as f32 - 1.) * 0.93;
        add(
            &format!("pane-{n}"),
            x + dx,
            2.0,
            4.679,
            [0.815, 1.67, 0.044],
            "#509BB1",
        );
        add(
            &format!("pot-{n}"),
            x + dx,
            1.08,
            4.885,
            [0.54, 0.25, 0.21],
            "#CA603F",
        );
        add(
            &format!("herbs-{n}"),
            x + dx,
            1.28,
            4.885,
            [0.67, 0.20, 0.26],
            "#5AAB61",
        );
    }
    for n in 0..9 {
        let color = if n % 2 == 0 { awning } else { CREAM };
        add(
            &format!("shade-{n}"),
            x + (n as f32 - 4.) * 0.42,
            3.18,
            4.89,
            [0.42, 0.35, 0.87],
            color,
        );
    }
    for n in 0..4 {
        let dz = 3. - n as f32 * 2.;
        add(
            &format!("trim-{n}"),
            side * 3.97,
            1.83,
            dz,
            [0.19, 2.28, 1.62],
            CREAM,
        );
        add(
            &format!("window-{n}"),
            side * 3.85,
            1.83,
            dz,
            [0.09, 2.04, 1.41],
            MARINE,
        );
        add(
            &format!("glint-{n}"),
            side * 3.79,
            2.00,
            dz,
            [0.07, 1.66, 1.25],
            "#4C8C9F",
        );
        add(
            &format!("ledge-{n}"),
            side * 3.765,
            3.15,
            dz,
            [0.76, 0.235, 1.84],
            awning,
        );
    }
    add("sign", side * 3.46, 3.58, 3.09, [1.37, 0.81, 0.21], MARINE);
    add(
        "crossbar",
        side * 3.46,
        3.58,
        3.22,
        [0.79, 0.135, 0.07],
        CREAM,
    );
    add("post", side * 3.46, 3.58, 3.23, [0.2, 0.55, 0.07], CREAM);
}

pub(super) fn decorate(out: &mut Vec<Actor>) {
    out.extend([
        prop("sea", "", [0., -1.4, -31.], [260., 0.28, 250.], "#2DB3BA"),
        prop(
            "port-bank",
            "",
            [0., -0.86, 1.],
            [25., 1.53, 13.],
            "#73BB75",
        ),
        prop(
            "market-bank",
            "",
            [0., -0.86, -42.],
            [26., 1.53, 29.],
            "#90C777",
        ),
        prop("quay", "", [0., -0.62, -19.], [8.4, 1.19, 60.], "#DAC4A0"),
        prop("road", "", [0., -0.05, -19.], [6.25, 0.1, 60.], "#42516C"),
    ]);
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        shop(
            out,
            "port",
            s,
            0.,
            if i == 0 { "#55AAB6" } else { "#3C7799" },
        );
        shop(
            out,
            "market",
            s,
            -35.,
            if i == 0 { "#F6A150" } else { "#EB7B56" },
        );
        out.push(prop(
            &format!("paint-{i}"),
            "",
            [s * 2.75, 0.009, -19.],
            [0.085, 0.018, 60.],
            CREAM,
        ));
        out.push(prop(
            &format!("curb-{i}"),
            "",
            [s * 3.49, 0.04, -19.],
            [0.77, 0.15, 60.],
            "#EDCFAC",
        ));
        out.push(prop(
            &format!("rail-{i}"),
            "",
            [s * 3.72, 0.67, -16.5],
            [0.18, 0.17, 22.6],
            MARINE,
        ));
        for j in 0..12 {
            let z = -5.5 - j as f32 * 2.;
            out.push(prop(
                &format!("rail-{i}-{j}"),
                "",
                [s * 3.72, 0.46, z],
                [0.29, 0.86, 0.29],
                MARINE,
            ));
            out.push(prop(
                &format!("cap-{i}-{j}"),
                "",
                [s * 3.72, 0.91, z],
                [0.30, 0.09, 0.30],
                "#FFAD3F",
            ));
            if j % 4 == 2 {
                out.push(prop(
                    &format!("lamp-{i}-{j}"),
                    "",
                    [s * 3.72, 2.29, z],
                    [0.11, 2.71, 0.11],
                    MARINE,
                ));
                out.push(prop(
                    &format!("lantern-{i}-{j}"),
                    "",
                    [s * 3.72, 3.79, z],
                    [0.39, 0.57, 0.39],
                    "#FFF5AA",
                ));
                out.push(prop(
                    &format!("lid-{i}-{j}"),
                    "",
                    [s * 3.72, 4.13, z],
                    [0.54, 0.13, 0.54],
                    MARINE,
                ));
            }
        }
        for (j, z) in [5., -4.7, -28.9, -30., -41., -46.].into_iter().enumerate() {
            let x = s * (if j % 2 == 0 { 5.3 } else { 9.4 });
            out.push(prop(
                &format!("trunk-{i}-{j}"),
                "",
                [x, 1.18, z],
                [0.34, 2.62, 0.34],
                "#874F3B",
            ));
            out.push(round(
                &format!("crown-{i}-{j}"),
                [x, 2.67, z],
                [2.43, 2.3, 2.5],
                "#198870",
            ));
            out.push(round(
                &format!("bud-{i}-{j}"),
                [x + 0.25, 3.52, z],
                [1.98, 1.77, 1.91],
                "#79BE58",
            ));
        }
        for j in 0..12 {
            out.push(prop(
                &format!("wave-{i}-{j}"),
                "",
                [
                    s * (6.45 + ((j * 7) % 9) as f32),
                    -1.23,
                    -7. - j as f32 * 1.84,
                ],
                [1.45, 0.013, 0.11],
                "#A7E9DB",
            ));
        }
        for j in 0..4 {
            let x = s * (13. + j as f32 * 15.);
            out.push(round(
                &format!("headland-{i}-{j}"),
                [x, -2.1, -60. + j as f32 * 9.],
                [26., 16. + ((i + j) % 3) as f32 * 5., 22.],
                if j % 2 == 0 { "#499D91" } else { "#70B493" },
            ));
            out.push(round(
                &format!("cloud-{i}-{j}"),
                [
                    x * 0.74,
                    10.7 + (j % 2) as f32 * 1.55,
                    -63. + j as f32 * 10.,
                ],
                [13., 3.1, 5.2],
                "#FFFCF5",
            ));
        }
    }
    for j in 0..10 {
        out.push(prop(
            &format!("dash-{j}"),
            "",
            [0., 0.008, -5.75 - j as f32 * 2.28],
            [0.13, 0.016, 1.4],
            "#FFCA68",
        ));
    }
    for j in 0..8 {
        out.push(prop(
            &format!("crosswalk-{j}"),
            "",
            [(j as f32 - 3.5) * 0.65, 0.017, -29.6],
            [0.4, 0.034, 1.09],
            CREAM,
        ));
    }
    // A high-contrast landmark remains visible before the market streams in.
    for j in 0..5 {
        let width = 3.75 - j as f32 * 0.35;
        out.push(Actor {
            shape: "cylinder".into(),
            ..prop(
                &format!("tower-{j}"),
                "",
                [-1.1, 1. + j as f32 * 2., -49.],
                [width, 2., width],
                if j % 2 == 0 { CREAM } else { BRICK },
            )
        });
    }
    for (id, y, w, h, c) in [
        ("gallery", 10.2, 3.5, 0.4, MARINE),
        ("light", 11.13, 1.92, 1.47, "#FFDF5A"),
        ("dome", 12.16, 2.76, 0.61, BRICK),
        ("spire", 12.97, 0.25, 1.09, MARINE),
    ] {
        out.push(Actor {
            shape: "cylinder".into(),
            ..prop(id, "", [-1.1, y, -49.], [w, h, w], c)
        });
    }
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        out.push(prop(
            &format!("gate-pole-{i}"),
            "market",
            [s * 2.17, 1.36, -38.],
            [0.11, 2.72, 0.11],
            MARINE,
        ));
        out.push(prop(
            &format!("gate-flag-{i}"),
            "market",
            [s * 2.55, 2.4, -38.],
            [0.77, 0.62, 0.1],
            "#38EDAE",
        ));
    }
}
