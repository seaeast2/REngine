//! One order per day, then tide damage and production. There is no real-time deadline.
use super::{Controls, Simulation};

const TIDES: [(usize, i32); 8] = [
    (0, 1),
    (1, 1),
    (2, 1),
    (0, 2),
    (1, 2),
    (2, 2),
    (2, 1),
    (0, 1),
];
const ISLANDS: [&str; 3] = ["솔바람섬", "은돌섬", "초승섬"];
const LIFE: [&str; 3] = ["pine", "rock", "port"];

fn show(sim: &mut Simulation, id: &str, visible: bool) {
    if visible {
        sim.state.hidden.remove(id);
    } else if sim.has_actor(id) {
        sim.state.hidden.insert(id.to_string());
    }
}

fn map(sim: &mut Simulation) {
    let day = sim.var("day").clamp(1, 8) as usize;
    let (target, strength) = TIDES[day - 1];
    sim.set_var("wave", strength);
    let lights = sim.var("lights");
    for (index, key) in LIFE.iter().enumerate() {
        let hp = sim.var(key);
        show(sim, &format!("danger-{index}"), index == target);
        show(sim, &format!("beacon-{index}"), lights > index as i32);
        for p in 1..=4 {
            show(sim, &format!("life-{index}-{p}"), hp >= p);
        }
    }
    let (mill, pit) = (sim.var("logs") == 3, sim.var("ore") == 3);
    show(sim, "mill", mill);
    show(sim, "pit", pit);
    for n in 1..=8 {
        show(sim, &format!("night-{n}"), n as usize == day);
    }
    sim.state.health = LIFE.iter().map(|key| sim.var(key)).min().unwrap_or(0);
}

pub(super) fn step(sim: &mut Simulation, input: &Controls) {
    if sim.state.elapsed == 1 {
        for key in LIFE {
            sim.set_var(key, 3);
        }
        for (key, value) in [
            ("day", 1),
            ("wood", 4),
            ("stone", 4),
            ("logs", 1),
            ("ore", 1),
            ("lights", 0),
        ] {
            sim.set_var(key, value);
        }
        sim.state.message =
            "한 번의 명령으로 하루가 지나갑니다. 파도는 붉은 표식의 섬에 닿습니다.".into();
        map(sim);
    }
    let time = sim.state.elapsed as f32 / 60.;
    for i in 0..3 {
        sim.change(&format!("danger-{i}"), |mark| {
            mark.size[1] = 0.70 + (time * 4.).sin() * 0.09;
        });
        sim.change(&format!("beacon-{i}"), |light| {
            light.yaw = (time * 2. + i as f32).sin() * 6.;
        });
    }
    if input.button.is_empty() {
        return;
    }
    // Save files are editable. Four starting units plus eight days of at
    // most three production and two trade units bounds each stockpile.
    if !(1..=8).contains(&sim.var("day"))
        || !(0..=3).contains(&sim.var("lights"))
        || LIFE.iter().any(|k| !(1..=4).contains(&sim.var(k)))
        || ["wood", "stone"]
            .iter()
            .any(|k| !(0..=44).contains(&sim.var(k)))
        || ["logs", "ore"].iter().any(|k| !matches!(sim.var(k), 1 | 3))
    {
        sim.state.message = "저장된 군도 상태가 잘못되었습니다. 다시 시작하세요.".into();
        sim.finish("lost");
        return;
    }
    let day = sim.var("day") as usize;
    let (target, damage) = TIDES[day - 1];
    let (wood, stone) = (sim.var("wood"), sim.var("stone"));
    let order = input.button.as_str();
    let (cost_w, cost_s, caption) = match order {
        "sawmill" if sim.var("logs") == 1 => (0, 2, "제재소 완공"),
        "quarry" if sim.var("ore") == 1 => (2, 0, "채석장 완공"),
        "sawmill" | "quarry" => {
            sim.state.message = "이미 건설한 시설입니다. 다른 명령을 선택하세요.".into();
            return;
        }
        "light" if sim.var("lights") >= 3 => {
            sim.state.message =
                "등대 세 곳이 모두 켜졌습니다. 마지막 밤까지 섬을 지켜주세요.".into();
            return;
        }
        "light" => (4, 4, "등대 점등"),
        "trade" => (-2, -2, "보급선 도착"),
        "brace-0" | "brace-1" | "brace-2" => (1, 1, "방파제 보수"),
        _ => return,
    };
    if wood < cost_w || stone < cost_s {
        sim.state.message =
            "자재가 부족합니다. 보급선을 부르면 목재와 석재를 두 개씩 얻습니다.".into();
        return;
    }
    match order {
        "sawmill" => sim.set_var("logs", 3),
        "quarry" => sim.set_var("ore", 3),
        "light" => {
            sim.set_var("lights", sim.var("lights").clamp(0, 2) + 1);
            sim.state.score = sim.state.score.saturating_add(100);
        }
        "trade" => {}
        _ => {
            let index = match order {
                "brace-0" => 0,
                "brace-1" => 1,
                _ => 2,
            };
            let hp = sim.var(LIFE[index]);
            if hp >= 4 {
                sim.state.message = "이 섬의 방파제는 이미 최대 높이입니다.".into();
                return;
            }
            sim.set_var(LIFE[index], (hp + 2).min(4));
            show(sim, &format!("wall-{index}"), true);
        }
    }
    sim.cue(if order == "light" { "chime" } else { "build" });
    sim.set_var(LIFE[target], (sim.var(LIFE[target]) - damage).max(0));
    sim.set_var("wood", wood - cost_w + sim.var("logs"));
    sim.set_var("stone", stone - cost_s + sim.var("ore"));
    sim.state.message = format!(
        "{}   /   {}에 파도가 닿아 내구도 {} 감소   /   자재 입고 완료",
        caption, ISLANDS[target], damage
    );
    sim.state.score = sim.state.score.saturating_add(10);

    if sim.var(LIFE[target]) == 0 {
        sim.state.message = format!("{}의 방파제가 무너졌습니다.", ISLANDS[target]);
        map(sim);
        sim.finish("lost");
    } else if day == TIDES.len() {
        map(sim);
        if sim.var("lights") == 3 {
            sim.state.score = sim.state.score.saturating_add(20 * sim.state.health);
            sim.state.message = "세 등대의 빛을 따라 선단이 무사히 귀항했습니다.".into();
            sim.finish("won");
        } else {
            sim.state.message = "여덟 번째 밤이 지났지만 등대 세 곳을 모두 켜지 못했습니다.".into();
            sim.finish("lost");
        }
    } else {
        sim.set_var("day", day as i32 + 1);
        map(sim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(sim: &mut Simulation, command: &str) {
        sim.state.elapsed += 1;
        let input = Controls {
            button: command.into(),
            ..Default::default()
        };
        step(sim, &input);
    }

    #[test]
    fn rejected_order_does_not_consume_a_day_or_resources() {
        let mut sim = Simulation::new(&Default::default());
        sim.state.phase = "playing".into();
        order(&mut sim, "light");
        assert_eq!(sim.var("lights"), 1);
        let before = sim.state.vars.clone();
        order(&mut sim, "light");
        assert_eq!(sim.state.vars, before);
        assert_eq!(sim.state.score, 110);
    }

    #[test]
    fn invalid_saved_stockpile_stops_before_resource_math() {
        let mut sim = Simulation::new(&Default::default());
        sim.state.phase = "playing".into();
        order(&mut sim, "");
        sim.set_var("wood", i32::MAX);
        order(&mut sim, "trade");
        assert_eq!(sim.state.phase, "lost");
    }
}
