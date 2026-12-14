//! A mounted vehicle and all its loose fittings keep their authored ids. Cargo
//! ownership lives in Inventory and is never copied into the vehicle ledger.
use super::*;

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Fleet {
    mounted: Option<String>,
    vehicles: BTreeMap<String, Vehicle>,
    stations: BTreeMap<String, u32>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Vehicle {
    motor: bool,
    running: bool,
    passenger: bool,
    lights: bool,
    locked: bool,
    window: bool,
    door: bool,
    damage: u8,
    fuel: u32,
    charge: u32,
    speed: f32,
    fittings: Vec<String>,
}

impl Vehicle {
    fn new(sim: &Simulation, base: &Actor) -> Self {
        let motor = kind(base) == "V05";
        let fittings = if motor {
            sim.game
                .actors
                .iter()
                .filter(|a| {
                    matches!(kind(a), "V06" | "V07" | "V08" | "V09")
                        && (a.parent == base.id
                            || (a.parent.is_empty()
                                && pos(a).distance_squared(pos(base)) < 3. * 3.))
                })
                .map(|a| a.id.clone())
                .collect()
        } else {
            Vec::new()
        };
        Self {
            motor,
            running: false,
            passenger: false,
            lights: false,
            locked: tag(base, "locked"),
            window: false,
            door: false,
            damage: 0,
            fuel: if motor { 6000 } else { 0 },
            charge: if motor { 60 } else { 0 },
            speed: 0.,
            fittings,
        }
    }
    fn label(&self) -> String {
        if !self.motor {
            return format!("자전거  {:.1}m/s  ·  W/S 전후진  A/D 방향", self.speed);
        }
        format!(
            "{}  {:.1}m/s  ·  연료 {}  전지 {}  손상 {}%",
            if self.passenger {
                "조수석"
            } else if self.running {
                "시동 켜짐"
            } else {
                "정차"
            },
            self.speed,
            self.fuel,
            self.charge,
            self.damage
        )
    }

    fn visible_controls(&self, sim: &mut Simulation) {
        for id in &self.fittings {
            let Some(base) = sim.game.actor(id) else {
                continue;
            };
            match kind(base) {
                "V06" => {
                    let height = base.size[1] * if self.window { 0.5 } else { 1. };
                    let color = if self.door {
                        "#72B8A7".to_owned()
                    } else {
                        base.color.clone()
                    };
                    sim.change(id, |a| {
                        a.size[1] = height;
                        a.color = color;
                    });
                }
                "V09" => {
                    let color = if self.lights {
                        "#FFF7B5".to_owned()
                    } else {
                        base.color.clone()
                    };
                    sim.change(id, |a| a.color = color);
                }
                _ => {}
            }
        }
    }
}

fn option(action: &str, label: &str, ticks: u32, noise: u8) -> Choice {
    Choice {
        code: format!("ride.{action}"),
        label: label.into(),
        ticks,
        units: 1,
        noise,
        confirm: false,
    }
}

impl State {
    pub(super) fn rider(&self) -> Option<&str> {
        self.fleet.mounted.as_deref()
    }
    pub(super) fn cabin_at(&self, sim: &Simulation, p: Vec3) -> bool {
        let Some(id) = self.rider() else {
            return false;
        };
        let a = sim.actor(id);
        if kind(a) != "V05" {
            return false;
        }
        let d = p - pos(a);
        let forward = dir(a.yaw);
        let right = Vec2::new(-forward.y, forward.x);
        d.y.abs() < 1.5
            && d.xz().dot(right).abs() < a.size[0] * 0.5 + 0.25
            && d.xz().dot(forward).abs() < a.size[2] * 0.5 + 0.25
    }
    pub(super) fn drive_label(&self) -> Option<String> {
        self.fleet.vehicles.get(self.rider()?).map(Vehicle::label)
    }
    pub(super) fn headlights(&self, sim: &Simulation) -> bool {
        self.rider().is_some_and(|id| {
            self.fleet.vehicles.get(id).is_some_and(|v| {
                v.lights && v.charge > 0 && delta(sim.actor(id).yaw - sim.state.yaw).abs() <= 18.
            })
        })
    }
    pub(super) fn fleet_invalid(&self, sim: &Simulation) -> bool {
        self.rider().is_some_and(|id| {
            !self.fleet.vehicles.contains_key(id)
                || !sim.has_actor(id)
                || pos(sim.actor(id))
                    .xz()
                    .distance_squared(pos(sim.actor(&sim.player)).xz())
                    > 0.001
        }) || self.fleet.vehicles.iter().any(|(id, v)| {
            let Some(a) = sim.game.actor(id) else {
                return true;
            };
            !matches!(kind(a), "V04" | "V05")
                || v.motor != (kind(a) == "V05")
                || v.charge > 100
                || v.damage > 100
                || v.fuel > 10000
                || !v.speed.is_finite()
                || v.speed.abs() > 8.
                || (self.rider() != Some(id.as_str())
                    && (v.speed != 0. || v.running || v.passenger || v.lights))
                || v.fittings != Vehicle::new(sim, a).fittings
        }) || self
            .fleet
            .stations
            .iter()
            .any(|(id, n)| *n > 20000 || !sim.has_actor(id) || kind(sim.actor(id)) != "V11")
    }

    pub(super) fn vehicle_choices(&self, sim: &Simulation, id: &str) -> Option<Vec<Choice>> {
        let a = sim.actor(id);
        let v = self.fleet.vehicles.get(id);
        let mut opts = vec![];
        if self.rider() == Some(id) {
            if let Some(v) = v.filter(|v| v.motor) {
                opts.push(option(
                    "ignition",
                    if v.running {
                        "시동 끄기"
                    } else {
                        "시동 걸기  ·  열쇠 필요"
                    },
                    60,
                    3,
                ));
                opts.push(option(
                    "lights",
                    if v.lights {
                        "전조등 끄기"
                    } else {
                        "전조등 켜기"
                    },
                    30,
                    0,
                ));
                opts.push(option("horn", "경적 울리기", 30, 4));
                opts.push(option(
                    "seat",
                    if v.passenger {
                        "운전석으로"
                    } else {
                        "조수석으로"
                    },
                    120,
                    1,
                ));
                opts.push(option(
                    "glass",
                    if v.window {
                        "유리 올리기"
                    } else {
                        "유리 내리기"
                    },
                    60,
                    2,
                ));
            }
            opts.push(option("exit", "왼쪽으로 내리기", 60, 1));
            opts.push(option("other", "오른쪽으로 내리기", 60, 1));
            return Some(opts);
        }
        match kind(a) {
            "V04" => {
                opts.push(option("board", "자전거 타기", 60, 1));
                opts.push(option("lead", "자전거 끌기", 60, 1));
            }
            "V05" => {
                opts.push(option("board", "운전석에 타기", 180, 3));
                opts.push(option("check", "차량 상태 살피기", 30, 0));
            }
            "V06" => {
                opts.push(option("door", "차문 열기 / 닫기", 60, 2));
                opts.push(option("lock", "잠금 전환", 60, 2));
            }
            "V07" | "V08" => return None,
            "V09" => {
                opts.push(option("check", "계기판 살피기", 30, 0));
                opts.push(option("horn", "경적 울리기", 30, 4));
            }
            "V10" => opts.push(option("charge", "주차한 차량 충전", 240, 1)),
            "V11" => opts.push(option("fuel", "주차한 차량에 연료 보충", 120, 2)),
            "V12" => opts.push(option("service", "정차 후 정비  ·  공구 필요", 360, 2)),
            _ => return None,
        }
        Some(opts)
    }

    fn vehicle_id(&self, sim: &Simulation, a: &Actor) -> Result<String, String> {
        if matches!(kind(a), "V04" | "V05") {
            return Ok(a.id.clone());
        }
        let station = matches!(kind(a), "V10" | "V11" | "V12");
        let limit = if station { 5. } else { 3. };
        sim.game
            .actors
            .iter()
            .filter(|def| kind(def) == "V05")
            .map(|def| sim.actor(&def.id))
            .filter(|car| {
                pos(car).distance_squared(pos(a)) <= limit * limit
                    && (!station || self.has_geometry(car, &self.sight.cone))
            })
            .min_by(|x, y| {
                pos(x)
                    .distance_squared(pos(a))
                    .total_cmp(&pos(y).distance_squared(pos(a)))
            })
            .map(|car| car.id.clone())
            .ok_or_else(|| "가까운 곳에 차를 세우고 함께 바라보세요".into())
    }

    fn vehicle_clear(&self, sim: &Simulation, a: &Actor, p: Vec3, yaw: f32) -> bool {
        let radius = a.size[0].min(a.size[2]) * 0.5;
        let span = a.size[0].max(a.size[2]) * 0.5 - radius;
        let advance = flat(dir(yaw + if a.size[0] > a.size[2] { 90. } else { 0. })) * span;
        [-1., -0.5, 0., 0.5, 1.].into_iter().all(|t| {
            let q = p + advance * t;
            q.xz().abs().max_element() <= self.settings.half_extent - radius
                && !(self.scene.low(q) && self.depth() > 0.45)
                && !self.scene.blocked(q, radius, a.size[1], &a.id)
                && !self.agents.iter().any(|b| {
                    let d = pos(sim.actor(&b.id)) - q;
                    d.y.abs() < 1.5 && d.xz().abs().max_element() < radius + 0.28
                })
        })
    }

    pub(super) fn vehicle_commit(
        &mut self,
        sim: &mut Simulation,
        j: &Job,
    ) -> Result<String, String> {
        if !sim.has_actor(&j.id)
            || !self
                .vehicle_choices(sim, &j.id)
                .is_some_and(|list| list.iter().any(|c| c.code == j.code))
        {
            return Err("차량 작업 대상이 바뀌었습니다".into());
        }
        let a = sim.actor(&j.id);
        let id = self.vehicle_id(sim, a)?;
        let car = sim.actor(&id).clone();
        let mut v =
            self.fleet.vehicles.get(&id).cloned().unwrap_or_else(|| {
                Vehicle::new(sim, sim.game.actor(&id).expect("authored vehicle"))
            });
        let onboard = self.rider() == Some(id.as_str());
        if v.speed.abs() > 0.01 && !matches!(j.code.as_str(), "ride.horn" | "ride.lights") {
            return Err("먼저 정차하세요".into());
        }
        let p = pos(&car);
        let mut changed = false;
        let msg = match j.code.as_str() {
            "ride.check" => return Ok(v.label()),
            "ride.board" if !onboard && self.rider().is_none() => {
                if self.inventory.held().is_some() || self.grapple {
                    return Err("양손과 몸이 자유로워야 합니다".into());
                }
                if v.locked {
                    return Err("먼저 차문 잠금을 푸세요".into());
                }
                self.fleet.mounted = Some(id.clone());
                self.sprint = false;
                self.focus = false;
                self.low = false;
                v.door = false;
                sim.change(&sim.player.clone(), |hero| {
                    hero.pos = [p.x, if v.motor { 1.13 } else { 1.03 }, p.z]
                });
                changed = true;
                "탑승  ·  W/S 전후진  A/D 방향  E 조작"
            }
            "ride.exit" | "ride.other" if onboard => {
                let angle = car.yaw + if car.size[0] > car.size[2] { 90. } else { 0. };
                let side = if j.code == "ride.exit" { -1. } else { 1. };
                let mut q =
                    p + flat(dir(angle + 90.)) * side * (car.size[0].min(car.size[2]) * 0.5 + 0.58);
                q.y = 0.9;
                if (q.xz() - p.xz())
                    .abs()
                    .cmplt(Vec3::from_array(car.size).xz() * 0.5 + Vec2::splat(0.33))
                    .all()
                {
                    let offset = if (q.x - p.x).abs() > (q.z - p.z).abs() {
                        0
                    } else {
                        2
                    };
                    q[offset] = p[offset]
                        + (q[offset] - p[offset]).signum() * (car.size[offset] / 2. + 0.58);
                }
                if !self.can_walk(sim, p, q)
                    || !self.scene.clear(p, q, &id, true)
                    || (self.depth() > 0.45 && self.scene.low(q))
                {
                    return Err("내릴 공간이 없습니다. 반대편을 확인하세요".into());
                }
                v.running = false;
                v.passenger = false;
                v.lights = false;
                v.speed = 0.;
                self.fleet.mounted = None;
                sim.change(&sim.player.clone(), |hero| hero.pos = q.to_array());
                changed = true;
                "하차 완료"
            }
            "ride.lead" if !v.motor && !onboard => {
                let step = flat(dir(sim.state.yaw)) * 0.1;
                let mut q = p;
                for _ in 0..8 {
                    if !self.vehicle_clear(sim, &car, q + step, car.yaw) {
                        return Err("이동할 자리가 없습니다".into());
                    }
                    q += step;
                }
                sim.change(&id, |a| a.pos = q.to_array());
                changed = true;
                "자전거를 옮겼습니다"
            }
            "ride.ignition" if onboard && v.motor && !v.passenger => {
                if !v.running {
                    if !self.inventory.has("I02") {
                        return Err("차량 열쇠가 필요합니다".into());
                    }
                    if v.charge < 2 || v.fuel == 0 || v.damage >= 100 {
                        return Err("전지, 연료, 손상을 확인하세요".into());
                    }
                    v.charge -= 2;
                }
                v.running = !v.running;
                if v.running {
                    "시동을 걸었습니다"
                } else {
                    "시동을 껐습니다"
                }
            }
            "ride.seat" if onboard => {
                if !v.passenger
                    && v.fittings
                        .iter()
                        .any(|id| kind(sim.actor(id)) == "V07" && self.inventory.seat_blocked(id))
                {
                    return Err("조수석의 큰 짐을 먼저 옮기세요".into());
                }
                v.passenger = !v.passenger;
                if v.passenger {
                    "조수석"
                } else {
                    "운전석"
                }
            }
            "ride.lock" => {
                if !self.inventory.has("I02") || v.door {
                    return Err("문을 닫고 열쇠를 준비하세요".into());
                }
                v.locked = !v.locked;
                if v.locked { "잠금" } else { "잠금 해제" }
            }
            "ride.door" => {
                if v.locked {
                    return Err("차문이 잠겨 있습니다".into());
                }
                v.door = !v.door;
                if v.door {
                    "차문 열림"
                } else {
                    "차문 닫힘"
                }
            }
            "ride.glass" if onboard => {
                v.window = !v.window;
                if v.window {
                    "차창 열림"
                } else {
                    "차창 닫힘"
                }
            }
            "ride.lights" if onboard => {
                if v.charge == 0 {
                    return Err("차량 전지 소진".into());
                }
                v.lights = !v.lights;
                if v.lights {
                    "전조등 켜짐"
                } else {
                    "전조등 꺼짐"
                }
            }
            "ride.horn" => {
                if v.charge == 0 {
                    return Err("차량 전지 소진".into());
                }
                v.charge -= 1;
                v.lights &= v.charge > 0;
                "경적을 울렸습니다"
            }
            "ride.charge" if !onboard => {
                let amount = (100 - v.charge).min(20).min(self.inventory.power());
                if amount == 0 || !self.inventory.spend(amount) {
                    return Err("충전 전지 또는 여유 용량이 필요합니다".into());
                }
                v.charge += amount;
                "차량 전지 충전 완료"
            }
            "ride.fuel" if !onboard => {
                if !self.inventory.supplied() {
                    return Err("주유기 전원이 필요합니다".into());
                }
                let reserve = self.fleet.stations.entry(j.id.clone()).or_insert(20000);
                let amount = (10000 - v.fuel).min(*reserve).min(2000);
                if amount == 0 {
                    return Err("주유기 잔량과 차량 용량을 확인하세요".into());
                }
                *reserve -= amount;
                v.fuel += amount;
                "연료 보충 완료"
            }
            "ride.service" if !onboard => {
                if !self.inventory.has("C02") {
                    return Err("정비 공구가 필요합니다".into());
                }
                v.damage = v.damage.saturating_sub(25);
                "차량 정비 완료"
            }
            _ => return Err("지금은 조작할 수 없습니다".into()),
        };
        v.visible_controls(sim);
        self.fleet.vehicles.insert(id, v);
        if changed {
            self.rebuild(sim);
        }
        Ok(msg.into())
    }

    pub(super) fn drive(&mut self, sim: &mut Simulation, c: &Controls) -> bool {
        let Some(id) = self.rider().map(str::to_owned) else {
            return false;
        };
        let Some(mut v) = self.fleet.vehicles.remove(&id) else {
            return false;
        };
        self.walking = false;
        self.sprint = false;
        self.low = false;
        self.focus = c.focus;
        let car = sim.actor(&id);
        let p = pos(car);
        let stopped = self.job.is_some() || self.panel != 0 || v.passenger;
        let can_go = if v.motor {
            v.running && v.fuel > 0 && v.damage < 100
        } else {
            self.stamina > 0.
        };
        let max = if v.motor {
            8. * (1. - v.damage as f32 / 120.)
        } else {
            5.
        };
        let speed = if self.scene.low(p) && self.depth() >= 0.15 {
            max * 0.45
        } else {
            max
        };
        let goal = if can_go && !stopped {
            speed * c.y.clamp(-0.45, 1.)
        } else {
            0.
        };
        let rate = if goal == 0. { 0.22 } else { 0.085 };
        v.speed += (goal - v.speed).clamp(-rate, rate);
        if v.speed.abs() > 0.001 {
            let turn = c.x.clamp(-1., 1.) * v.speed.clamp(-1., 1.) * 1.5;
            let yaw = delta(car.yaw + turn);
            let next = p + flat(dir(yaw + if car.size[0] > car.size[2] { 90. } else { 0. }))
                * v.speed
                / HZ as f32;
            if self.vehicle_clear(sim, car, next, yaw) {
                for key in &v.fittings {
                    sim.change(key, |a| {
                        let offset = pos(a) - p;
                        let (sin, cos) = turn.to_radians().sin_cos();
                        a.pos = (next
                            + Vec3::new(
                                offset.x * cos - offset.z * sin,
                                offset.y,
                                offset.x * sin + offset.z * cos,
                            ))
                        .to_array();
                        a.yaw = delta(a.yaw + turn);
                    });
                }
                sim.change(&id, |a| {
                    a.pos = next.to_array();
                    a.yaw = yaw;
                });
                sim.change(&sim.player.clone(), |a| {
                    a.pos[0] = next.x;
                    a.pos[2] = next.z;
                });
                if !v.motor {
                    self.stamina = (self.stamina - 0.035).max(0.);
                }
            } else {
                if v.motor && v.speed.abs() > 3. {
                    v.damage = (v.damage + 5).min(100);
                }
                v.speed = 0.;
                self.tip("앞이 막혀 정차했습니다");
            }
        } else {
            self.stamina = (self.stamina + 0.06).min(100.);
        }
        if v.running && self.ticks.is_multiple_of(HZ) {
            v.fuel = v.fuel.saturating_sub(1 + v.speed.abs().round() as u32);
            if v.fuel == 0 {
                v.running = false;
            }
            self.sound(sim, p, 3, "action");
        }
        if v.lights && self.ticks.is_multiple_of(10 * HZ) {
            v.charge = v.charge.saturating_sub(1);
            v.lights = v.charge > 0;
            if !v.lights {
                v.visible_controls(sim);
            }
        }
        self.fleet.vehicles.insert(id, v);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> (Simulation, Box<State>) {
        let game = Game {
            mode: "third_person".into(),
            mechanic: "survival".into(),
            health: 100,
            survival: Some(Settings {
                days: 0,
                ..Default::default()
            }),
            actors: vec![
                Actor {
                    id: "hero".into(),
                    kind: "player".into(),
                    pos: [-1.65, 0.9, 0.],
                    size: [0.65, 1.8, 0.65],
                    ..Default::default()
                },
                Actor {
                    id: "car".into(),
                    kind: "solid".into(),
                    tags: vec!["V05".into(), "interactive".into(), "opaque".into()],
                    pos: [0., 0.75, 0.],
                    size: [2., 1.5, 4.],
                    ..Default::default()
                },
                Actor {
                    id: "trunk".into(),
                    tags: vec!["V08".into(), "dynamic".into(), "interactive".into()],
                    pos: [0., 0.7, 2.1],
                    size: [1.7, 1., 0.1],
                    ..Default::default()
                },
                Actor {
                    id: "key".into(),
                    tags: vec!["I02".into(), "item".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut sim = Simulation::new(&game);
        let s = sim.state.survival.take().unwrap();
        (sim, s)
    }
    fn job(code: &str) -> Job {
        Job {
            id: "car".into(),
            code: format!("ride.{code}"),
            kind: "V05".into(),
            ..Default::default()
        }
    }
    #[test]
    fn a_mounted_save_preserves_fuel_fittings_and_driver_position() {
        let (mut sim, mut s) = stage();
        s.vehicle_commit(&mut sim, &job("board")).unwrap();
        assert!(s.vehicle_commit(&mut sim, &job("ignition")).is_err());
        s.inventory.apply("key", "I02", "pickup").unwrap();
        s.vehicle_commit(&mut sim, &job("ignition")).unwrap();
        for _ in 0..60 {
            s.ticks += 1;
            assert!(s.drive(
                &mut sim,
                &Controls {
                    y: 1.,
                    ..Default::default()
                }
            ));
        }
        assert!(s.fleet.vehicles["car"].fuel < 6000);
        assert!(pos(sim.actor("car")).z < -1.);
        assert_eq!(pos(sim.actor("hero")).xz(), pos(sim.actor("car")).xz());
        assert!((pos(sim.actor("trunk")).z - pos(sim.actor("car")).z - 2.1).abs() < 0.001);
        assert!(s.vehicle_commit(&mut sim, &job("exit")).is_err());
        sim.state.survival = Some(s);
        let data = sim.save();
        sim.load(&data).unwrap();
        let mut s = sim.state.survival.take().unwrap();
        assert_eq!(s.rider(), Some("car"));
        assert!(s.fleet.vehicles["car"].running);
        for _ in 0..40 {
            s.ticks += 1;
            s.drive(&mut sim, &Controls::default());
        }
        s.vehicle_commit(&mut sim, &job("exit")).unwrap();
        assert!(s.rider().is_none());
        assert!(!s.scene.blocked(pos(sim.actor("hero")), 0.325, 1.8, ""));
    }

    #[test]
    fn headlights_do_not_reveal_a_target_behind_the_driver() {
        let (mut sim, mut s) = stage();
        s.settings.start_minute = 1200;
        s.vehicle_commit(&mut sim, &job("board")).unwrap();
        s.vehicle_commit(&mut sim, &job("lights")).unwrap();
        let cone = s.cone(&sim);
        assert!(cone.sees(&s.scene, Vec3::new(0., 1., -10.), ""));
        assert!(!cone.sees(&s.scene, Vec3::new(0., 1., 3.), ""));
        sim.state.yaw = 180.;
        assert!(!s.headlights(&sim));
    }
}
