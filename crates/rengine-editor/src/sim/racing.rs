//! Circuit racing. Longitudinal progress and lateral motion use integer
//! millimetres per tick. The authored route samples the centre line every 5 m.
use super::*;

const SEGMENT: i32 = 5_000;
const CRUISE: i32 = 440;
const LAPS: i32 = 2;
const GATES: i32 = 4;

struct Road {
    x: f32,
    z: f32,
    yaw: f32,
    bend: f32,
}

fn sample(path: &[[f32; 3]], distance: i32) -> Road {
    let n = path.len();
    let i = (distance / SEGMENT) as usize % n;
    let t = (distance % SEGMENT) as f32 / SEGMENT as f32;
    let a = path[i];
    let b = path[(i + 1) % n];
    let tangent = |i: usize| {
        let p = path[(i + n - 1) % n];
        let q = path[(i + 1) % n];
        (q[0] - p[0]).atan2(p[2] - q[2])
    };
    let start = tangent(i);
    let change = tangent(i + 1) - start;
    let turn = change.sin().atan2(change.cos());
    Road {
        x: a[0] + t * (b[0] - a[0]),
        z: a[2] + t * (b[2] - a[2]),
        yaw: start + t * turn,
        bend: (turn / 0.18).clamp(-1., 1.),
    }
}

fn place(sim: &mut Simulation, id: &str, road: &Road, lane: i32, slip: i32) {
    let (s, c) = road.yaw.sin_cos();
    let x = road.x + lane as f32 * c / 1000.;
    let z = road.z + lane as f32 * s / 1000.;
    // Imported cars face +Z and the camera faces -Z at zero yaw.
    let yaw = road.yaw.to_degrees() + 180. + slip as f32 * 0.075;
    for key in [id, &format!("{id}-shadow")] {
        sim.change(key, |a| {
            a.pos[0] = x;
            a.pos[2] = z;
            a.yaw = yaw;
        });
    }
}

pub(super) fn step(sim: &mut Simulation, input: &Controls) {
    let Some(track) = sim
        .game
        .actor("route")
        .filter(|a| (4..=10_000).contains(&a.path.len()))
    else {
        sim.state.message = "주행 경로를 확인하세요".into();
        sim.finish("lost");
        return;
    };
    let lap = SEGMENT * track.path.len() as i32;
    let travelled = sim.var("distance").clamp(0, lap * LAPS);
    let mut cooldown = sim.var("charge").saturating_sub(1).clamp(0, 359);
    let boost = input.dash && cooldown == 0 && input.y > 0.;
    if boost {
        cooldown = 360;
    }
    let turbo = cooldown > 288;
    let mut speed = sim.var("velocity").clamp(0, 570);
    if input.y < 0. {
        speed = (speed - 8).max(0);
    } else if input.y <= 0. || (speed > CRUISE && !turbo) {
        speed = (speed - 2).max(0);
    } else {
        speed = if turbo {
            (speed + 6).min(570)
        } else {
            (speed + 3).min(CRUISE)
        };
    }

    let distance = travelled + speed;
    let road = sample(&track.path, distance);
    let next = sample(&track.path, distance + 12_000);
    let mut lane = sim.var("lane").clamp(-4300, 4300);
    let velocity = speed as f32 / CRUISE as f32;
    // Countersteer against outward drift. Lifting off or braking before
    // bends buys grip. A little self-centring makes keyboard taps usable.
    let steering = input.x.clamp(-1., 1.) - road.bend * 0.71 * velocity;
    let target = (steering * 135. - lane as f32 * 0.010) * velocity;
    let previous_slip = sim.var("slip").clamp(-400, 400) as f32;
    let mut slip = (previous_slip * 0.78 + target * 0.22).round() as i32;
    lane += slip;
    let hit = lane.abs() > 4300;
    if hit {
        lane = 3550 * lane.signum();
        slip = -lane.signum() * 65;
        speed = speed * 3 / 5;
    }

    // A steady rival runs the inside lane; switch lanes before a close pass.
    let rival_distance = sim.var("rival").clamp(0, lap * LAPS) + 345;
    let rival_road = sample(&track.path, rival_distance);
    let lead = distance - rival_distance;
    let rival_lane = if sim.state.elapsed == 1 {
        2750
    } else {
        sim.var("rival_lane").clamp(-3150, 3150)
    };
    let aim = if lead.abs() < 5000 {
        // Only change lanes when the cars are longitudinally separated.
        if rival_lane >= lane { 2750 } else { -2750 }
    } else if lead.abs() > 12_000 || lane < -1000 {
        2750
    } else if lane > 1000 {
        -2750
    } else {
        2750 * rival_lane.signum()
    };
    let mut rival_lane = rival_lane + (aim - rival_lane).clamp(-105, 105);
    if lead.abs() < 4550 && (rival_lane - lane).abs() < 1950 {
        // Side contact deflects both cars without clipping through a guardrail.
        let side = if rival_lane >= lane { 1 } else { -1 };
        rival_lane = (lane + 1950 * side).clamp(-3500, 3500);
        lane = rival_lane - 1950 * side;
        slip = -side * 42;
        speed = speed.saturating_sub(20).max(0);
    }

    if boost {
        sim.emit("signal", "boost");
        sim.cue("turbo");
    }
    if hit && sim.state.tick >= sim.state.immune_until {
        sim.state.health = sim.state.health.saturating_sub(1);
        sim.state.immune_until = sim.state.tick.saturating_add(64);
        sim.cue("skid");
        sim.emit("signal", "rail");
    }
    let passed = distance * GATES / lap;
    if passed > travelled * GATES / lap {
        sim.state.score = passed;
        sim.cue("gate");
        sim.emit("signal", "gate");
        if passed == GATES {
            sim.emit("signal", "lap");
        }
    }

    sim.set_var("velocity", speed);
    sim.set_var("distance", distance);
    sim.set_var("lane", lane);
    sim.set_var("slip", slip);
    sim.set_var("charge", cooldown);
    sim.set_var("rival", rival_distance);
    sim.set_var("rival_lane", rival_lane);
    sim.set_var("lead", lead / 1000);
    sim.set_var("rank", if lead >= 0 { 1 } else { 2 });
    sim.set_var("kmh", speed * 216 / 1000);
    sim.set_var("lap", (distance / lap + 1).min(LAPS));
    sim.set_var("boost_sec", (cooldown + 59) / 60);
    sim.state.message = if sim.state.tick < sim.state.immune_until {
        "가드레일 충돌  ·  감속하세요"
    } else if turbo {
        "BOOST   /   가속 중"
    } else if next.bend > 0.58 {
        "우회전   >>   D"
    } else if next.bend < -0.42 {
        "A   <<   좌회전"
    } else {
        "직선 구간   /   W"
    }
    .into();
    let player = sim.player.clone();
    place(sim, &player, &road, lane, slip);
    place(sim, "rival", &rival_road, rival_lane, 0);
    sim.state.yaw = road.yaw.to_degrees();
    sim.state.pitch = 4. + 2. * velocity;
    if sim.state.health <= 0 {
        sim.finish("lost");
    } else if distance >= LAPS * lap {
        sim.finish("won");
    } else if rival_distance >= LAPS * lap {
        sim.emit("signal", "overtaken");
        sim.finish("lost");
    }
}
