//! A/B regression matrix. Exercise each object's observation boundary
//! independently of whether a level happens to place another object nearby.
//! Economic results are checked by the transaction tests in items/tests.rs.
use super::*;

fn world(code: &str, front: bool) -> Simulation {
    let mut g = test_game();
    let z = if front { -0.94 } else { 0.94 };
    let item = matches!(
        code,
        "W03"
            | "W04"
            | "E01"
            | "E03"
            | "K01"
            | "K10"
            | "K12"
            | "K15"
            | "I01"
            | "I02"
            | "I03"
            | "I04"
            | "I05"
            | "I16"
    );
    let actor = match code {
        "A01" | "W07" => object(
            "sample",
            code,
            "prop",
            [0., 0.01, z],
            [1., 0.02, 0.8],
            if code == "W07" { &["interactive"] } else { &[] },
        ),
        "A02" => object(
            "sample",
            code,
            "solid",
            [0., 1., z],
            [1., 2., 0.15],
            &["opaque"],
        ),
        "A03" => object(
            "sample",
            code,
            "prop",
            [0., 3., z],
            [1., 0.1, 0.8],
            &["roof", "opaque"],
        ),
        "A13" => object(
            "sample",
            code,
            "prop",
            [0., 3.5, z],
            [1., 0.2, 0.8],
            &["opaque"],
        ),
        "F17" => object("sample", code, "prop", [0., 1., z], [1., 0.5, 0.2], &[]),
        "L01" | "L02" | "L03" => object(
            "sample",
            code,
            "npc",
            [0., 0.9, z],
            [0.65, 1.8, 0.65],
            &["dynamic"],
        ),
        "W10" => object(
            "sample",
            code,
            "prop",
            [0., 0.2, z],
            [0.5, 0.4, 0.5],
            &["dynamic"],
        ),
        "V01" => object(
            "sample",
            code,
            "solid",
            [0., 0.4, z],
            [0.5, 0.8, 0.5],
            &["dynamic", "interactive"],
        ),
        _ if item => object(
            "sample",
            code,
            "prop",
            [0., 0.8, z],
            [0.3; 3],
            &["item", "interactive", "dynamic"],
        ),
        _ => object(
            "sample",
            code,
            "solid",
            [0., 1., z],
            [0.8, 2., 0.4],
            &["interactive"],
        ),
    };
    g.actors.push(actor);
    g.survival.as_mut().unwrap().half_extent = 8.;
    g.survival.as_mut().unwrap().range = 5.;
    start(&g)
}

fn approach(code: &str) {
    let mut sim = world(code, true);
    let s = state(&sim);
    let at = Vec3::new(0., 1., -0.94);
    match code {
        "A01" => assert!(vision::seen(&s.sight.floor, 0, -4, 0)),
        "A02" => assert!(
            !s.scene.clear(Vec3::Y, Vec3::Y - 2. * Vec3::Z, "", false) && visible(&sim, "sample")
        ),
        "A03" => assert!(s.scene.inside(at) && !visible(&sim, "sample")),
        "A13" => assert!(s.scene.bridge(at) && !s.scene.clear(at, at + Vec3::Y * 4., "", false)),
        "F17" | "W10" | "L01" | "L02" | "L03" => {
            assert!(visible(&sim, "sample"));
            assert!(!s.sight.targets.iter().any(|id| id == "sample"));
        }
        _ => {
            let options = s.choices(&sim, "sample");
            assert!(
                !options.is_empty(),
                "{code} must be accessible from within reach"
            );
            assert!(
                options
                    .iter()
                    .all(|c| !c.label.is_empty() && c.units > 0 && c.ticks > 0 && c.noise <= 4)
            );
            let confirm = options[0].confirm;
            action(&mut sim);
            if confirm {
                assert!(state(&sim).confirm.is_some());
            } else if state(&sim).job.is_none() {
                assert!(
                    !state(&sim).notice.is_empty(),
                    "a denied action must explain its prerequisite"
                );
            } else {
                assert_eq!(state(&sim).job.as_ref().unwrap().id, "sample");
                tap(
                    &mut sim,
                    Controls {
                        button: "cancel".into(),
                        ..Default::default()
                    },
                );
                assert!(state(&sim).job.is_none());
            }
        }
    }
}
fn blind(code: &str) {
    let mut sim = world(code, false);
    let s = state(&sim);
    assert!(!visible(&sim, "sample"));
    assert!(s.choices(&sim, "sample").is_empty());
    assert!(!s.memory.known.contains_key("sample"));
    assert!(!vision::seen(&s.sight.floor, 0, 3, 0));
    let before = sim.actor("sample").pos;
    action(&mut sim);
    assert!(state(&sim).job.is_none());
    assert!(!state(&sim).open.contains("sample"));
    if !matches!(code, "L01" | "L02" | "L03") {
        assert_eq!(sim.actor("sample").pos, before);
    }
}

macro_rules! check {
    ($name:ident,$code:literal) => {
        mod $name {
            #[test]
            fn front() {
                super::approach($code);
            }
            #[test]
            fn rear() {
                super::blind($code);
            }
        }
    };
}
check!(a01, "A01");
check!(a02, "A02");
check!(a03, "A03");
check!(a04, "A04");
check!(a05, "A05");
check!(a06, "A06");
check!(a07, "A07");
check!(a08, "A08");
check!(a09, "A09");
check!(a10, "A10");
check!(a11, "A11");
check!(a12, "A12");
check!(a13, "A13");
check!(f01, "F01");
check!(f02, "F02");
check!(f03, "F03");
check!(f04, "F04");
check!(f05, "F05");
check!(f06, "F06");
check!(f07, "F07");
check!(f08, "F08");
check!(f09, "F09");
check!(f10, "F10");
check!(f16, "F16");
check!(f17, "F17");
check!(w01, "W01");
check!(w02, "W02");
check!(w03, "W03");
check!(w04, "W04");
check!(w05, "W05");
check!(w06, "W06");
check!(w07, "W07");
check!(w08, "W08");
check!(w09, "W09");
check!(w10, "W10");
check!(w11, "W11");
check!(e01, "E01");
check!(e02, "E02");
check!(e03, "E03");
check!(e04, "E04");
check!(e05, "E05");
check!(e06, "E06");
check!(e07, "E07");
check!(k01, "K01");
check!(k10, "K10");
check!(k12, "K12");
check!(k15, "K15");
check!(i01, "I01");
check!(i02, "I02");
check!(i03, "I03");
check!(i04, "I04");
check!(i05, "I05");
check!(i16, "I16");
check!(n01, "N01");
check!(n02, "N02");
check!(n03, "N03");
check!(v01, "V01");
check!(v02, "V02");
check!(l01, "L01");
check!(l02, "L02");
check!(l03, "L03");
check!(l06, "L06");
