//! A first-person energy relay. Drones fly down three lanes towards the
//! relay. A pulse tests the same yaw, pitch and eye height as the camera.
use super::*;
use bevy::math::Vec3;

const PIECES: [&str; 7] = ["core", "rim", "eye", "left", "right", "port", "starboard"];

fn flight(wave: i32, age: i32, lane: i32) -> Vec3 {
    let t = age as f32 / 60.;
    let a = 1.3 * lane as f32 + t * (1.4 + 0.36 * wave as f32);
    let x = (lane - 1) as f32 * 4.9 + a.sin() * (0.52 + 0.28 * wave as f32);
    let y = 2.48 + (a * 1.5).cos() * 0.78 + if lane == 1 { 0.95 } else { 0. };
    let z = -6. + (2. + 0.32 * wave as f32) * t + if lane == 1 { -2. } else { 0. };
    Vec3::new(x, y, z)
}

fn paint(sim: &mut Simulation, lane: i32, p: Vec3, visible: bool) {
    let bank = (sim.state.elapsed as f32 * 0.073 + lane as f32).sin() * 0.17;
    let offsets = [
        Vec3::ZERO,
        Vec3::Z * 0.46,
        Vec3::Z * 0.575,
        Vec3::new(-0.70, bank, 0.),
        Vec3::new(0.70, -bank, 0.),
        Vec3::new(-0.85, bank, 0.23),
        Vec3::new(0.85, -bank, 0.23),
    ];
    for (part, delta) in PIECES.iter().zip(offsets) {
        let id = format!("bot{lane}_{part}");
        if !sim.has_actor(&id) {
            continue;
        }
        if visible {
            sim.state.hidden.remove(&id);
            sim.change(&id, |a| a.pos = (p + delta).to_array());
        } else {
            sim.state.hidden.insert(id);
        }
    }
}

// The pulse follows the last point of impact even if the player rapidly turns.
fn burst(sim: &mut Simulation, now: i32, point: Option<Vec3>) {
    if let Some(p) = point {
        sim.set_var("spark_until", now + 11);
        sim.change("spark0", |a| a.pos = p.to_array());
    }
    let ttl = sim.var("spark_until").saturating_sub(now);
    if !(0..=11).contains(&ttl) || !sim.has_actor("spark0") {
        return;
    }
    let origin = Vec3::from_array(sim.actor("spark0").pos);
    for i in 0..13 {
        let key = format!("spark{i}");
        if !sim.has_actor(&key) {
            continue;
        }
        if ttl == 0 {
            sim.state.hidden.insert(key);
            continue;
        }
        sim.state.hidden.remove(&key);
        let f = ttl as f32 / 11.;
        let (s, c) = (i as f32 * std::f32::consts::TAU / 12.).sin_cos();
        sim.change(&key, |a| {
            a.size = [f * if i == 0 { 0.48 } else { 0.16 }; 3];
            if i > 0 {
                a.pos = (origin + Vec3::new(c, s, 0.) * (1.2 - f) * 1.24).to_array();
            }
        });
    }
}

pub(super) fn step(sim: &mut Simulation, input: &Controls) {
    sim.advance(input);
    let now = sim.state.elapsed as i32;
    if now == 1 {
        sim.set_var("wave", 1);
        sim.set_var("hits", 0);
        sim.state.message = "중계소로 접근하는 붉은 드론을 조준하세요".into();
        sim.set_var("until", 155);
    }
    let wave = sim.var("wave").clamp(1, 3);
    let age = now.saturating_sub(sim.var("origin")).clamp(0, 1000);
    let mut mask = sim.var("mask");
    let pilot = sim.actor(&sim.player);
    let eye = Vec3::from_array(pilot.pos) + Vec3::Y * pilot.size[1] * 0.30;
    let (s, c) = sim.state.yaw.to_radians().sin_cos();
    let (v, h) = sim.state.pitch.to_radians().sin_cos();
    let aim = Vec3::new(s * h, v, -c * h);
    let pulse = input.fire && now >= sim.var("cool");
    let mut hit = None;
    let mut distance = f32::INFINITY;
    if pulse {
        sim.set_var("cool", now + 12);
        sim.cue("pulse");
        sim.emit("signal", "pulse");
    }
    sim.set_var(
        "charge",
        100 - (sim.var("cool").saturating_sub(now).clamp(0, 12) * 100 / 12),
    );
    if now >= sim.var("until") {
        sim.state.message.clear();
    }
    for lane in 0..3 {
        if mask & (1 << lane) != 0 {
            continue;
        }
        let p = flight(wave, age, lane);
        paint(sim, lane, p, true);
        let d = p - eye;
        let depth = d.dot(aim);
        if pulse
            && depth > 0.
            && depth < distance
            && (d - aim * depth).length_squared() < 0.82 * 0.82
        {
            hit = Some(lane);
            distance = depth;
        }
    }
    burst(sim, now, pulse.then(|| eye + aim * distance.min(12.)));
    if let Some(lane) = hit {
        mask |= 1 << lane;
        sim.set_var("mask", mask);
        sim.set_var("hits", sim.var("hits") + 1);
        sim.state.score = sim.state.score.saturating_add(100 * wave);
        sim.state.message = format!("드론 차단   +{}", 100 * wave);
        sim.set_var("until", 40 + now);
        sim.cue("chime");
        sim.emit("signal", "hit");
        paint(sim, lane, Vec3::ZERO, false);
    }
    if mask == 7 {
        if wave == 3 {
            sim.finish("won");
            return;
        }
        sim.set_var("origin", now);
        sim.set_var("wave", wave + 1);
        sim.set_var("mask", 0);
        sim.state.message = format!("다음 편대 진입     /     {}  of  3", wave + 1);
        sim.set_var("until", now + 80);
        sim.cue("next");
        sim.emit("signal", "wave");
    } else if flight(wave, age, 0).z >= 8. {
        sim.state.health = sim
            .state
            .health
            .saturating_sub(3 - (mask & 7).count_ones() as i32);
        sim.state.health = sim.state.health.max(0);
        sim.set_var("origin", now);
        sim.state.message = "중계소 피격   /   드론 재접근".into();
        sim.set_var("until", now + 100);
        sim.cue("alarm");
        sim.emit("signal", "leak");
        if sim.state.health == 0 {
            sim.finish("lost");
        }
    }
}
