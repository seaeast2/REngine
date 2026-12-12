//! Platform controls use the regular sweep, patrol and trigger systems.
//! A short grace period at ledges and buffered jump input help keyboard play.
use super::*;

fn frame(sim: &mut Simulation, id: &str, asset: &str) {
    if sim.has_actor(id)
        && sim.actor(id).asset != asset
        && sim
            .game
            .assets
            .iter()
            .any(|a| a.id == asset && a.kind == "image")
    {
        sim.change(id, |a| a.asset = asset.into());
    }
}

fn animate(sim: &mut Simulation) {
    let [x, y, _] = sim.actor(&sim.player).pos;
    let tick = sim.state.elapsed;
    let (clip, index) = if !sim.state.grounded {
        (
            if sim.state.vertical_speed > 0. {
                "rise"
            } else {
                "fall"
            },
            tick / 6 % 2,
        )
    } else if sim.var("moving") != 0 {
        ("run", tick / 5 % 8)
    } else {
        ("idle", tick / 9 % 6)
    };
    let left = if sim.var("face") < 0 { "-left" } else { "" };
    let asset = format!("{clip}-{index}{left}");
    frame(sim, "runner", &asset);
    let flash = sim.state.tick < sim.state.immune_until && tick % 10 < 5;
    let dash = sim.var("dash");
    sim.change("runner", |a| {
        a.pos[0] = x;
        a.pos[1] = y + 0.08;
        a.color = if flash {
            "#ffaaaac0"
        } else if dash > 0 {
            "#bbffff"
        } else {
            "#ffffff"
        }
        .into();
    });
    if dash > 0 {
        let face = sim.var("face").signum() as f32;
        frame(sim, "trail", &asset);
        sim.change("trail", |a| {
            a.pos[0] = x - face * 0.7;
            a.pos[1] = y + 0.08;
        });
        sim.state.hidden.remove("trail");
    } else if sim.has_actor("trail") {
        sim.state.hidden.insert("trail".into());
    }

    // Overlapping pairs of repeating sky strips, each advancing at its own
    // fraction of the camera movement. The 20 m strips cover a 16:9 viewport.
    sim.change("sky", |a| {
        a.pos[0] = x;
        a.pos[1] = y;
    });
    for (name, rate) in [("clouds", 0.09), ("far", 0.23), ("pines", 0.45)] {
        let centre = x - (x * rate).rem_euclid(20.);
        for i in 0..2 {
            sim.change(&format!("{name}-{i}"), |a| {
                a.pos[0] = centre + 20. * i as f32;
                a.pos[1] = y + 0.9 - y * rate * 0.24;
            });
        }
    }

    let sprites: Vec<_> = sim
        .visible()
        .filter(|a| {
            (a.pos[0] - x).abs() < 11. && (a.id.starts_with("slime-") || a.id.starts_with("star-"))
        })
        .map(|a| a.id.clone())
        .collect();
    for id in sprites {
        if id.starts_with("slime-") {
            frame(sim, &id, &format!("blob-{}", tick / 7 % 6));
        } else {
            frame(sim, &id, &format!("shine-{}", tick / 6 % 8));
        }
    }
}

fn recover(sim: &mut Simulation) {
    sim.state.health = sim.state.health.saturating_sub(1);
    sim.cue("hurt");
    sim.emit("signal", "fall");
    if sim.state.health <= 0 {
        sim.finish("lost");
        return;
    }
    let id = sim.player.clone();
    let checkpoint = format!("rest-{}", sim.var("island"));
    let Some(start) = sim.game.actor(&checkpoint).or_else(|| sim.game.actor(&id)) else {
        return;
    };
    let [x, y, _] = start.pos;
    sim.change(&id, |a| {
        a.pos[0] = x;
        a.pos[1] = y;
    });
    sim.state.vertical_speed = 0.;
    sim.state.grounded = false;
    sim.state.immune_until = sim.state.tick.saturating_add(HZ);
    for key in ["grace", "buffer", "dash", "spent"] {
        sim.set_var(key, 0);
    }
}

pub(super) fn step(sim: &mut Simulation, input: &Controls) {
    let mut motion = input.clone();
    let mut grace = if sim.state.grounded {
        6
    } else {
        sim.var("grace").saturating_sub(1).clamp(0, 5)
    };
    let mut buffer = if input.jump || input.button == "jump" {
        7
    } else {
        sim.var("buffer").saturating_sub(1).clamp(0, 6)
    };
    if sim.state.grounded {
        sim.set_var("spent", 0);
    }
    motion.jump = buffer > 0 && grace > 0;
    if motion.jump {
        sim.state.grounded = true;
        grace = 0;
        buffer = 0;
        sim.cue("leap");
        sim.emit("signal", "jump");
    }
    sim.set_var("grace", grace);
    sim.set_var("buffer", buffer);

    let mut dash = sim.var("dash").saturating_sub(1).clamp(0, 9);
    if dash == 0 {
        if input.x != 0. {
            sim.set_var("face", if input.x > 0. { 1 } else { -1 });
        }
        if input.dash && sim.var("spent") == 0 && (motion.jump || !sim.state.grounded) {
            if sim.var("face") == 0 {
                sim.set_var("face", 1);
            }
            dash = 10;
            sim.set_var("spent", 1);
            sim.cue("gust");
            sim.emit("signal", "dash");
        }
    }
    sim.set_var("dash", dash);
    let speed = sim.game.speed;
    if dash > 0 {
        motion.x = sim.var("face").signum() as f32;
        sim.game.speed *= 2.4;
    }
    sim.set_var("moving", i32::from(motion.x != 0.));
    sim.advance(&motion);
    sim.game.speed = speed;
    let hp = sim.state.health;
    let stars = sim.state.collected.len();
    sim.contacts();
    if sim.state.health < hp {
        sim.cue("hurt");
    }
    if sim.state.collected.len() > stars {
        sim.cue("chime");
    }

    if sim.state.phase == "playing" {
        if sim.actor(&sim.player).pos[1] < -3.5 {
            recover(sim);
        } else if sim.state.grounded
            && let Some(index) = sim
                .state
                .touching
                .iter()
                .find_map(|id| id.strip_prefix("rest-")?.parse::<i32>().ok())
        {
            sim.set_var("island", index);
        }
        sim.state.message =
            if sim.state.touching.contains("portal") && stars < sim.total as usize {
                "놓친 별을 찾아 돌아가세요"
            } else if sim.state.tick < sim.state.immune_until {
                "생명 -1   /   잠시 무적"
            } else if sim.state.collected.len() == sim.total as usize {
                "별을 모두 모았어요!   오른쪽 문으로"
            } else if sim.var("spent") != 0 {
                "착지하면 다시 돌진할 수 있어요"
            } else {
                "SPACE  점프     +     SHIFT  공중 돌진"
            }
            .into();
    }
    if sim.state.phase == "won" {
        sim.cue("clear");
    }
    animate(sim);
}
