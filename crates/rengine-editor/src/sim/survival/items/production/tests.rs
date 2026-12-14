use super::*;

fn stage(input: &[(&str, &str, f32)]) -> (Vec<Actor>, Inventory) {
    let actors: Vec<_> = input
        .iter()
        .map(|&(id, k, x)| {
            let mut tags = vec![k.to_owned()];
            if matches!(k, "K02" | "K06" | "K15" | "W03") {
                tags.push("item".into());
            }
            Actor {
                id: id.into(),
                kind: "prop".into(),
                tags,
                pos: [x, 0.6, 0.],
                size: [0.5; 3],
                ..Default::default()
            }
        })
        .collect();
    let inv = Inventory::new(&actors);
    (actors, inv)
}

fn reload(inv: &mut Inventory, actors: &[Actor]) {
    let data = serde_json::to_vec(inv).unwrap();
    *inv = serde_json::from_slice(&data).unwrap();
    inv.validate(actors).unwrap();
}

#[test]
fn a_portion_keeps_its_id_age_and_water_cost_when_served() {
    let (actors, mut inv) = stage(&[
        ("stove", "K07", 0.),
        ("a", "K06", 1.),
        ("b", "K06", 2.),
        ("veg", "K02", 3.),
    ]);
    for (id, k) in [("a", "K06"), ("b", "K06"), ("veg", "K02")] {
        inv.apply(id, k, "pickup").unwrap();
    }
    inv.record_mut("veg").age = 24_000;
    inv.record_mut("@personal").liquid = water::Liquid {
        raw: 500,
        ..Default::default()
    };
    assert!(inv.apply("stove", "K07", "soup_one").is_err());
    assert!(inv.has("K02") && !inv.records["a"].active);
    inv.record_mut("@personal").liquid = water::Liquid {
        safe: 500,
        ..Default::default()
    };
    inv.apply("stove", "K07", "soup_one").unwrap();
    assert_eq!(inv.water("@personal"), 250);
    let id = inv.children("a").next().unwrap().0.clone();
    assert_eq!(inv.records[&id].age, 12_000);
    assert!(inv.apply("", "", "rinse:a").is_err());
    inv.apply("", "", &format!("serve:{id}")).unwrap();
    reload(&mut inv, &actors);
    assert_eq!(inv.children("b").next().unwrap().0, &id);
    assert_eq!(inv.records[&id].age, 12_000);
    assert_eq!(inv.children("a").count(), 0);
    inv.apply("", "", "rinse:a").unwrap();
    inv.apply("", "", &format!("ladle:{id}")).unwrap();
    assert_eq!(inv.records[&id].owner, Owner::Pack);
    assert_eq!(inv.water("@personal"), 0);
    assert!(inv.records["b"].active && !inv.records["a"].active);
    assert_eq!(inv.records.values().filter(|r| r.kind == "soup").count(), 1);
}

#[test]
fn heat_counts_powered_minutes_and_overheating_smoke_is_local() {
    let (actors, mut inv) = stage(&[("stove", "K07", 4.), ("veg", "K02", 0.)]);
    inv.record_mut("veg").owner = Owner::Inside("stove".into());
    inv.apply("stove", "K07", "timer:5").unwrap();
    inv.apply("stove", "K07", "heat").unwrap();
    inv.advance(2, true);
    inv.advance(9, false);
    assert!(!inv.recipe_powered("soup"));
    reload(&mut inv, &actors);
    inv.advance(1, true);
    assert_eq!(inv.records["stove"].progress, 2);
    assert_eq!(inv.production.timers["stove"], 3);
    inv.apply("stove", "K07", "heat").unwrap();
    inv.advance(3, true);
    assert_eq!(inv.records["stove"].progress, 5);
    assert!(!inv.records["stove"].active && !inv.records["veg"].spoiled());
    inv.apply("stove", "K07", "heat").unwrap();
    inv.advance(55, true);
    reload(&mut inv, &actors);
    assert!(!inv.records["stove"].active && inv.records["veg"].spoiled());
    assert!(inv.smoky_at([4., 1.6, 0.]));
    assert!(!inv.smoky_at([4., 5.2, 0.]) && !inv.smoky_at([8., 1.6, 0.]));
    inv.advance(30, true);
    assert!(!inv.smoky_at([4., 1.6, 0.]));
}

#[test]
fn interrupted_shower_and_empty_bottle_only_commit_completed_units() {
    let (actors, mut inv) = stage(&[("shower", "K13", 0.)]);
    for _ in 0..12 {
        inv.exposure([0., 0., 0.], true);
    }
    assert_eq!(inv.hygiene(), 40);
    inv.apply("shower", "K13", "shower_long").unwrap();
    reload(&mut inv, &actors);
    assert_eq!((inv.hygiene(), inv.water("@personal")), (65, 250));
    inv.apply("shower", "K13", "shower_long").unwrap();
    assert!(inv.apply("shower", "K13", "shower_long").is_err());
    assert_eq!((inv.hygiene(), inv.water("@personal")), (90, 0));
}

#[test]
fn waste_tank_and_local_spill_have_independent_cleanup() {
    let (actors, mut inv) = stage(&[
        ("toilet", "K14", 2.),
        ("bucket", "W03", 0.),
        ("kit", "K15", 0.),
    ]);
    inv.apply("bucket", "W03", "pickup").unwrap();
    inv.apply("kit", "K15", "pickup").unwrap();
    inv.record_mut("bucket").liquid.raw = 1500;
    inv.advance(0, false);
    for _ in 0..4 {
        inv.apply("toilet", "K14", "flush").unwrap();
    }
    assert!(
        inv.options("toilet", "K14")
            .iter()
            .any(|c| c.code == "flush" && c.confirm)
    );
    inv.apply("toilet", "K14", "flush").unwrap();
    assert_eq!(inv.records["toilet"].charge, 1000);
    assert_eq!(inv.production.spills["toilet"], 250);
    inv.apply("toilet", "K14", "empty_waste").unwrap();
    reload(&mut inv, &actors);
    inv.exposure([2., 4., 0.], false);
    inv.exposure([6., 0.9, 0.], false);
    assert_eq!(inv.hygiene(), 100);
    inv.exposure([2., 0.9, 0.], false);
    assert_eq!(inv.hygiene(), 85);
    inv.apply("toilet", "K14", "scrub").unwrap();
    inv.exposure([2., 0.9, 0.], false);
    assert_eq!(
        (inv.hygiene(), inv.water("bucket"), inv.water("@personal")),
        (85, 0, 500)
    );
}

#[test]
fn vents_shades_and_pending_weeding_apply_only_to_their_plot() {
    let (actors, mut inv) = stage(&[
        ("west", "C13", 0.),
        ("east", "C13", 6.),
        ("a", "N07", 1.),
        ("b", "N07", 5.),
        ("weed", "N08", 1.5),
    ]);
    inv.configure(360, "");
    inv.weather(true);
    inv.apply("west", "C13", "vent").unwrap();
    inv.apply("east", "C13", "shade").unwrap();
    inv.advance(30, false);
    assert_eq!((inv.plots["a"].moisture, inv.plots["a"].minutes), (55, 30));
    assert_eq!((inv.plots["b"].moisture, inv.plots["b"].minutes), (50, 15));
    for plot in inv.plots.values_mut() {
        plot.salt = 30;
    }
    inv.apply("weed", "N08", "weed").unwrap();
    reload(&mut inv, &actors);
    assert_eq!(inv.plots["a"].salt, 30);
    inv.advance(2, false);
    assert_eq!((inv.plots["a"].salt, inv.plots["b"].salt), (10, 30));
    assert_eq!((inv.plots["a"].minutes, inv.plots["b"].minutes), (32, 15));
}

#[test]
fn feed_and_nest_must_belong_to_the_same_pen() {
    // Shared radius but different gates. No matching feed in the east pen.
    let (actors, mut inv) = stage(&[
        ("west", "N11", 0.),
        ("east", "N11", 6.),
        ("nest-a", "N13", 5.),
        ("nest-z", "N13", 1.),
        ("trough", "N12", 1.),
        ("animal-a", "L08", 5.),
        ("animal-z", "L08", 1.),
    ]);
    inv.record_mut("trough").liquid.safe = 500;
    inv.record_mut("trough").charge = 2;
    inv.advance(720, false);
    assert_eq!(inv.records["nest-a"].charge, 0);
    assert_eq!(inv.records["nest-z"].charge, 1);
    assert_eq!(inv.water("trough"), 250);
    inv.apply("nest-z", "N13", "eggs").unwrap();
    reload(&mut inv, &actors);
    inv.advance(1440, false);
    assert_eq!(inv.records["nest-z"].charge, 1);
    assert_eq!(inv.records["nest-z"].progress, 2);
    assert_eq!(inv.records["nest-a"].progress, 0);
    assert_eq!(inv.water("trough"), 0);
}
