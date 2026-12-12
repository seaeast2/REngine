//! A side-view duel. Positions are hundredths of a unit, timers are 60 Hz ticks.
//! The current attack retains the timing announced at its start, even on enrage.
use super::*;

const FLOOR: f32 = -4.6;
const BOSS_HP: i32 = 200;
const HERO_HP: i32 = 6;
const DEFENSE: i32 = 26;
const OFFENSE: i32 = 20;

fn position(sim: &Simulation) -> (i32, i32) {
    let boss = sim.var("guardian").clamp(-800, 1000);
    (sim.var("runner").clamp(-1350, boss - 265), boss)
}

fn clock(sim: &Simulation) -> (i32, i32) {
    let windup = if sim.var("fast") == 1 { 40 } else { 54 };
    (sim.var("until").clamp(0, 126), windup)
}

fn danger(sim: &Simulation) -> (i32, i32) {
    let (_, boss) = position(sim);
    match sim.var("pattern") {
        1 => (sim.var("mark").clamp(-1350, 1350), 290),
        2 => (boss - 335, 355),
        _ => (0, 1600),
    }
}

fn describe(sim: &mut Simulation, text: &str, ticks: i32) {
    sim.state.message = text.into();
    sim.set_var("notice", ticks);
}

fn burst(sim: &mut Simulation, id: &str, x: i32, y: f32) {
    if sim.state.effects.len() < 128 {
        sim.state.effects.push(Flash {
            id: id.into(),
            tick: sim.state.tick,
            pos: [x as f32 / 100., FLOOR + y, 5.],
        });
    }
}

fn spend(sim: &mut Simulation, cost: i32) -> bool {
    if sim.var("stamina") < cost {
        describe(sim, "기력 부족    ·    잠시 쉬어 회복하세요", 32);
        return false;
    }
    sim.set_var("stamina", sim.var("stamina") - cost);
    sim.set_var("rest", 8);
    true
}

fn hero(sim: &mut Simulation, input: &Controls) {
    let (mut x, boss) = position(sim);
    let axis = if input.x < -0.3 {
        -1
    } else if input.x > 0.3 {
        1
    } else {
        0
    };
    let free = sim.var("stun") == 0 && sim.var("slash") == 0 && sim.var("dodge") == 0;
    sim.set_var("stride", 0);
    if sim.var("rest") == 0 {
        sim.set_var("stamina", sim.var("stamina").clamp(0, 99) + 1);
    }
    if free {
        if input.jump || input.dash || input.button == "evade" {
            if spend(sim, DEFENSE) {
                sim.set_var("dodge", 20);
                sim.set_var("direction", axis);
                sim.cue("wind");
            }
        } else if input.interact || input.button == "heal" {
            if sim.var("flask") > 0 && sim.state.health < HERO_HP {
                sim.state.health = HERO_HP.min(sim.state.health + 3);
                sim.set_var("flask", 0);
                sim.set_var("stun", 18);
                sim.state.flags.insert("healed".into());
                sim.cue("heal");
                burst(sim, "glimmer", x, 1.);
                describe(sim, "여명수    ·    생명 회복", 38);
            } else {
                let hint = if sim.var("flask") == 0 {
                    "빈 물병입니다"
                } else {
                    "생명이 가득 찼습니다"
                };
                describe(sim, hint, 30);
            }
        } else if input.fire || input.button == "strike" {
            if spend(sim, OFFENSE) {
                sim.set_var("slash", 24);
            }
        } else {
            x += axis * 12;
            sim.set_var("stride", axis.abs());
        }
    }
    if sim.var("dodge") > 0 {
        x += sim.var("direction").clamp(-1, 1) * 16;
        if sim.var("dodge") % 6 == 0 {
            burst(sim, "glimmer", x, 1.1);
        }
    }
    x = x.clamp(-1350, boss - 265);
    sim.set_var("runner", x);
    if sim.var("slash") == 14 {
        if boss - x <= 416 {
            let counter = sim.var("spark") > 0;
            let dealt = if counter { 18 } else { 10 };
            let hp = (sim.var("boss").clamp(0, BOSS_HP) - dealt).max(0);
            sim.set_var("boss", hp);
            sim.state.score = BOSS_HP - hp;
            sim.set_var("spark", 0);
            sim.set_var("flash", 7);
            sim.cue("impact");
            burst(sim, "ember", boss - 125, 2.8);
            if hp == 0 {
                sim.cue("victory");
                sim.finish("won");
            } else if hp <= BOSS_HP / 2 && sim.var("stage") == 1 {
                sim.set_var("stage", 2);
                sim.state.flags.insert("enraged".into());
                sim.cue("roar");
                describe(sim, "둘째 서약    ·    다음 파동부터 간격 단축", 54);
            } else if counter {
                sim.state.flags.insert("riposte".into());
                describe(sim, "잔광 반격    ·    18", 29);
            }
        } else {
            sim.cue("wind");
            describe(sim, "사거리 밖    ·    더 가까이 다가가세요", 35);
        }
    }
}

fn guardian(sim: &mut Simulation) {
    let (x, boss) = position(sim);
    let (left, windup) = clock(sim);
    if left > windup {
        if boss - x > 405 {
            sim.set_var("guardian", (boss - 5).max(-800));
        }
        if sim.var("notice") == 0 {
            let text = if sim.var("spark") > 0 {
                "잔광 충전    ·    다음 공격 강화"
            } else if boss - x > 416 {
                "다가가서 J 로 공격   /   붉은 예고가 차면 SPACE 로 회피"
            } else {
                "틈을 노리세요    ·    J  공격    /    E  여명수"
            };
            sim.state.message = text.into();
        }
        return;
    }
    if left == windup {
        sim.cue("omen");
        sim.set_var("mark", x);
        sim.state.flags.insert("warning".into());
    }
    if left > 0 {
        let label = match sim.var("pattern") {
            1 => "낙인   /   붉은 범위를 벗어나거나 회피",
            2 => "쇄도   /   거리를 벌리거나 회피",
            _ => "지평의 파동   /   주황 선이 가득 차면 회피",
        };
        sim.state.message = format!("{label}    {:.1}초", left as f32 / 60.);
        return;
    }

    // Resolve against the very same marked interval shown during windup.
    let (center, radius) = danger(sim);
    sim.cue("quake");
    sim.set_var("shock", 16);
    sim.set_var("last_zone", center);
    sim.set_var("last_radius", radius);
    burst(sim, "ember", boss - 285, 0.5);
    if (x - center).abs() > radius {
        describe(sim, "범위 이탈    ·    반격 기회", 40);
    } else if sim.var("dodge") > 0 {
        sim.state.flags.insert("evaded".into());
        sim.set_var("spark", 72);
        sim.set_var("dodges", sim.var("dodges").saturating_add(1));
        sim.cue("chime");
        describe(sim, "회피 성공    ·    잔광으로 반격하세요", 42);
    } else {
        sim.state.health = (sim.state.health.clamp(0, HERO_HP) - 2).max(0);
        sim.set_var("runner", (x - 180).max(-1350));
        sim.set_var("stun", 23);
        sim.set_var("slash", 0);
        sim.set_var("hurt", 16);
        sim.cue("hurt");
        describe(sim, "충격   -2    ·    E 로 여명수 사용", 42);
        if sim.state.health == 0 {
            sim.cue("defeat");
            sim.finish("lost");
            return;
        }
    }
    let fast = sim.var("stage") == 2;
    sim.set_var("fast", i32::from(fast));
    sim.set_var("until", if fast { 90 } else { 126 });
    sim.set_var("pattern", (sim.var("pattern").clamp(0, 2) + 1) % 3);
}

fn gauge(sim: &mut Simulation, id: &str, fraction: f32, start: f32, width: f32) {
    sim.change(id, |a| {
        a.size[0] = (width * fraction.clamp(0., 1.)).max(0.001);
        a.pos[0] = start + a.size[0] * 0.5;
    });
}

fn draw(sim: &mut Simulation) {
    let (x, boss) = position(sim);
    let (x, boss) = (x as f32 / 100., boss as f32 / 100.);
    let (left, windup) = clock(sim);
    let t = sim.state.elapsed;
    let shock = sim.var("shock").clamp(0, 16);
    let warning = left <= windup;
    let enraged = sim.var("stage") == 2;
    let hero_frame = if sim.state.health <= 0 {
        "fallen".into()
    } else if sim.var("dodge") > 0 {
        "phase".into()
    } else if sim.var("hurt") > 0 {
        "hurt_pose".into()
    } else if sim.var("slash") > 0 {
        format!("cut{}", (24 - sim.var("slash").min(24)) / 4)
    } else if sim.var("stride") > 0 {
        format!("run{}", (t / 4) % 4)
    } else {
        format!("ready{}", (t / 12) % 3)
    };
    let tint = if sim.var("hurt") > 0 {
        "#ff7564"
    } else if sim.var("dodge") > 0 {
        "#79ffffa6"
    } else if sim.var("spark") > 0 {
        "#89fff9"
    } else {
        "#ffffff"
    };
    sim.change("hero", |a| {
        a.pos = [x + 1.16, FLOOR + 2.52, 3.];
        a.asset = hero_frame;
        a.color = tint.into();
    });
    sim.change("trail", |a| a.pos[0] = x);
    let frame = if sim.var("boss") == 0 {
        "down".into()
    } else if shock > 0 {
        format!("smash{}", (16 - shock) / 4)
    } else if warning {
        format!("raise{}", ((windup - left) * 4 / windup).clamp(0, 3))
    } else if boss - x > 4.05 {
        format!("stalk{}", (t / 5) % 4)
    } else {
        format!("wait{}", (t / 9) % 4)
    };
    let tint = if sim.var("flash") > 0 {
        "#ff9188"
    } else if enraged {
        "#ffb997"
    } else {
        "#ffffff"
    };
    sim.change("guardian", |a| {
        a.pos = [boss - 2.38, FLOOR + 5.6, 2.];
        a.asset = frame;
        a.color = tint.into();
    });
    sim.change("shade", |a| a.pos[0] = boss);
    sim.change("twilight", |a| {
        a.color = if enraged { "#63091f4d" } else { "#21132d39" }.into()
    });

    let (center, radius) = if shock > 0 {
        (
            sim.var("last_zone").clamp(-1600, 1600),
            sim.var("last_radius").clamp(1, 1600),
        )
    } else {
        danger(sim)
    };
    let x = center as f32 / 100.;
    let r = radius as f32 / 100.;
    let progress = if shock > 0 {
        1.
    } else {
        (1. - left as f32 / windup as f32).clamp(0., 1.)
    };
    for id in ["warning", "edge", "charge"] {
        if warning || shock > 0 {
            sim.state.hidden.remove(id);
        } else {
            sim.state.hidden.insert(id.into());
        }
        sim.change(id, |a| {
            let factor = if id == "charge" { progress } else { 1. };
            a.pos[0] = x;
            a.size[0] = (2. * r * factor).max(0.001);
            if id == "warning" {
                let h = if shock > 0 {
                    4.6 * shock as f32 / 16.
                } else {
                    1.2 + progress * 1.9
                };
                a.size[1] = h;
                a.pos[1] = FLOOR + h * 0.5;
                a.color = if shock > 0 { "#fff5c599" } else { "#e1042360" }.into();
            }
        });
    }
    let hp = sim.state.health as f32 / HERO_HP as f32;
    let stamina = sim.var("stamina") as f32 / 100.;
    let boss = sim.var("boss") as f32 / BOSS_HP as f32;
    gauge(sim, "health_bar", hp, -14.55, 7.4);
    gauge(sim, "energy_bar", stamina, -14.55, 7.4);
    gauge(sim, "boss_bar", boss, -3.45, 18.);
}
pub(super) fn step(sim: &mut Simulation, input: &Controls) {
    if sim.state.elapsed == 1 {
        for (key, value) in [
            ("guardian", 430),
            ("runner", -565),
            ("stage", 1),
            ("boss", BOSS_HP),
            ("stamina", 100),
            ("dodges", 0),
            ("flask", 1),
            ("until", 126),
        ] {
            sim.set_var(key, value);
        }
    }
    for key in [
        "slash", "stun", "dodge", "rest", "notice", "spark", "hurt", "shock", "flash", "until",
    ] {
        if sim.var(key) > 0 {
            sim.set_var(key, sim.var(key) - 1);
        }
    }
    hero(sim, input);
    if sim.state.phase == "playing" {
        guardian(sim);
    }
    draw(sim);
}
