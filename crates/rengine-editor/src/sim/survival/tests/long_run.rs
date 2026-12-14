//! T14 exercises the persisted State across seven world days. This is a
//! boundary test, not a winning input replay. Long journeys are repositioned,
//! minute boundaries are stepped, and gate crossings run at the normal 60 Hz.
use super::*;
use serde_json::Value;

fn farm() -> Game {
    let mut game = test_game();
    // Isolate persistence from starvation and the scenario victory deadline.
    game.health = 10_000;
    game.survival = Some(Settings {
        days: 0,
        start_minute: 0,
        half_extent: 100.,
        camera_yaw: 0,
        range: 3.,
        night: false,
        tide: false,
        weather: "rain".into(), // Keep crops watered for seven daylight cycles.
        ..Default::default()
    });
    game.actors.extend([
        object(
            "gate",
            "N11",
            "solid",
            [0., 1., -1.],
            [2., 2., 0.1],
            &["interactive", "opaque", "open"],
        ),
        object("hen", "L08", "npc", [4., 0.5, -3.], [0.5; 3], &["dynamic"]),
        object(
            "walker",
            "L01",
            "npc",
            [28., 0.9, 0.],
            [0.65, 1.8, 0.65],
            &["dynamic"],
        ),
        object(
            "trough",
            "N12",
            "prop",
            [1., 0.4, -2.],
            [0.5; 3],
            &["interactive"],
        ),
        object(
            "nest",
            "N13",
            "prop",
            [-1., 0.4, -2.],
            [0.5; 3],
            &["interactive"],
        ),
        object(
            "crop",
            "N07",
            "prop",
            [0., 0.2, -4.],
            [1., 0.3, 1.],
            &["interactive"],
        ),
        object("fodder", "N10", "prop", [1., 0.2, -3.], [0.2; 3], &["item"]),
        object("key", "I02", "prop", [1., 0.5, 0.], [0.1; 3], &["item"]),
        object(
            "car",
            "V05",
            "solid",
            [92., 0.75, 0.],
            [2., 1.5, 4.],
            &["interactive", "opaque"],
        ),
        object(
            "trunk",
            "V08",
            "prop",
            [92., 0.7, 2.1],
            [1.7, 1., 0.1],
            &["interactive", "dynamic"],
        ),
        object(
            "cargo",
            "W03",
            "prop",
            [92., 0.7, 2.1],
            [0.2; 3],
            &["item", "inside:trunk"],
        ),
    ]);
    game
}

fn inventory(sim: &mut Simulation) -> &mut Inventory {
    &mut sim.state.survival.as_mut().unwrap().inventory
}

// No jobs, rides, timed controls or sleep may straddle the skipped sub-ticks.
// Every world-minute transition still goes through Simulation::step, including
// the regular hunger, power, daylight, growth and livestock code.
fn until(sim: &mut Simulation, minute: u32) {
    assert!(state(sim).rider().is_none() && state(sim).job.is_none());
    while state(sim).minute() < minute {
        let skip = HZ - 1 - state(sim).ticks % HZ;
        sim.state.tick += skip;
        sim.state.elapsed += skip;
        sim.state.survival.as_mut().unwrap().ticks += skip;
        wait(sim, 1);
        assert_eq!(sim.state.phase, "playing");
    }
    assert_eq!(state(sim).ticks, minute * HZ);
    assert_eq!(state(sim).ticks, sim.state.tick);
}

fn vehicle(sim: &mut Simulation, code: &str) {
    let mut s = sim.state.survival.take().unwrap();
    s.vehicle_commit(
        sim,
        &Job {
            id: "car".into(),
            kind: "V05".into(),
            code: format!("ride.{code}"),
            ..Default::default()
        },
    )
    .unwrap();
    s.perceive(sim);
    sim.state.survival = Some(s);
}

fn item_ids(s: &State) -> BTreeMap<String, String> {
    let inv = serde_json::to_value(&s.inventory).unwrap();
    inv["records"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, r)| (id.clone(), r["kind"].as_str().unwrap().to_owned()))
        .collect()
}

fn checkpoint(sim: &mut Simulation, expected: &BTreeMap<String, String>, trips: u32, remote: bool) {
    let save = sim.save();
    let before: Value = serde_json::from_str(&save).unwrap();
    sim.load(&save).unwrap();
    let after: Value = serde_json::from_str(&sim.save()).unwrap();
    assert_eq!(before[2], after[2], "actor bodies changed at trip {trips}");
    assert_eq!(after[2].as_object().unwrap().len(), sim.game.actors.len());
    let stored = &after[1]["survival"];
    for field in ["inventory", "agents", "fleet", "ticks", "open"] {
        assert_eq!(
            before[1]["survival"][field], stored[field],
            "{field} on trip {trips}"
        );
    }
    let s = state(sim);
    assert_eq!(s.agents.len(), 2);
    assert!(!s.agents_invalid(sim) && !s.fleet_invalid(sim));
    assert!(s.agents.iter().any(|a| a.id == "hen"));
    let walker = stored["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "walker")
        .unwrap();
    assert_eq!(walker["sector"].is_array(), remote);
    assert_eq!(sim.state.hidden.contains("walker"), remote);
    assert!(!sim.state.hidden.contains("hen"));
    assert_eq!(s.rider(), remote.then_some("car"));
    let car = &stored["fleet"]["vehicles"]["car"];
    assert_eq!(car["running"], remote);
    assert_eq!(car["fuel"], 6000 - trips); // One idle minute per visit.
    assert_eq!(car["charge"], 60 - 2 * trips); // One ignition per visit.
    assert_eq!(car["fittings"], serde_json::json!(["trunk"]));
    let inv = &stored["inventory"];
    assert_eq!(inv["elapsed"], s.minute());
    assert_eq!(
        inv["records"]["cargo"]["owner"],
        serde_json::json!({"Inside":"trunk"})
    );
    assert_eq!(&item_ids(s), expected);
    s.inventory.validate(&sim.game.actors).unwrap();
}

#[test]
fn t14_seven_days_thirty_round_trips_preserve_farm_car_and_item_ids() {
    let mut sim = start(&farm());
    let inv = inventory(&mut sim);
    inv.apply("key", "I02", "pickup").unwrap();
    inv.apply("fodder", "N10", "pickup").unwrap();
    inv.apply("trough", "N12", "feed").unwrap();
    inv.apply("trough", "N12", "personal").unwrap();
    assert_eq!(inv.water("trough"), 250);
    assert_eq!(inv.water("@personal"), 250);

    let mut expected = item_ids(state(&sim));
    let mut serial = serde_json::to_value(&state(&sim).inventory).unwrap()["serial"]
        .as_u64()
        .unwrap();
    let mut trips = 0;
    for day in 0..7 {
        // Four trips per day and two additional stops on day one. At noon
        // the hen is fed while the player is in the distant vehicle.
        for minute in [180, 360, 540, 720, 1080, 1260] {
            if day != 0 && matches!(minute, 180 | 540) {
                continue;
            }
            let arrival = day * 1440 + minute;
            until(&mut sim, arrival - 1);
            sim.change("hero", |a| a.pos = [90.35, 0.9, 0.]);
            vehicle(&mut sim, "board");
            vehicle(&mut sim, "ignition");
            wait(&mut sim, HZ);
            trips += 1;
            assert_eq!(state(&sim).minute(), arrival);
            checkpoint(&mut sim, &expected, trips, true);
            vehicle(&mut sim, "exit");

            // Return out of sight of the walker. Walk through the same open
            // gate on every visit and check it is still traversable on reload.
            sim.change("hero", |a| a.pos = [0., 0.9, 0.]);
            for _ in 0..HZ {
                tap(
                    &mut sim,
                    Controls {
                        y: 1.,
                        ..Default::default()
                    },
                );
            }
            assert!(sim.actor("hero").pos[2] < -2.);
            assert!(state(&sim).open.contains("gate"));
            checkpoint(&mut sim, &expected, trips, false);
            for _ in 0..HZ {
                tap(
                    &mut sim,
                    Controls {
                        y: -1.,
                        ..Default::default()
                    },
                );
            }
            assert!(sim.actor("hero").pos[2].abs() < 0.001);
        }
        until(&mut sim, (day + 1) * 1440);
        let inv = inventory(&mut sim);
        let snapshot = serde_json::to_value(&*inv).unwrap();
        // One 250 mL ration and one feed unit yield exactly one egg. Later
        // returns must not respawn it. Each rainy day supplies 720 growth minutes.
        assert_eq!(inv.water("trough"), 0);
        assert_eq!(snapshot["records"]["trough"]["charge"], 0);
        assert_eq!(snapshot["records"]["nest"]["charge"], u32::from(day == 0));
        assert_eq!(snapshot["plots"]["crop"]["minutes"], 720);
        let mut grant = |kind: &str| {
            serial += 1;
            assert!(
                expected
                    .insert(format!("@{serial}"), kind.to_owned())
                    .is_none()
            );
        };
        if day == 0 {
            inv.apply("nest", "N13", "eggs").unwrap();
            grant("egg");
        }
        assert!(inv.apply("nest", "N13", "eggs").is_err());
        inv.apply("crop", "N07", "harvest").unwrap();
        for kind in ["K02", "N05", "K02"] {
            grant(kind);
        }
        inv.apply("crop", "N07", "sow").unwrap();
        assert!(!inv.has("N05"));
        checkpoint(&mut sim, &expected, trips, false);
    }
    assert_eq!(state(&sim).ticks, 7 * 1440 * HZ);
    assert_eq!(trips, 30);
    assert_eq!(expected.values().filter(|k| *k == "K02").count(), 14);
    assert_eq!(expected.values().filter(|k| *k == "egg").count(), 1);
}
