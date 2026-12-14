//! World interactions with physical consequences outside the inventory.
use super::*;

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Facilities {
    mooring: BTreeMap<String, String>,
    sign: BTreeMap<String, (String, u32)>,
    removed: BTreeSet<String>,
    gate_waiting: bool,
}

impl State {
    pub(super) fn fixtures_invalid(&self, sim: &Simulation) -> bool {
        let f = &self.facilities;
        let check = |id: &str, k: &str| sim.has_actor(id) && kind(sim.actor(id)) == k;
        f.mooring.iter().any(|(k, v)| {
            !check(k, "C10")
                || !sim.has_actor(v)
                || !matches!(kind(sim.actor(v)), "W04" | "V01" | "V03")
        }) || f
            .sign
            .iter()
            .any(|(k, (v, n))| !check(k, "C08") || !(check(v, "W02") || check(v, "W15")) || *n >= 3)
            || f.removed.iter().any(|v| !check(v, "A18"))
    }
    pub(super) fn moored(&self, id: &str) -> bool {
        self.facilities.mooring.values().any(|v| v == id)
    }
    pub(super) fn gate(&mut self, sim: &Simulation) {
        if (self.pump == 0 && !self.facilities.gate_waiting)
            || (self.pump > 0 && self.facilities.gate_waiting)
        {
            return;
        }
        let mut update = false;
        self.facilities.gate_waiting = false;
        for a in &sim.game.actors {
            if kind(a) != "W09" {
                continue;
            }
            if self.pump > 0 {
                self.facilities.gate_waiting = true;
                update |= self.open.insert(a.id.clone());
            } else if self.occupied(sim, &a.id, pos(a), Vec3::from_array(a.size)) {
                self.facilities.gate_waiting = true;
            } else {
                update |= self.open.remove(&a.id);
            }
        }
        if update {
            self.rebuild(sim);
        }
    }
    fn occupied(&self, sim: &Simulation, id: &str, center: Vec3, size: Vec3) -> bool {
        sim.visible().any(|a| {
            a.id != id
                && (matches!(a.kind.as_str(), "player" | "npc" | "vehicle") || kind(a) == "V01")
                && (pos(a) - center)
                    .abs()
                    .cmplt((size + Vec3::from_array(a.size)) * 0.5)
                    .all()
        })
    }
    pub(super) fn surface_side(&self, a: &Actor) -> bool {
        let axis = if a.size[0] > a.size[2] { 2 } else { 0 };
        let side =
            (self.sight.cone.eye[axis] - a.pos[axis]) * if tag(a, "reverse") { -1. } else { 1. };
        if kind(a) == "F01" {
            side < 0.
        } else {
            side > 0.
        }
    }
    pub(super) fn fixture_options(&self, id: &str, k: &str) -> Vec<Choice> {
        let mut out = vec![];
        let mut add = |code: &str, label: &str, ticks, noise, confirm| {
            out.push(Choice {
                code: format!("facility.{code}"),
                label: label.into(),
                ticks,
                noise,
                confirm,
                units: 1,
            })
        };
        match k {
            "W09" => add("gate", "차수문과 배수 잔여 시간 확인", 1, 0, false),
            "W07" => add("depth", "현재 수심 확인", 1, 0, false),
            "N03" => add("mud", "발과 신발 상태 확인", 1, 0, false),
            "N01" => add("brush", "갈대밭 살피기", 30, 1, false),
            "V02" => add("bus", "유리창과 버스 차체 살피기", 1, 0, false),
            "L05" => add("weather", "해안 기상 예보 확인", 60, 0, false),
            "L06" => add("grid", "전력 공급 일정과 현재 상태 확인", 60, 0, false),
            "N11" => add("clean", "축사 바닥 청소", 240, 2, false),
            "C07" => {
                add("move", "수납대 한 칸 밀기", 240, 2, true);
                add("turn", "수납대 90° 회전", 240, 2, true);
            }
            "C08" => {
                if self.facilities.sign.contains_key(id) {
                    add("rename", "표식 이름 변경", 120, 1, false);
                    add("unmark", "급수소 표식 떼기", 120, 1, false);
                } else {
                    add("mark", "확인한 급수대에 표식 연결", 120, 1, false);
                }
            }
            "C10" => {
                if self.facilities.mooring.contains_key(id) {
                    add("free", "고정한 짐 풀기", 120, 1, false);
                } else {
                    add("tie", "부근의 짐 묶기", 120, 1, false);
                }
            }
            "K17" => {
                if !self.cleared.contains(id) {
                    add("ash", "식은 잔해 청소", 300, 2, false);
                }
            }
            "A18" => {
                if self.facilities.removed.contains(id) {
                    add("place", "경사로 재설치", 360, 3, true);
                } else {
                    add("lift", "경사로 거두기", 360, 3, true);
                }
            }
            "E13" => add("elevator", "승강기로 다른 층 이동", 120, 2, true),
            _ => {}
        }
        out
    }
    pub(super) fn fixture_commit(
        &mut self,
        sim: &mut Simulation,
        j: &Job,
    ) -> Result<String, String> {
        let id = &j.id;
        let a = sim.actor(id);
        let p = pos(a);
        let player = pos(sim.actor(&sim.player));
        let code = j.code.trim_start_matches("facility.");
        let msg = match code {
            "depth" | "gate" => {
                return Ok(format!(
                    "수심 {:.0} cm   ·   배수 {}분 남음",
                    self.depth() * 100.,
                    self.pump.div_ceil(HZ)
                ));
            }
            "mud" => {
                return Ok(format!(
                    "젖음 {:.0}%   ·   진흙에서는 발이 느려집니다",
                    self.wet
                ));
            }
            "brush" => "키 큰 갈대 너머는 보이지 않습니다",
            "bus" => "고장 난 버스   ·   차창 높이로만 볼 수 있습니다",
            "weather" => {
                let text = self.forecast();
                self.notes.retain(|v| !v.starts_with("예보 "));
                self.notes.insert(format!("예보 {text}"));
                return Ok(text);
            }
            "grid" => {
                self.notes.insert("전력망   ·   첫날 18시 공급 중단".into());
                if self.powered() {
                    "18시에 전력 공급이 중단됩니다"
                } else if self.inventory.supplied() {
                    "정전   ·   보조 전원 사용 중"
                } else {
                    "전력망 정전   ·   발전기나 전지를 사용하세요"
                }
            }
            "clean" => {
                if !self.inventory.has("K15") {
                    return Err("청소 세트가 필요합니다".into());
                }
                self.inventory.clean_pen();
                "축사 바닥을 청소했습니다"
            }
            "move" | "turn" => {
                let mut size = Vec3::from_array(a.size);
                let mut dest = p;
                if code == "turn" {
                    std::mem::swap(&mut size.x, &mut size.z);
                } else {
                    let f = dir(sim.state.yaw);
                    if f.x.abs() > f.y.abs() {
                        dest.x += f.x.signum() * 0.5;
                    } else {
                        dest.z += f.y.signum() * 0.5;
                    }
                }
                if (dest.abs() + size * 0.5).xz().max_element() > self.settings.half_extent
                    || self.scene.space_taken(dest, size, id)
                    || self.occupied(sim, id, dest, size)
                    || self.scene.low(dest) && self.depth() >= 0.15
                {
                    return Err("배치할 공간이 부족하거나 바닥이 불안정합니다".into());
                }
                sim.change(id, |a| {
                    a.pos = dest.to_array();
                    a.size = size.to_array();
                });
                self.rebuild(sim);
                "수납대를 옮겼습니다"
            }
            "mark" => {
                let tank = sim
                    .game
                    .actors
                    .iter()
                    .filter(|b| {
                        matches!(kind(b), "W02" | "W15") && self.memory.known.contains_key(&b.id)
                    })
                    .min_by(|a, b| {
                        pos(a)
                            .distance_squared(p)
                            .total_cmp(&pos(b).distance_squared(p))
                    })
                    .ok_or("먼저 급수대를 확인하세요")?;
                self.facilities
                    .sign
                    .insert(id.clone(), (tank.id.clone(), 0));
                return Ok(format!("급수소   ·   {} 연결", tank.id));
            }
            "rename" => {
                let (tank, n) = self
                    .facilities
                    .sign
                    .get_mut(id)
                    .ok_or("연결한 급수대가 없습니다")?;
                *n = (*n + 1) % 3;
                return Ok(format!(
                    "{}   ·   {}",
                    ["급수소", "마을 식수", "비상 급수"][*n as usize],
                    tank
                ));
            }
            "unmark" => {
                self.facilities.sign.remove(id);
                "표식을 뗐습니다"
            }
            "tie" => {
                let cargo = self
                    .sight
                    .targets
                    .iter()
                    .find(|n| {
                        let b = sim.actor(n);
                        matches!(kind(b), "V01" | "V03" | "W04")
                            && !self.moored(n)
                            && pos(b).distance(p) < 2.
                    })
                    .ok_or("고정점 옆에 짐을 놓고 함께 바라보세요")?;
                self.facilities.mooring.insert(id.clone(), cargo.clone());
                "짐을 고정했습니다"
            }
            "free" => {
                self.facilities.mooring.remove(id);
                "짐을 풀었습니다"
            }
            "ash" => {
                if self.ticks < 30 * HZ {
                    return Err("잔해가 아직 뜨겁습니다".into());
                }
                if !self.inventory.has("K15") {
                    return Err("청소 세트가 필요합니다".into());
                }
                self.cleared.insert(id.clone());
                "잔해를 치웠습니다"
            }
            "place" | "lift" => {
                let mut size = Vec3::from_array(a.size);
                size.y += 1.8;
                if self.occupied(sim, id, p, size) {
                    return Err("경사로 위를 비워 주세요".into());
                }
                if code == "place" {
                    if self.scene.space_taken(p, Vec3::from_array(a.size), id)
                        || (p.abs() + size * 0.5).xz().max_element() > self.settings.half_extent
                    {
                        return Err("경사로의 양쪽 끝에 받침이 필요합니다".into());
                    }
                    self.facilities.removed.remove(id);
                    self.open.remove(id);
                } else {
                    self.facilities.removed.insert(id.clone());
                    self.open.insert(id.clone());
                }
                self.rebuild(sim);
                "경사로 배치를 바꿨습니다"
            }
            "elevator" => {
                let mut destination = player;
                destination.y = if player.y < 3. { 4.5 } else { 0.9 };
                if !self.scene.bridge(destination)
                    || self.scene.blocked(destination, 0.325, 1.8, "")
                {
                    return Err("승강장 안에서 호출하세요".into());
                }
                if !self.inventory.supplied() && !self.inventory.spend(10) {
                    let stairs = self
                        .memory
                        .known
                        .keys()
                        .any(|k| sim.has_actor(k) && kind(sim.actor(k)) == "A14");
                    return Err(if stairs {
                        "전력 부족   ·   확인한 계단을 이용하세요"
                    } else {
                        "전력 부족   ·   전지 10 필요"
                    }
                    .into());
                }
                sim.change(&sim.player.clone(), |a| a.pos = destination.to_array());
                "승강장에 도착했습니다"
            }
            _ => return Err("사용할 수 없는 설비입니다".into()),
        };
        Ok(msg.into())
    }
}
