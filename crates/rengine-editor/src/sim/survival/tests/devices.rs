use super::*;

fn setup(kind: &str, minute: u32) -> Simulation {
    let mut g = test_game();
    let settings = g.survival.as_mut().unwrap();
    settings.start_minute = minute;
    settings.range = 5.;
    settings.half_extent = 8.;
    g.actors.push(object(
        "unit",
        kind,
        "prop",
        [0., 1., -1.],
        [0.3; 3],
        &["interactive"],
    ));
    start(&g)
}

fn press(sim: &mut Simulation, button: &str) {
    tap(
        sim,
        Controls {
            button: button.into(),
            ..Default::default()
        },
    );
}

fn choose(sim: &mut Simulation, id: &str, code: &str) {
    if id.is_empty() {
        press(sim, "inventory");
    } else {
        for _ in 0..21 {
            tap(
                sim,
                Controls {
                    hold: true,
                    ..Default::default()
                },
            );
        }
    }
    let index = state(sim)
        .menu(sim)
        .into_iter()
        .position(|(target, choice)| target == id && choice.code == code)
        .unwrap_or_else(|| panic!("missing {code} in panel {}", state(sim).panel));
    for _ in 0..index {
        press(sim, "next");
    }
    press(sim, "confirm");
    assert_eq!(
        state(sim).job.as_ref().map(|j| j.code.as_str()),
        Some(code),
        "opening {code} in panel {} ({})",
        state(sim).panel,
        state(sim).notice
    );
    wait(sim, HZ / 2);
    let save = sim.save();
    sim.load(&save).unwrap();
    wait(sim, HZ / 2);
    assert!(state(sim).job.is_none());
}

#[test]
fn one_partial_cell_powers_only_one_appliance() {
    let mut sim = setup("E05", 1200);
    press(&mut sim, "flashlight");
    wait(&mut sim, 33);
    press(&mut sim, "flashlight");
    let remaining = state(&sim).battery;
    assert!(remaining < 180 * HZ);
    choose(&mut sim, "unit", "radio");
    assert!(state(&sim).notice.contains("전력이 없습니다"));
    choose(&mut sim, "", "device.eject");
    assert_eq!(state(&sim).battery, 0);
    choose(&mut sim, "unit", "device.insert");
    assert_eq!(
        state(&sim).inventory.cell_ticks("radio:unit"),
        Some(remaining)
    );
    choose(&mut sim, "unit", "radio");
    wait(&mut sim, 27);
    let ticks = state(&sim).inventory.cell_ticks("radio:unit").unwrap();
    assert_eq!(ticks, remaining - 27);
    choose(&mut sim, "unit", "device.eject");
    choose(&mut sim, "", "device.insert");
    assert!(!state(&sim).inventory.cell_installed("radio:unit"));
    assert!(state(&sim).battery < ticks);
    assert_eq!(
        state(&sim).inventory.cell_ticks("flashlight"),
        Some(state(&sim).battery)
    );
    press(&mut sim, "flashlight");
    assert!(state(&sim).flash);
}

#[test]
fn radio_records_only_received_programs() {
    let mut sim = setup("E05", 985);
    choose(&mut sim, "unit", "device.channel");
    choose(&mut sim, "unit", "device.volume");
    choose(&mut sim, "unit", "radio");
    assert!(state(&sim).notice.contains("급수 방송"));
    assert!(state(&sim).notice.contains("크게"));
    wait(&mut sim, 2 * HZ);
    assert!(state(&sim).notes.iter().any(|m| m.starts_with("급수 방송")));
    assert!(!state(&sim).schedule);
    choose(&mut sim, "unit", "device.channel");
    choose(&mut sim, "unit", "radio");
    wait(&mut sim, 31 * HZ);
    assert!(!state(&sim).notes.iter().any(|m| m.starts_with("기상 방송")));
}

#[test]
fn clock_crosses_midnight_snoozes_and_stays_silent_after_loading() {
    let mut sim = setup("E07", 1434);
    choose(&mut sim, "unit", "device.earlier");
    choose(&mut sim, "unit", "device.earlier");
    choose(&mut sim, "unit", "device.minute");
    choose(&mut sim, "unit", "alarm");
    assert!(state(&sim).notice.starts_with("00:04"));
    sim.state.survival.as_mut().unwrap().asleep = 1600;
    wait(&mut sim, 12);
    assert_eq!(state(&sim).asleep, 0);
    assert!(state(&sim).notice.contains("기상 알람"));
    choose(&mut sim, "unit", "device.snooze");
    let adjusted = state(&sim).minute() + 5;
    sim.state.survival.as_mut().unwrap().asleep = 1600;
    wait(&mut sim, 11);
    assert_eq!(state(&sim).asleep, 0);
    assert_eq!(state(&sim).minute(), adjusted);
    let saved = sim.save();
    sim.load(&saved).unwrap();
    sim.state.survival.as_mut().unwrap().asleep = 1600;
    wait(&mut sim, 4);
    assert_eq!(state(&sim).asleep, 1600);
    press(&mut sim, "cancel");
    choose(&mut sim, "unit", "device.off");
    assert!(
        !state(&sim)
            .choices(&sim, "unit")
            .iter()
            .any(|c| c.code == "device.snooze")
    );
}

#[test]
fn invalid_radio_channel_does_not_replace_the_session() {
    let mut sim = setup("E05", 960);
    choose(&mut sim, "unit", "device.channel");
    let original = sim.save();
    let corrupt = original.replace("\"channel\":1", "\"channel\":90");
    assert_ne!(original, corrupt);
    assert!(sim.load(&corrupt).is_err());
    assert_eq!(sim.save(), original);
}

#[test]
fn personal_care_can_be_cancelled_and_never_cures_infection() {
    let mut g = test_game();
    g.survival.as_mut().unwrap().range = 5.;
    g.actors.push(object(
        "kit",
        "I10",
        "prop",
        [0., 0.8, -0.9],
        [0.3; 3],
        &["item", "interactive", "dynamic"],
    ));
    let mut sim = start(&g);
    action(&mut sim);
    wait(&mut sim, 30);
    assert!(state(&sim).inventory.has("I10"));
    sim.state.health = 70;
    let s = sim.state.survival.as_mut().unwrap();
    s.incident();
    s.incident();
    let before = s.infection;
    assert_eq!(s.condition.mobility(), 0.75);
    assert_eq!(s.condition.carry_drain(), 2.);
    for cancel in [true, false] {
        press(&mut sim, "inventory");
        let choice = state(&sim)
            .menu(&sim)
            .iter()
            .position(|(_, c)| c.code.starts_with("care.1/"))
            .unwrap();
        for _ in 0..choice {
            press(&mut sim, "next");
        }
        press(&mut sim, "confirm");
        wait(&mut sim, 239);
        assert!(state(&sim).inventory.has("I10"));
        if cancel {
            press(&mut sim, "cancel");
        } else {
            wait(&mut sim, 1);
        }
    }
    assert!(!state(&sim).inventory.has("I10"));
    assert_eq!(sim.state.health, 90);
    assert_eq!(state(&sim).condition.mobility(), 1.);
    assert_eq!(state(&sim).condition.carry_drain(), 2.);
    assert!(state(&sim).infection >= before);
}

#[test]
fn tide_table_changes_after_midnight_and_does_not_depend_on_reload() {
    let mut sim = setup("E07", 1439);
    assert_eq!(state(&sim).high_tide(), 1200);
    sim.state.survival.as_mut().unwrap().schedule = true;
    wait(&mut sim, HZ);
    let high = state(&sim).high_tide();
    assert!((1140..1200).contains(&high));
    assert!(!state(&sim).schedule);
    let save = sim.save();
    sim.load(&save).unwrap();
    assert_eq!(state(&sim).high_tide(), high);
    let s = sim.state.survival.as_mut().unwrap();
    s.settings.tide = true;
    s.ticks = (1440 + high - 30 - 1439) * HZ;
    assert!(s.bulletin_time());
    assert_eq!(s.depth(), 0.);
    s.ticks += 30 * HZ;
    assert_eq!(s.depth(), 0.65);
    s.ticks += 240 * HZ;
    assert_eq!(s.depth(), 0.);
}

#[test]
fn no_anxiety_difference_from_an_unseen_rear_subject() {
    let mut g = test_game();
    g.survival.as_mut().unwrap().range = 5.;
    let mut sim = start(&g);
    g.actors.push(object(
        "other",
        "L01",
        "npc",
        [0., 0.9, 4.],
        [0.6, 1.8, 0.6],
        &["dynamic"],
    ));
    let mut rear = start(&g);
    wait(&mut sim, HZ);
    wait(&mut rear, HZ);
    assert_eq!(state(&sim).anxiety, state(&rear).anxiety);
    assert_eq!(state(&sim).boredom, state(&rear).boredom);
}

#[test]
fn recovery_requires_clean_rest_and_a_full_infection_meter_still_ends_the_run() {
    let mut sim = setup("E07", 980);
    let s = sim.state.survival.as_mut().unwrap();
    s.incident();
    wait(&mut sim, HZ);
    let awake = state(&sim).infection;
    assert!(awake > 4.);
    sim.state.survival.as_mut().unwrap().asleep = 1300;
    wait(&mut sim, 4);
    assert!(state(&sim).infection < awake);
    let s = sim.state.survival.as_mut().unwrap();
    s.thirst = 80.;
    let before = s.infection;
    wait(&mut sim, 4);
    assert!(state(&sim).infection > before);
    sim.state.survival.as_mut().unwrap().infection = 100.;
    wait(&mut sim, 4);
    assert_eq!(sim.snapshot().phase, "lost");
}

#[test]
fn the_forecast_advances_in_six_hour_periods_without_changing_the_tutorial() {
    let mut g = test_game();
    g.survival.as_mut().unwrap().weather = "seasonal".into();
    let mut sim = start(&g);
    let s = state(&sim);
    assert_eq!(s.weather(), "clear");
    let mut kinds = BTreeSet::new();
    for t in (0..28 * 1440).step_by(360) {
        assert_eq!(s.weather_at(t), s.weather_at(t + 359));
        kinds.insert(s.weather_at(t));
    }
    assert_eq!(kinds.len(), 4);
    let s = sim.state.survival.as_mut().unwrap();
    s.settings.days = 1;
    assert_eq!(s.weather_at(8 * 1440), "clear");
}

#[test]
fn the_last_journal_entry_is_reachable_even_at_large_text_size() {
    let mut sim = setup("E07", 1200);
    let s = sim.state.survival.as_mut().unwrap();
    for i in 0..37 {
        s.notes
            .insert(format!("항구에서 받아 적은 긴 방송 기록 {i:02}"));
    }
    let pages = s.journal_pages();
    assert!(pages.len() > 1 && pages.iter().all(|v| v.lines().count() <= 10));
    press(&mut sim, "journal");
    press(&mut sim, "prev");
    assert_eq!(
        &sim.snapshot().labels["@survival.contents"],
        pages.last().unwrap()
    );
    press(&mut sim, "next");
    assert_eq!(&sim.snapshot().labels["@survival.contents"], &pages[0]);
}
