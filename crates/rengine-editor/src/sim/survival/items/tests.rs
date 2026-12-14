use super::*;

fn actor(id: &str, kind: &str, item: bool) -> Actor {
    let mut tags = vec![kind.to_string()];
    if item {
        tags.push("item".into())
    }
    Actor {
        id: id.into(),
        tags,
        ..Default::default()
    }
}
fn setup() -> (Vec<Actor>, Inventory) {
    let actors = vec![
        actor("source", "W01", false),
        actor("tank", "W02", false),
        actor("jug", "W04", true),
        actor("b", "W03", true),
        actor("c", "W03", true),
        actor("sink", "W05", false),
        actor("cell", "E01", true),
        actor("cabinet", "F04", false),
        actor("key", "I02", true),
        actor("fridge", "K03", false),
        actor("box", "I01", true),
        actor("fresh", "K02", true),
        actor("snack", "K01", true),
        actor("charger", "E10", false),
        actor("stove", "K07", false),
        actor("pan", "K06", true),
        actor("seed", "N05", true),
        actor("plot", "N06", false),
        actor("filter", "W13", false),
        actor("bench", "C01", false),
        actor("feed", "N12", false),
        actor("nest", "N13", false),
        actor("goat", "L08", false),
    ];
    let inv = Inventory::new(&actors);
    (actors, inv)
}

fn perform(inv: &mut Inventory, id: &str, code: &str) -> Outcome {
    let k = inv
        .records
        .get(id)
        .map(|r| r.kind.clone())
        .unwrap_or_default();
    inv.apply(id, &k, code)
        .unwrap_or_else(|reason| panic!("{id}/{code}: {reason}"))
}

#[test]
fn jug_pours_are_interruptible_and_keep_their_owner_across_save() {
    let (actors, mut inv) = setup();
    inv.validate(&actors).unwrap();
    assert_eq!(inv.water("@personal"), 500);
    perform(&mut inv, "jug", "pickup");
    assert_eq!(inv.held(), Some("W04"));
    assert!(!inv.available("jug"));
    let job = inv.options("source", "W01").remove(0);
    assert_eq!((job.units, job.ticks), (16, 15));
    for _ in 0..job.units {
        perform(&mut inv, "source", &job.code);
    }
    for _ in 0..2 {
        perform(&mut inv, "tank", "pour");
    }
    assert_eq!((inv.water("jug"), inv.water("tank")), (3500, 500));
    let saved = serde_json::to_vec(&inv).unwrap();
    let mut loaded: Inventory = serde_json::from_slice(&saved).unwrap();
    loaded.validate(&actors).unwrap();
    assert_eq!(
        perform(&mut loaded, "", "drop").dropped.as_deref(),
        Some("jug")
    );
    assert!(loaded.available("jug"));
    perform(&mut loaded, "jug", "pickup");
    for _ in 0..14 {
        perform(&mut loaded, "tank", "pour");
    }
    assert_eq!(
        (
            loaded.water("source"),
            loaded.water("jug"),
            loaded.water("tank")
        ),
        (4000, 0, 4000)
    );
    assert!(loaded.apply("tank", "W02", "pour").is_err());
}

#[test]
fn two_bottles_transfer_without_using_personal_water_and_never_displace_excess() {
    let (_, mut inv) = setup();
    for id in ["b", "c"] {
        perform(&mut inv, id, "pickup");
    }
    let fill = inv.options("source", "W01").remove(0);
    assert_eq!(fill.units, 12);
    for _ in 0..12 {
        perform(&mut inv, "source", "fill");
    }
    assert_eq!(inv.held(), None);
    assert_eq!(inv.water("source"), 5000);
    for _ in 0..12 {
        perform(&mut inv, "tank", "pour");
    }
    assert_eq!(inv.water("tank"), 3000);
    assert_eq!(inv.water("@personal"), 500);
    inv.record_mut("tank").liquid.safe = 9900;
    perform(&mut inv, "source", "fill");
    perform(&mut inv, "tank", "pour");
    assert_eq!((inv.water("tank"), inv.water("b")), (10000, 150));
    assert_eq!(perform(&mut inv, "", "drink:b").thirst, -15.);
}

#[test]
fn raw_water_needs_a_filter_and_does_not_poison_a_public_tank() {
    let (actors, mut inv) = setup();
    perform(&mut inv, "b", "pickup");
    for _ in 0..4 {
        perform(&mut inv, "sink", "fill");
    }
    assert!(inv.apply("tank", "W02", "pour").is_err());
    assert!(inv.apply("", "", "drink:b").is_err());
    perform(&mut inv, "filter", "filter");
    assert_eq!(inv.children("filter").count(), 2);
    assert_eq!(inv.water("b"), 1000);
    perform(&mut inv, "tank", "pour");
    inv.validate(&actors).unwrap();
    assert_eq!(inv.water("tank"), 250);
}

#[test]
fn transfer_is_one_item_at_a_time_and_rejects_loops_and_unavailable_keys() {
    let (actors, mut inv) = setup();
    assert!(inv.apply("cabinet", "F04", "open").is_err());
    perform(&mut inv, "key", "pickup");
    perform(&mut inv, "cabinet", "open");
    perform(&mut inv, "cabinet", "all");
    assert!(inv.has("W03"));
    perform(&mut inv, "cabinet", "close");
    perform(&mut inv, "cabinet", "open");
    assert!(inv.children("cabinet").next().is_none());
    perform(&mut inv, "box", "pickup");
    perform(&mut inv, "bench", "open");
    let count = inv.children("bench").count();
    perform(&mut inv, "bench", "all");
    assert_eq!(inv.children("bench").count() + 1, count);
    perform(&mut inv, "", "favorite:key");
    perform(&mut inv, "bench", "store");
    assert!(inv.has("I02"));
    inv.validate(&actors).unwrap();
    inv.record_mut("box").owner = Owner::Inside("@bag".into());
    inv.record_mut("@bag").owner = Owner::Inside("box".into());
    assert!(inv.validate(&actors).is_err());
}

#[test]
fn spending_and_charging_use_the_same_cell_even_when_interrupted() {
    let (_, mut inv) = setup();
    assert!(!inv.spend(1));
    perform(&mut inv, "cell", "pickup");
    assert!(inv.spend(1));
    assert_eq!(inv.power(), 89);
    assert!(!inv.spend(90));
    perform(&mut inv, "charger", "plug");
    inv.advance(30, false);
    assert_eq!(inv.power(), 0);
    perform(&mut inv, "charger", "unplug");
    assert_eq!(inv.power(), 89);
    perform(&mut inv, "charger", "plug");
    inv.advance(1, true);
    perform(&mut inv, "charger", "unplug");
    assert!(inv.spend(90));
    assert!(inv.has("E01"));
    assert_eq!(inv.power(), 0);
}

#[test]
fn fridge_preserves_nested_food_and_repower_never_reverses_spoilage() {
    let (actors, mut inv) = setup();
    inv.record_mut("box").owner = Owner::Inside("fridge".into());
    inv.record_mut("fresh").owner = Owner::Inside("box".into());
    let other = inv.grant("K02", Owner::Inside("fridge".into()));
    inv.advance(4, true);
    assert_eq!(inv.records["fresh"].age, 1200);
    inv.advance(60, false);
    let age = inv.records["fresh"].age;
    assert_eq!(age, 1200 + 60 * 300 + 15 * (1..=60).sum::<u64>());
    assert_eq!(age, inv.records[&other].age);
    inv.advance(60, true);
    assert!(inv.records[&other].age > age);
    assert_eq!(inv.records["fresh"].age, inv.records[&other].age);
    inv.validate(&actors).unwrap();
}

#[test]
fn timed_consumption_and_recipes_change_resources_exactly_once() {
    let (actors, mut inv) = setup();
    for id in ["pan", "fresh", "snack"] {
        perform(&mut inv, id, "pickup");
    }
    let vegetable = inv.grant("K02", Owner::Pack);
    inv.advance(0, false);
    let before = serde_json::to_string(&inv).unwrap();
    assert!(inv.apply("stove", "K07", "soup").is_err());
    assert_eq!(before, serde_json::to_string(&inv).unwrap());
    inv.advance(0, true);
    inv.record_mut(&vegetable).favorite = true;
    assert!(inv.apply("stove", "K07", "soup").is_err());
    inv.record_mut(&vegetable).favorite = false;
    perform(&mut inv, "stove", "soup");
    assert_eq!(inv.water("@personal"), 0);
    assert_eq!(inv.records.values().filter(|r| r.kind == "soup").count(), 2);
    assert!(inv.has("K06"));
    assert_eq!(perform(&mut inv, "", "eat:snack").hunger, -15.);
    assert_eq!(perform(&mut inv, "", "eat:snack").hunger, -15.);
    assert!(inv.apply("", "", "eat:snack").is_err());
    inv.validate(&actors).unwrap();
}

fn long_game(extra: &[(&str, &str, bool)]) -> (Vec<Actor>, Inventory) {
    let (mut actors, _) = setup();
    actors.extend(extra.iter().map(|&(id, k, item)| actor(id, k, item)));
    let inv = Inventory::new(&actors);
    (actors, inv)
}

#[test]
fn vehicle_seats_require_removing_large_cargo_and_carts_count_the_contents_of_bags() {
    let (actors, mut inv) = long_game(&[("passenger", "V07", false), ("cart", "V03", false)]);
    perform(&mut inv, "jug", "pickup");
    perform(&mut inv, "passenger", "open");
    // A four-litre jug cannot fit in the small glove compartment.
    assert!(inv.apply("passenger", "V07", "put:jug").is_err());
    assert!(!inv.seat_blocked("passenger"));
    let bed = inv.grant("I14", Owner::Pack);
    perform(&mut inv, "passenger", &format!("put:{bed}"));
    assert!(inv.seat_blocked("passenger"));
    perform(&mut inv, "passenger", &format!("take:{bed}"));
    assert!(!inv.seat_blocked("passenger"));
    for _ in 0..3 {
        let bag = inv.grant("I01", Owner::Inside("cart".into()));
        for _ in 0..8 {
            inv.grant("fuel", Owner::Inside(bag.clone()));
        }
    }
    inv.validate(&actors).unwrap();
    let extra = inv.grant("I01", Owner::Pack);
    for _ in 0..5 {
        inv.grant("fuel", Owner::Inside(extra.clone()));
    }
    perform(&mut inv, "cart", "open");
    assert!(inv.apply("cart", "V03", &format!("put:{extra}")).is_err());
    assert!(inv.carried(&extra));
}

#[test]
fn seven_day_supply_loop_can_keep_both_tanks_full_in_dry_weather() {
    let (actors, mut inv) = long_game(&[
        ("market", "C09", false),
        ("voucher", "I15", true),
        ("east", "W15", false),
        ("garden", "N07", false),
        ("solar", "E14", false),
    ]);
    inv.configure(16 * 60, "porter");
    for id in ["b", "c", "voucher"] {
        perform(&mut inv, id, "pickup");
    }
    for tank in ["tank", "east"] {
        for _ in 0..12 {
            perform(&mut inv, "source", "fill");
        }
        for _ in 0..12 {
            perform(&mut inv, tank, "pour");
        }
    }
    for _ in 0..8 {
        perform(&mut inv, "sink", "fill");
    }
    perform(&mut inv, "jug", "pickup");
    for _ in 0..8 {
        perform(&mut inv, "source", "fill");
    }
    perform(&mut inv, "market", "trade");
    perform(&mut inv, "bench", "open");
    perform(&mut inv, "solar", "solar");
    let mut drunk = 0;
    for day in 1..=7 {
        inv.advance(8 * 60, false);
        perform(&mut inv, "market", "collect");
        let fuel = inv
            .records
            .iter()
            .find(|(_, r)| r.kind == "fuel" && r.owner == Owner::Pack)
            .unwrap()
            .0
            .clone();
        perform(&mut inv, "bench", &format!("put:{fuel}"));
        for _ in 0..if day == 7 { 2 } else { 6 } {
            let request = inv
                .options("", "")
                .into_iter()
                .find(|c| c.code.starts_with("drink:"))
                .unwrap();
            assert_eq!(perform(&mut inv, "", &request.code).thirst, -25.);
            drunk += 250;
        }
        if day == 7 {
            inv.advance(6 * 60, false);
            break;
        }
        inv.advance(16 * 60, false);
        assert!(inv.supplied());
        perform(&mut inv, "garden", "harvest");
        perform(&mut inv, "market", "trade");
        perform(&mut inv, "garden", "sow");
        for _ in 0..2 {
            perform(&mut inv, "garden", "irrigate");
        }
        inv = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
        inv.validate(&actors).unwrap();
    }
    assert_eq!(drunk, 9500);
    assert_eq!((inv.water("tank"), inv.water("east")), (3000, 3000));
    assert_eq!(inv.elapsed, 7 * 1440 + 360);
    inv.validate(&actors).unwrap();
}

#[test]
fn exchanging_at_midnight_pays_once_with_validated_save_and_restored_identity() {
    let (actors, mut inv) = long_game(&[("store", "C09", false), ("voucher", "I15", true)]);
    inv.configure(1438, "porter");
    assert_eq!(inv.limit(), 12000);
    perform(&mut inv, "voucher", "pickup");
    perform(&mut inv, "store", "trade");
    assert!(!inv.has("I15"));
    inv.advance(1, true);
    assert!(inv.apply("store", "C09", "collect").is_err());
    let data = serde_json::to_vec(&inv).unwrap();
    let mut restored: Inventory = serde_json::from_slice(&data).unwrap();
    restored.validate(&actors).unwrap();
    restored.advance(1, false);
    perform(&mut restored, "store", "collect");
    assert!(restored.has("filter"));
    assert!(restored.apply("store", "C09", "collect").is_err());
    assert!(!restored.has("fuel"));
    restored.validate(&actors).unwrap();
}

#[test]
fn electric_load_priority_only_uses_reserved_power_and_releases_it_on_full_charge() {
    let (actors, mut inv) = long_game(&[("board", "E08", false), ("generator", "E09", false)]);
    perform(&mut inv, "cell", "pickup");
    assert!(inv.spend(2));
    perform(&mut inv, "charger", "plug");
    perform(&mut inv, "generator", "generator");
    inv.advance(1, false);
    assert_eq!(inv.records["cell"].charge, 88);
    assert_eq!(inv.records["fridge"].thaw, 0);
    perform(&mut inv, "board", "priority");
    inv.advance(2, false);
    assert_eq!(inv.records["cell"].charge, 90);
    assert_eq!(inv.records["fridge"].thaw, 2);
    inv.advance(1, false);
    assert_eq!(inv.records["fridge"].thaw, 1);
    inv.advance(116, false);
    assert!(!inv.supplied());
    assert_eq!(inv.records["generator"].charge, 0);
    inv.validate(&actors).unwrap();
}

#[test]
fn rainfall_caps_at_capacity_and_closing_a_valve_preserves_the_source() {
    let (actors, mut inv) = long_game(&[("rain", "W12", false), ("valve", "W14", false)]);
    inv.weather(true);
    inv.advance(10, false);
    assert_eq!(inv.water("rain"), 0);
    perform(&mut inv, "rain", "rain");
    inv.advance(330, false);
    assert_eq!(inv.water("rain"), 8000);
    inv.weather(false);
    perform(&mut inv, "b", "pickup");
    perform(&mut inv, "sink", "fill");
    assert_eq!(inv.water("sink"), 1750);
    perform(&mut inv, "valve", "valve");
    inv.advance(2, false);
    assert_eq!((inv.water("sink"), inv.water("rain")), (1950, 7800));
    perform(&mut inv, "valve", "valve");
    inv.advance(10, false);
    assert_eq!((inv.water("sink"), inv.water("rain")), (1950, 7800));
    inv.validate(&actors).unwrap();
}

#[test]
fn raw_water_goes_to_laundry_before_potable_water_and_power_loss_freezes_dryer_progress() {
    let (actors, mut inv) = long_game(&[
        ("washer", "K10", false),
        ("dryer", "K11", false),
        ("towel", "K12", true),
    ]);
    perform(&mut inv, "towel", "pickup");
    perform(&mut inv, "b", "pickup");
    for _ in 0..2 {
        perform(&mut inv, "sink", "fill");
    }
    perform(&mut inv, "washer", "open");
    assert!(inv.apply("washer", "K10", "put:b").is_err());
    perform(&mut inv, "washer", "put:towel");
    perform(&mut inv, "washer", "close");
    perform(&mut inv, "washer", "wash");
    assert_eq!((inv.water("@personal"), inv.water("b")), (500, 0));
    inv.advance(15, true);
    perform(&mut inv, "washer", "open");
    perform(&mut inv, "washer", "take:towel");
    perform(&mut inv, "dryer", "open");
    perform(&mut inv, "dryer", "put:towel");
    perform(&mut inv, "dryer", "close");
    perform(&mut inv, "dryer", "dry");
    inv.advance(3, true);
    let wet = inv.records["towel"].wet;
    assert!((1..100).contains(&wet));
    inv.advance(120, false);
    assert_eq!(inv.records["towel"].wet, wet);
    inv.advance(25, true);
    assert_eq!(inv.records["towel"].wet, 0);
    inv.validate(&actors).unwrap();
}

#[test]
fn drying_an_authored_ingredient_survives_a_save_and_heating_needs_manual_restart() {
    let (actors, mut inv) = long_game(&[("rack", "K08", false)]);
    inv.record_mut("fresh").owner = Owner::Inside("rack".into());
    inv.advance(179, true);
    assert!(!inv.records["fresh"].dried());
    inv.weather(true);
    inv.advance(60, true);
    assert!(!inv.records["fresh"].dried());
    inv.weather(false);
    inv.advance(1, true);
    assert!(inv.records["fresh"].dried());
    inv.validate(&actors).unwrap();
    inv.record_mut("fresh").owner = Owner::Inside("stove".into());
    perform(&mut inv, "stove", "heat");
    let age = inv.records["fresh"].age;
    inv.advance(5, true);
    assert_eq!(inv.records["fresh"].age, age + 12000);
    inv.advance(5, false);
    inv.advance(5, true);
    assert_eq!(inv.records["fresh"].age, age + 24000);
    assert!(!inv.records["stove"].active);
    inv.validate(&actors).unwrap();
}

#[test]
fn fishing_and_frozen_food_wait_for_quiet_and_thaw() {
    let (actors, mut inv) = long_game(&[("fishery", "N09", false), ("freezer", "K04", false)]);
    inv.noise(3);
    inv.advance(19, true);
    assert!(inv.apply("fishery", "N09", "fish").is_err());
    inv.advance(1, true);
    for _ in 0..4 {
        perform(&mut inv, "fishery", "fish");
    }
    assert!(inv.apply("fishery", "N09", "fish").is_err());
    inv.record_mut("fresh").owner = Owner::Inside("freezer".into());
    let age = inv.records["fresh"].age;
    inv.advance(60, true);
    assert_eq!(inv.records["fresh"].age, age + 3600);
    inv.record_mut("fresh").owner = Owner::Pack;
    assert!(inv.apply("", "", "eat:fresh").is_err());
    inv.advance(30, false);
    perform(&mut inv, "", "eat:fresh");
    inv.advance(251, false);
    assert_eq!(inv.records["fishery"].charge, 1);
    inv.validate(&actors).unwrap();
}

#[test]
fn wet_items_can_be_unloaded_but_new_loads_and_invalid_owners_are_rejected() {
    let (actors, mut inv) = setup();
    for _ in 0..12 {
        inv.grant("fuel", Owner::Pack);
    }
    assert!(inv.overloaded());
    assert!(inv.apply("cell", "E01", "pickup").is_err());
    assert!(inv.available("cell"));
    inv.record_mut("cell").owner = Owner::Inside("missing".into());
    assert!(inv.validate(&actors).is_err());
}

#[test]
fn farm_and_nest_production_consume_finite_inputs_across_days() {
    let (actors, mut inv) = setup();
    perform(&mut inv, "seed", "pickup");
    perform(&mut inv, "plot", "sow");
    assert!(inv.apply("plot", "N06", "harvest").is_err());
    inv.record_mut("feed").liquid.safe = 250;
    inv.record_mut("feed").charge = 1;
    inv.advance(1080, false);
    perform(&mut inv, "plot", "harvest");
    assert!(inv.has("N05"));
    assert_eq!(inv.records["nest"].charge, 1);
    assert_eq!(inv.water("feed"), 0);
    perform(&mut inv, "nest", "eggs");
    inv.advance(6 * 1440, false);
    assert!(inv.apply("nest", "N13", "eggs").is_err());
    inv.validate(&actors).unwrap();
}

#[test]
fn selected_bottle_and_lid_prevent_cross_filling_and_open_storage() {
    let (actors, mut inv) = setup();
    for id in ["b", "c"] {
        perform(&mut inv, id, "pickup");
    }
    perform(&mut inv, "source", "draw:c");
    assert_eq!(
        (
            inv.water("source"),
            inv.water("b"),
            inv.water("c"),
            inv.water("@personal")
        ),
        (7750, 0, 250, 500)
    );
    for _ in 0..5 {
        perform(&mut inv, "source", "draw_all:c");
    }
    assert!(inv.apply("source", "W01", "draw_all:c").is_err());
    perform(&mut inv, "tank", "deposit:c");
    assert_eq!((inv.water("tank"), inv.water("c")), (250, 1250));
    perform(&mut inv, "", "cap:c");
    assert!(inv.apply("", "", "bag:c").is_err());
    perform(&mut inv, "", "cap:c");
    perform(&mut inv, "", "bag:c");
    let load = inv.load();
    perform(&mut inv, "", "zip:@bag");
    assert_eq!(inv.load(), load);
    assert!(inv.apply("", "", "drink:c").is_err());
    perform(&mut inv, "", "zip:@bag");
    perform(&mut inv, "", "drink:c");
    assert_eq!(inv.water("c"), 1000);
    perform(&mut inv, "sink", "tap");
    assert!(inv.apply("sink", "W05", "fill").is_err());
    assert_eq!(inv.water("sink"), 2000);
    inv.validate(&actors).unwrap();
}

#[test]
fn counter_surface_and_drawer_are_distinct_and_preserve_identity() {
    let (actors, mut inv) = long_game(&[
        ("desk", "F01", false),
        ("stand", "F08", false),
        ("umbrella", "I09", true),
    ]);
    perform(&mut inv, "umbrella", "pickup");
    perform(&mut inv, "", "wear:umbrella");
    assert!(inv.apply("jug", "W04", "pickup").is_err());
    perform(&mut inv, "", "remove:umbrella");
    perform(&mut inv, "jug", "pickup");
    assert!(inv.apply("", "", "wear:umbrella").is_err());
    perform(&mut inv, "source", "fill");
    perform(&mut inv, "desk", "place:jug");
    assert!(inv.held().is_none());
    assert!(inv.apply("desk", "F01", "place:@personal").is_err());
    perform(&mut inv, "desk", "open");
    perform(&mut inv, "desk", "put:umbrella");
    perform(&mut inv, "desk", "all");
    assert!(inv.has("I09"));
    assert!(!inv.has("W04"));
    perform(&mut inv, "desk", "close");
    perform(&mut inv, "desk", "lift:jug");
    perform(&mut inv, "stand", "place:jug");
    inv = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
    inv.validate(&actors).unwrap();
    perform(&mut inv, "stand", "lift:jug");
    assert_eq!(inv.water("jug"), 250);
    assert_eq!(inv.held_id(), Some("jug"));
}

#[test]
fn locker_and_bin_cannot_swallow_key_children_or_favorites() {
    let (actors, mut inv) = long_game(&[("trash", "F07", false), ("carton", "F06", false)]);
    perform(&mut inv, "key", "pickup");
    perform(&mut inv, "cabinet", "open");
    assert!(inv.apply("cabinet", "F04", "put:key").is_err());
    perform(&mut inv, "box", "pickup");
    perform(&mut inv, "", "remove:@bag");
    perform(&mut inv, "", "wear:box");
    perform(&mut inv, "", "bag:key");
    perform(&mut inv, "", "favorite:key");
    perform(&mut inv, "", "remove:box");
    assert!(inv.apply("cabinet", "F04", "put:box").is_err());
    perform(&mut inv, "trash", "open");
    perform(&mut inv, "trash", "put:box");
    assert!(inv.apply("trash", "F07", "all").is_err());
    assert!(inv.apply("trash", "F07", "bin:box").is_err());
    perform(&mut inv, "trash", "take:box");
    assert!(inv.has("I02"));
    perform(&mut inv, "snack", "pickup");
    perform(&mut inv, "trash", "put:snack");
    assert!(
        inv.options("trash", "F07")
            .iter()
            .any(|c| c.code == "bin:snack" && c.confirm)
    );
    perform(&mut inv, "trash", "bin:snack");
    perform(&mut inv, "trash", "close");
    perform(&mut inv, "trash", "open");
    assert!(inv.children("trash").next().is_none());
    perform(&mut inv, "carton", "open");
    perform(&mut inv, "carton", "put:box");
    perform(&mut inv, "carton", "close");
    assert!(inv.apply("carton", "F06", "fold").is_err());
    perform(&mut inv, "carton", "open");
    perform(&mut inv, "carton", "take:box");
    perform(&mut inv, "carton", "close");
    perform(&mut inv, "carton", "fold");
    assert!(inv.apply("carton", "F06", "open").is_err());
    perform(&mut inv, "carton", "fold");
    inv.validate(&actors).unwrap();
}

#[test]
fn towel_absorption_is_bounded_by_both_person_and_cloth() {
    let (actors, mut inv) = long_game(&[("rag", "K12", true), ("bed", "F11", false)]);
    perform(&mut inv, "rag", "pickup");
    assert!(inv.apply_with_wet("", "", "wipe:rag", 0.).is_err());
    for (wet, expected) in [(11., 11.), (99., 50.), (41., 39.)] {
        let delta = inv.apply_with_wet("", "", "wipe:rag", wet).unwrap().wet;
        assert_eq!(delta, -expected);
    }
    assert!(inv.apply_with_wet("", "", "wipe:rag", 100.).is_err());
    perform(&mut inv, "", "wring:rag");
    assert_eq!(inv.records["rag"].wet, 20);
    inv.dampen_sheet("bed", 67.);
    assert!(inv.apply("bed", "F11", "linen").is_err());
    inv.grant("C04", Owner::Pack);
    perform(&mut inv, "bed", "linen");
    assert_eq!(inv.sheet_wet("bed"), 0);
    assert!(
        inv.records
            .values()
            .any(|r| r.kind == "C04" && r.wet == 67 && r.owner == Owner::Pack)
    );
    inv.validate(&actors).unwrap();
}

#[test]
fn playback_resumes_on_another_device_and_rewards_the_clue_only_once() {
    let (actors, mut inv) = long_game(&[
        ("player1", "E12", false),
        ("player2", "E12", false),
        ("tape", "I12", true),
        ("floor", "F14", false),
    ]);
    assert!(inv.options("floor", "F14").is_empty());
    perform(&mut inv, "tape", "pickup");
    perform(&mut inv, "player1", "insert:tape");
    perform(&mut inv, "player1", "play");
    assert_eq!(inv.media_noise("player1"), 1);
    perform(&mut inv, "player1", "volume");
    assert_eq!(inv.media_noise("player1"), 3);
    inv.advance(14, true);
    inv.advance(15, false);
    assert_eq!(inv.media_noise("player1"), 0);
    perform(&mut inv, "player1", "eject");
    perform(&mut inv, "player2", "insert:tape");
    assert!(inv.apply("player2", "E12", "play").is_err());
    assert_eq!(inv.records["tape"].progress, 14);
    inv.advance(0, true);
    perform(&mut inv, "player2", "play");
    inv.advance(16, true);
    assert!(inv.discoverable("floor"));
    perform(&mut inv, "player2", "play");
    inv.advance(30, true);
    perform(&mut inv, "player2", "eject");
    perform(&mut inv, "", "read:tape");
    assert_eq!(inv.skills["탐색"], 1);
    perform(&mut inv, "floor", "open");
    perform(&mut inv, "floor", "all");
    assert!(inv.has("I15"));
    inv.validate(&actors).unwrap();
}

#[test]
fn furniture_reassembly_requires_its_own_parts_and_returns_no_duplicates() {
    let (actors, mut inv) = long_game(&[("desk", "F15", false), ("tool", "C02", true)]);
    perform(&mut inv, "tool", "pickup");
    perform(&mut inv, "desk", "dismantle");
    let next_id = inv.serial;
    let part = inv
        .records
        .iter()
        .find(|(_, v)| v.kind == "panel")
        .unwrap()
        .0
        .clone();
    perform(&mut inv, "bench", "open");
    perform(&mut inv, "bench", &format!("put:{part}"));
    let snapshot = serde_json::to_string(&inv).unwrap();
    assert!(
        inv.apply("desk", "F15", "assemble")
            .unwrap_err()
            .contains("가구 판")
    );
    assert_eq!(serde_json::to_string(&inv).unwrap(), snapshot);
    perform(&mut inv, "bench", &format!("take:{part}"));
    perform(&mut inv, "desk", "assemble");
    perform(&mut inv, "desk", "dismantle");
    assert_eq!(inv.serial, next_id);
    assert_eq!(inv.records["tool"].progress, 3);
    assert_eq!(inv.records[&part].owner, Owner::Pack);
    inv.validate(&actors).unwrap();
}

#[test]
fn pen_harvest_and_media_bookmarks_survive_reload_and_do_not_duplicate() {
    let (actors, mut inv) = long_game(&[("kit", "K15", true), ("book", "I11", true)]);
    inv.clean_pen();
    assert!(!inv.has("compost"));
    perform(&mut inv, "kit", "pickup");
    perform(&mut inv, "book", "pickup");
    inv.clean_pen();
    perform(&mut inv, "", "read:book");
    perform(&mut inv, "", "drop:book");
    inv.advance(719, true);
    inv = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
    inv.clean_pen();
    assert_eq!(
        inv.records.values().filter(|v| v.kind == "compost").count(),
        1
    );
    inv.advance(1, true);
    inv.clean_pen();
    assert_eq!(
        inv.records.values().filter(|v| v.kind == "compost").count(),
        2
    );
    perform(&mut inv, "book", "pickup");
    for _ in 0..4 {
        perform(&mut inv, "", "read:book");
    }
    assert_eq!(inv.skills["설비"], 1);
    assert_eq!(inv.records["book"].progress, 4);
    inv.validate(&actors).unwrap();
}

#[test]
fn reclaiming_and_maturing_scraps_is_exclusive_and_returns_same_jar() {
    let (actors, mut inv) = long_game(&[("pot", "K09", true), ("heap", "K16", false)]);
    perform(&mut inv, "fresh", "pickup");
    perform(&mut inv, "pot", "pickup");
    inv.advance(5, true);
    perform(&mut inv, "stove", "preserve");
    assert!(!inv.has("K09"));
    let food = inv
        .records
        .iter()
        .find(|(_, r)| r.kind == "pickle")
        .unwrap()
        .0
        .clone();
    assert_eq!(inv.records[&food].age, 6000);
    inv.validate(&actors).unwrap();
    perform(&mut inv, "", &format!("unseal:{food}"));
    assert_eq!(inv.records["pot"].owner, Owner::Pack);
    inv.advance(1440, false);
    perform(&mut inv, "heap", "retrieve");
    perform(&mut inv, "heap", "compost");
    inv.advance(719, false);
    perform(&mut inv, "heap", "retrieve");
    assert_eq!(inv.records[&food].owner, Owner::Pack);
    assert!(inv.records[&food].spoiled());
    perform(&mut inv, "heap", "compost");
    inv.advance(720, false);
    perform(&mut inv, "heap", "retrieve");
    assert_eq!(inv.records[&food].owner, Owner::Used);
    assert_eq!(
        inv.records.values().filter(|v| v.kind == "compost").count(),
        2
    );
    assert!(inv.apply("heap", "K16", "retrieve").is_err());
    inv.validate(&actors).unwrap();
}

#[test]
fn bundled_materials_preserve_mass_and_avoid_automatic_use_of_favorites() {
    let (actors, mut inv) = long_game(&[("sack", "I13", true)]);
    perform(&mut inv, "sack", "pickup");
    for _ in 0..4 {
        inv.grant("C03", Owner::Pack);
    }
    let keep = inv.grant("C03", Owner::Pack);
    inv.record_mut(&keep).favorite = true;
    let before = inv.load();
    perform(&mut inv, "", "bundle:C03:sack");
    assert_eq!(inv.children("sack").count(), 4);
    assert_eq!(inv.load().0, before.0);
    assert!(inv.load().1 < before.1);
    assert_eq!(inv.records[&keep].owner, Owner::Pack);
    assert_eq!(inv.records["@personal"].owner, Owner::Pack);
    perform(&mut inv, "", "unpack:sack");
    assert_eq!(inv.load(), before);
    inv.validate(&actors).unwrap();
}

#[test]
fn selected_repairs_preserve_other_assets_and_repeated_crafts_commit_one_at_a_time() {
    let (actors, mut inv) = long_game(&[
        ("tool", "C02", true),
        ("parts", "C06", true),
        ("sew", "C05", false),
        ("shirt", "I06", true),
        ("gen", "E09", false),
    ]);
    for id in ["tool", "parts", "shirt"] {
        perform(&mut inv, id, "pickup");
    }
    inv.record_mut("gen").wear = 80;
    inv.record_mut("gen").charge = 73;
    perform(&mut inv, "gen", "fix_device");
    assert_eq!(inv.records["gen"].wear, 30);
    assert_eq!(inv.records["gen"].charge, 73);
    assert_eq!(inv.records["tool"].progress, 1);
    assert!(!inv.has("C06"));
    inv.grant("C04", Owner::Pack);
    inv.grant("thread", Owner::Pack);
    inv.record_mut("shirt").wet = 40;
    assert!(inv.apply("sew", "C05", "patch:shirt").is_err());
    assert!(inv.has("thread"));
    inv.record_mut("shirt").wet = 0;
    perform(&mut inv, "sew", "patch:shirt");
    assert_eq!(inv.records["shirt"].wear, 5);
    for _ in 0..2 {
        inv.grant("bolt", Owner::Pack);
        inv.grant("cord", Owner::Pack);
        inv.grant("cord", Owner::Pack);
    }
    let request = inv
        .options("bench", "C01")
        .into_iter()
        .find(|c| c.code == "anchors")
        .unwrap();
    assert_eq!(request.units, 2);
    perform(&mut inv, "bench", "anchors");
    assert_eq!(
        inv.records.values().filter(|v| v.kind == "anchor").count(),
        1
    );
    perform(&mut inv, "bench", "anchors");
    assert!(inv.apply("bench", "C01", "anchors").is_err());
    inv.validate(&actors).unwrap();
}

#[test]
fn paused_wash_retains_drum_and_does_not_charge_for_water_twice() {
    let (actors, mut inv) = long_game(&[("washer", "K10", false), ("shirt", "I06", true)]);
    perform(&mut inv, "shirt", "pickup");
    perform(&mut inv, "washer", "open");
    perform(&mut inv, "washer", "put:shirt");
    perform(&mut inv, "washer", "close");
    perform(&mut inv, "washer", "wash");
    inv.advance(6, true);
    perform(&mut inv, "washer", "pause");
    inv.advance(60, true);
    assert_eq!(inv.records["washer"].progress, 9);
    assert_eq!(inv.water("@personal"), 0);
    perform(&mut inv, "washer", "resume");
    inv.advance(9, true);
    assert_eq!(inv.records["shirt"].wet, 100);
    assert_eq!(inv.records["shirt"].wear, 26);
    assert!(!inv.records["washer"].active);
    inv.validate(&actors).unwrap();
}

#[test]
fn each_shelf_hides_other_slots_and_bulk_take_never_crosses_them() {
    for (kind, last) in [("F02", 2u8), ("F03", 3u8)] {
        let mut lower = actor("lower", "K01", true);
        lower
            .tags
            .extend(["inside:shelf".to_owned(), format!("shelf:{last}")]);
        let mut upper = actor("upper", "K02", true);
        upper.tags.push("inside:shelf".into());
        let actors = vec![actor("shelf", kind, false), lower, upper];
        let mut inv = Inventory::new(&actors);
        assert!(!inv.available("lower"));
        perform(&mut inv, "shelf", "open");
        let options = inv.options("shelf", kind);
        assert!(options.iter().any(|c| c.code == "all" && c.units == 1));
        assert!(options.iter().any(|c| c.code == "take:upper"));
        assert!(!options.iter().any(|c| c.code == "take:lower"));
        assert!(inv.apply("shelf", kind, "take:lower").is_err());
        perform(&mut inv, "shelf", "all");
        assert!(inv.apply("shelf", kind, "all").is_err());
        let select = format!("shelf:{last}");
        perform(&mut inv, "shelf", &select);
        perform(&mut inv, "shelf", "put:upper");
        perform(&mut inv, "shelf", "close");
        inv = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
        inv.validate(&actors).unwrap();
        perform(&mut inv, "shelf", "open");
        assert!(
            !inv.options("shelf", kind)
                .iter()
                .any(|c| c.code.starts_with("take:"))
        );
        assert!(
            inv.options("shelf", kind)
                .iter()
                .any(|c| c.code == select && c.ticks == 30)
        );
        perform(&mut inv, "shelf", &select);
        perform(&mut inv, "shelf", "all");
        perform(&mut inv, "shelf", "all");
        assert!(inv.has("K01") && inv.has("K02"));
        assert_eq!(inv.records["lower"].shelf, 0);
        assert_eq!(inv.records["upper"].shelf, 0);
        inv.validate(&actors).unwrap();
        inv.record_mut("upper").shelf = last;
        assert!(inv.validate(&actors).is_err());
    }
}

#[test]
fn table_rotates_a_fitting_footprint_and_respects_clearance_and_occupancy() {
    let mut table = actor("table", "F08", false);
    table.pos = [0., 0.5, 0.];
    table.size = [0.7, 1., 0.4];
    let mut overhead = actor("overhead", "A03", false);
    overhead.tags.push("roof".into());
    overhead.pos = [0., 1.6, 0.];
    overhead.size = [2., 0.2, 2.];
    let mut wide = actor("wide", "K01", true);
    wide.size = [0.72, 0.18, 0.35];
    let mut tall = actor("tall", "W03", true);
    tall.size = [0.2, 0.55, 0.2];
    let mut fits = actor("fits", "W04", true);
    fits.size = [0.38, 0.48, 0.66];
    let actors = vec![table, overhead, wide, tall, fits];
    let mut inv = Inventory::new(&actors);
    for id in ["wide", "tall", "fits"] {
        perform(&mut inv, id, "pickup");
    }
    assert!(inv.apply("table", "F08", "place:wide").is_err());
    assert!(inv.apply("table", "F08", "place:tall").is_err());
    assert_eq!(inv.held_id(), Some("fits"));
    perform(&mut inv, "table", "place:fits");
    assert!(inv.apply("table", "F08", "place:@map").is_err());
    inv.validate(&actors).unwrap();
    perform(&mut inv, "table", "lift:fits");
    assert_eq!(inv.held_id(), Some("fits"));
}

#[test]
fn key_ring_only_remembers_successfully_examined_locks_and_keeps_key_identity() {
    let mut actors = vec![
        actor("red", "I02", true),
        actor("east", "F04", false),
        actor("gate", "A05", false),
        actor("other", "A05", false),
        actor("blue", "I02", true),
        actor("west", "F04", false),
    ];
    for (i, a) in actors.iter_mut().enumerate() {
        a.tags.push(if i < 4 {
            "key:red".into()
        } else {
            "key:blue".into()
        });
    }
    let mut inv = Inventory::new(&actors);
    perform(&mut inv, "red", "pickup");
    perform(&mut inv, "", "ring:red");
    perform(&mut inv, "", "tag_key:red");
    assert!(inv.key_fits("gate"));
    assert!(!inv.record_lock("west"));
    assert!(inv.apply("west", "F04", "open").is_err());
    assert_eq!(inv.lock_hint("west"), "열쇠 대조 전");
    assert!(inv.record_lock("gate"));
    assert_eq!(inv.lock_hint("other"), "열쇠 대조 전");
    assert!(!inv.list().join(" ").contains("other"));
    perform(&mut inv, "east", "locker");
    let label = inv.item_label("red");
    assert!(label.contains("출입문 1") && label.contains("사물함 2") && label.contains("빨강"));
    for hidden in ["red", "key:", "gate", "east", "other", "west"] {
        assert!(!label.contains(hidden));
        assert!(!inv.lock_hint("gate").contains(hidden));
    }
    perform(&mut inv, "east", "open");
    perform(&mut inv, "", "unring:red");
    assert!(inv.apply("east", "F04", "put:red").is_err());
    perform(&mut inv, "blue", "pickup");
    perform(&mut inv, "east", "put:blue");
    assert!(!inv.key_fits("west"));
    perform(&mut inv, "east", "take:blue");
    perform(&mut inv, "", "ring:blue");
    inv = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
    inv.validate(&actors).unwrap();
    assert!(inv.key_fits("west"));
    assert!(inv.lock_hint("gate").contains("빨강"));
    perform(&mut inv, "", "drop:red");
    assert!(!inv.key_fits("gate"));
    assert!(inv.lock_hint("gate").contains("현재 없음"));
}

#[test]
fn starter_and_spare_cells_preserve_fractional_time_between_radios_and_save() {
    let (actors, mut inv) = long_game(&[
        ("north", "E05", false),
        ("south", "E05", false),
        ("spare", "I04", true),
    ]);
    inv.restore_cell("flashlight", 10800);
    assert_eq!(inv.cell_ticks("flashlight"), Some(10800));
    assert!(inv.set_cell_ticks("flashlight", 6041));
    assert!(!inv.set_cell_ticks("flashlight", 6042));
    assert!(inv.eject_cell("flashlight", 9000).is_err());
    inv.eject_cell("flashlight", 6040).unwrap();
    inv.restore_cell("flashlight", 10800);
    assert!(!inv.cell_installed("flashlight"));
    assert_eq!(inv.insert_cell("radio:north").unwrap(), 6040);
    assert!(inv.insert_cell("radio:south").is_err());
    assert!(inv.insert_cell("radio:missing").is_err());
    perform(&mut inv, "spare", "pickup");
    perform(&mut inv, "", "bag:spare");
    perform(&mut inv, "", "zip:@bag");
    assert!(inv.insert_cell("flashlight").is_err());
    perform(&mut inv, "", "zip:@bag");
    assert_eq!(inv.insert_cell("flashlight").unwrap(), 10800);
    assert!(inv.insert_cell("flashlight").is_err());
    inv.eject_cell("radio:north", 5001).unwrap();
    assert_eq!(inv.insert_cell("radio:south").unwrap(), 5001);
    assert!(!inv.cell_installed("radio:north"));
    inv = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
    inv.restore_layout(&actors);
    inv.restore_cell("flashlight", 10800);
    assert_eq!(inv.cell_ticks("radio:south"), Some(5001));
    assert_eq!(inv.cell_ticks("flashlight"), Some(10800));
    inv.eject_cell("flashlight", 0).unwrap();
    assert_eq!(inv.records["spare"].charge, 0);
    assert!(inv.insert_cell("flashlight").is_err());
    inv.validate(&actors).unwrap();
    inv.record_mut("spare").owner = Owner::Inside("@cell.radio:south".into());
    assert!(inv.validate(&actors).is_err());
}

#[test]
fn legacy_minute_charge_is_upgraded_once_and_missing_fields_deserialize() {
    let (actors, mut inv) = long_game(&[("old", "I04", true)]);
    perform(&mut inv, "old", "pickup");
    inv.record_mut("old").charge = 17;
    let mut state = serde_json::to_value(&inv).unwrap();
    state.as_object_mut().unwrap().remove("gear");
    state.as_object_mut().unwrap().remove("layout");
    for record in state["records"].as_object_mut().unwrap().values_mut() {
        record.as_object_mut().unwrap().remove("cell_ticks");
        record.as_object_mut().unwrap().remove("shelf");
    }
    let mut loaded: Inventory = serde_json::from_value(state).unwrap();
    loaded.restore_layout(&actors);
    loaded.restore_cell("flashlight", 719);
    loaded.restore_cell("flashlight", 10800);
    assert_eq!(loaded.cell_ticks("flashlight"), Some(719));
    assert_eq!(loaded.insert_cell("radio").unwrap(), 17 * 60);
    loaded.validate(&actors).unwrap();
}

#[test]
fn site_uses_nearby_terrain_or_authored_override_and_keeps_its_observation_on_load() {
    let mut shore = actor("shore", "N04", false);
    shore.pos = [-26., 0.15, 36.];
    let mut salt = actor("salt", "N15", false);
    salt.pos = [-24., 0.04, 39.];
    let mut woods = actor("woods", "N04", false);
    woods.pos = shore.pos;
    woods.tags.push("terrain:forest".into());
    let mut distant = actor("distant", "N04", false);
    distant.pos = [10., 0., 0.];
    let mut muddy = actor("ground", "A01", false);
    muddy.pos = [15., 0., 0.];
    muddy.size = [12., 0.1, 3.];
    muddy.tags.push("terrain:wetland".into());
    let actors = vec![salt, woods, shore, distant, muddy];
    let mut inv = Inventory::new(&actors);
    inv.configure(360, "porter");
    for (id, label) in [("shore", "갯가"), ("woods", "숲"), ("distant", "습지")] {
        let options = inv.options(id, "N04");
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].code, "survey");
        assert!(options[0].label.contains(label), "{id}: {:?}", options[0]);
        assert!(inv.apply(id, "N04", "gather").is_err());
        perform(&mut inv, id, "survey");
    }
    let before = inv.options("shore", "N04");
    assert!(before[0].label.contains("퇴비"));
    assert!(inv.options("woods", "N04")[0].label.contains("판재"));
    assert!(inv.options("distant", "N04")[0].label.contains("사료"));
    inv = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
    inv.restore_layout(&actors);
    inv.validate(&actors).unwrap();
    assert_eq!(inv.options("shore", "N04"), before);
    perform(&mut inv, "shore", "gather_alt");
    assert!(inv.has("C03"));
    assert!(!inv.has("compost"));
    assert!(inv.apply("shore", "N04", "gather").is_err());
    assert_eq!(inv.records["shore"].progress, 720);
    inv.advance(360, true);
    assert!(inv.apply("woods", "N04", "gather").is_err());
    assert_eq!(inv.options("woods", "N04")[0].code, "survey");
    inv.advance(360, false);
    assert_eq!(inv.options("shore", "N04")[0].code, "survey");
    inv.validate(&actors).unwrap();
}

#[test]
fn forage_windows_follow_seven_day_seasons_and_disallow_stale_rewards() {
    let mut a = actor("plot", "N04", false);
    a.tags.push("terrain:meadow".into());
    let actors = [a];
    let mut inv = Inventory::new(&actors);
    for (i, item) in ["씨앗", "채소", "사료", "판재", "씨앗"].iter().enumerate() {
        inv.elapsed = 10080 * i as u64 + 360;
        assert_eq!(inv.season(), i % 4);
        perform(&mut inv, "plot", "survey");
        let seen = inv.options("plot", "N04");
        assert_eq!(seen.len(), 2);
        assert!(seen[0].label.contains(*item));
        inv.elapsed = 10080 * (i as u64 + 1) - 1;
        perform(&mut inv, "plot", "survey");
        assert_eq!(inv.options("plot", "N04").len(), 1);
        inv.advance(1, true);
        assert_eq!(inv.season(), (i + 1) % 4);
        assert!(inv.apply("plot", "N04", "gather").is_err());
    }
    perform(&mut inv, "plot", "survey");
    for _ in 0..12 {
        inv.grant("fuel", Owner::Pack);
    }
    let before = serde_json::to_vec(&inv).unwrap();
    assert!(inv.apply("plot", "N04", "gather").is_err());
    assert_eq!(before, serde_json::to_vec(&inv).unwrap());
}

#[test]
fn engineer_forecast_tracks_power_priority_full_cells_and_generator_minutes_without_spending() {
    let (actors, mut inv) = long_game(&[("board", "E08", false), ("generator", "E09", false)]);
    inv.configure(480, "시설 당직자");
    perform(&mut inv, "cell", "pickup");
    assert!(inv.spend(2));
    perform(&mut inv, "charger", "plug");
    perform(&mut inv, "generator", "generator");
    inv.advance(0, false);
    let before = serde_json::to_vec(&inv).unwrap();
    let plan = inv.load_forecast().unwrap();
    assert!(plan.contains("충전 대기") && plan.contains("120분"));
    assert_eq!(before, serde_json::to_vec(&inv).unwrap());
    assert_eq!(perform(&mut inv, "board", "power_plan").text, plan);
    perform(&mut inv, "board", "priority");
    let plan = inv.load_forecast().unwrap();
    assert!(plan.contains("충전 2분") && plan.contains("냉장 대기"));
    inv.advance(2, false);
    assert!(inv.load_forecast().unwrap().contains("냉장 중"));
    assert_eq!(inv.records["cell"].charge, 90);
    assert_eq!(inv.records["generator"].charge, 118);
    let mut loaded: Inventory = serde_json::from_slice(&serde_json::to_vec(&inv).unwrap()).unwrap();
    assert!(loaded.restore_duty("cook").is_err());
    loaded.restore_duty("engineer").unwrap();
    assert_eq!(loaded.load_forecast(), inv.load_forecast());
    loaded.validate(&actors).unwrap();
}

#[test]
fn engineer_forecast_reacts_to_rain_and_sunset_without_altering_solar_supply() {
    let (_, mut inv) = long_game(&[("panel", "E14", false)]);
    inv.configure(1079, "engineer");
    perform(&mut inv, "panel", "solar");
    inv.advance(0, false);
    assert!(inv.supplied());
    assert!(inv.load_forecast().unwrap().contains("약 1분"));
    inv.weather(true);
    assert!(inv.load_forecast().unwrap().contains("정전"));
    inv.weather(false);
    assert!(inv.supplied());
    inv.advance(1, false);
    assert!(!inv.supplied());
    assert!(inv.load_forecast().unwrap().contains("정전"));
}

#[test]
fn cook_distinguishes_food_by_remaining_life_and_excludes_closed_bags() {
    let (actors, mut inv) = setup();
    inv.configure(480, "급식 담당자");
    perform(&mut inv, "fresh", "pickup");
    let soup = inv.grant("soup", Owner::Pack);
    inv.record_mut(&soup).age = 540 * 1200;
    let hidden = inv.grant("K02", Owner::Inside("@bag".into()));
    inv.record_mut(&hidden).age = 1440 * 1200;
    assert!(inv.item_label("fresh").contains("신선"));
    assert!(inv.item_label(&soup).contains("먼저 사용"));
    assert!(inv.item_label(&soup).contains("실온 3시간"));
    assert!(inv.food_report().unwrap().contains("상함 1"));
    perform(&mut inv, "", "zip:@bag");
    let report = inv.food_report().unwrap();
    assert!(report.contains("양호 1") && report.contains("임박 1") && report.contains("상함 0"));
    inv.advance(180, true);
    assert!(inv.item_label(&soup).contains("소비기한 지남"));
    assert!(inv.apply("", "", &format!("eat:{soup}")).is_err());
    assert!(inv.load_forecast().is_none());
    inv.validate(&actors).unwrap();
    let mut other = Inventory::new(&actors);
    other.configure(480, "porter");
    other.skills.insert("조리".into(), 30);
    assert!(other.food_report().is_none());
    assert!(other.load_forecast().is_none());
    assert!(!other.item_label("fresh").contains("실온"));
}
