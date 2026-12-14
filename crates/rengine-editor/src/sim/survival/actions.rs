use super::*;

pub(super) fn action(code: &str, label: &str, ticks: u32, noise: u8, confirm: bool) -> Choice {
    Choice {
        code: code.into(),
        label: label.into(),
        ticks,
        noise,
        confirm,
        units: 1,
    }
}

impl State {
    pub(super) fn choices(&self, sim: &Simulation, id: &str) -> Vec<Choice> {
        if id.is_empty() {
            let mut own = self.inventory.options("", "");
            self.device_choices(&mut own, "", "");
            self.personal_choices(&mut own);
            return own;
        }
        if !sim.has_actor(id) || !self.sight.targets.iter().any(|s| s == id) {
            return Vec::new();
        }
        if let Some(opts) = self.vehicle_choices(sim, id) {
            return opts;
        }
        let a = sim.actor(id);
        let k = kind(a);
        let opened = self.open.contains(id);
        let mut out = Vec::new();
        let mut put = |code: &str, label: &str, ticks, noise, confirm| {
            out.push(action(code, label, ticks, noise, confirm))
        };
        match k {
            "A04" | "A05" | "A06" | "A07" | "A08" | "A10" | "A15" | "A16" | "A17" | "N11" => {
                if !self.locked.contains(id) {
                    let label = match (k, opened) {
                        ("A08", false) => "커튼 걷기",
                        ("A08", true) => "커튼 치기",
                        ("A07", false) => "창문 열기",
                        ("A07", true) => "창문 닫기",
                        (_, false) => "문 열기",
                        (_, true) => "문 닫기",
                    };
                    put(
                        "toggle",
                        label,
                        match k {
                            "A06" => 60,
                            "A16" => 180,
                            _ => 30,
                        },
                        if k == "A06" { 2 } else { 1 },
                        false,
                    );
                    if opened && k == "A07" {
                        put("vault", "창틀 넘기", 120, 2, true);
                    }
                }
                if !opened && matches!(k, "A04" | "A05") {
                    put(
                        "lock",
                        if self.locked.contains(id) {
                            "잠금 풀기"
                        } else {
                            "잠그기"
                        },
                        60,
                        1,
                        false,
                    );
                    if k == "A05" {
                        put("check_key", &self.inventory.lock_hint(id), 30, 0, false);
                    }
                }
            }
            "A09" => {
                if !self.cleared.contains(id) {
                    put("sweep", "유리 조각 정리", 180, 2, false);
                }
                put("vault", "창틀 넘기", 120, 2, true);
            }
            "A11" => put("vault", "난간 넘기", 90, 2, true),
            "A12" | "A14" => put(
                "climb",
                if sim.actor(&sim.player).pos[1] < 3. {
                    "육교 오르기"
                } else {
                    "아래로 내려가기"
                },
                240,
                2,
                false,
            ),
            "W08" => put("pump", "배수 90분  ·  전지 사용", 300, 4, true),
            "E02" => put(
                "lamp",
                if self.lamp {
                    "거점등 끄기"
                } else {
                    "거점등 켜기"
                },
                30,
                1,
                !self.lamp && !self.powered() && self.paid == 0,
            ),
            "F16" | "W06" | "E06" => put("schedule", "급수 안내와 물때표 읽기", 60, 0, false),
            "E05" | "E07" => self.device_choices(&mut out, id, k),
            "E11" => put("send", "급수 기록 송신", 360, 3, false),
            "F10" | "F11" | "I14" => {
                put("sleep", "새벽 6시까지 자기", 120, 1, true);
                put("nap", "두 시간 자기", 120, 1, true);
            }
            "F09" => put("sit", "앉아서 쉬기", 60, 1, false),
            "V01" | "V03" => put("roll", "앞으로 밀기", 60, 2, false),
            "W11" => put("net", "그물에서 짐 건지기", 180, 2, false),
            _ => {}
        }
        if out.is_empty() || matches!(k, "V03" | "F11") {
            out.extend(self.inventory.options(id, k));
        }
        if matches!(k, "F01" | "F02" | "F03") && !self.surface_side(a) {
            out.retain(|c| matches!(c.code.split(':').next(), Some("place" | "lift" | "inspect")));
            out.push(action("side", "반대편에서 수색 가능", 1, 0, false));
        }
        if self.moored(id) {
            return vec![action("tied", "밧줄 고정 상태 확인", 1, 0, false)];
        }
        out.extend(self.fixture_options(id, k));
        if out.is_empty() {
            out.push(action("look", "살펴보기", 1, 0, false));
        }
        out
    }
    pub(super) fn menu(&self, sim: &Simulation) -> Vec<(String, Choice)> {
        if self.panel == 1 {
            return self
                .choices(sim, "")
                .into_iter()
                .map(|a| (String::new(), a))
                .collect();
        }
        let mut out = Vec::new();
        for id in &self.sight.targets {
            for c in self.choices(sim, id) {
                out.push((id.clone(), c));
            }
        }
        out
    }
    fn close(&mut self) {
        self.panel = 0;
        self.selected = 0;
        self.panel_target.clear();
        self.confirm = None;
        self.hold = 0;
        self.held_target.clear();
        self.held_verb.clear();
    }
    pub(super) fn stop(&mut self, sim: &mut Simulation) {
        if let Some(j) = self.job.take() {
            if matches!(j.code.as_str(), "climb" | "vault") {
                let p = if j.remaining > j.ticks / 2 {
                    j.start
                } else {
                    j.end
                };
                sim.change(&sim.player.clone(), |a| a.pos = p);
            }
            self.tip("작업 중단   ·   완료한 분량은 유지됩니다");
        }
        self.asleep = 0;
        self.close();
    }
    pub(super) fn process(&mut self, sim: &mut Simulation, c: &Controls) {
        if c.button == "cancel" {
            self.stop(sim);
            self.perceive(sim);
            return;
        }
        if self.asleep > 0 {
            if self.minute() >= self.asleep {
                self.asleep = 0;
                self.tip("잠에서 깼습니다");
                self.perceive(sim);
            }
            return;
        }
        if c.jump && self.rider().is_none() {
            self.stop(sim);
            self.push(sim);
            return;
        }
        if self.job.is_some() {
            if c.dash {
                self.stop(sim);
            } else {
                self.advance_action(sim);
            }
            return;
        }
        if self.panel == 2 && !self.sight.targets.contains(&self.panel_target) {
            self.close();
        }
        match c.button.as_str() {
            "flashlight" => {
                if self.inventory.held().is_some() {
                    self.tip("양손에 짐을 들고 있습니다");
                } else if self.battery == 0 {
                    self.tip("Tab에서 손전등 전지를 교체하세요");
                } else {
                    self.flash = !self.flash;
                    self.perceive(sim);
                }
                return;
            }
            "inventory" | "journal" | "map" | "settings" => {
                let panel = match c.button.as_str() {
                    "inventory" => 1,
                    "journal" => 3,
                    "map" => 4,
                    _ => 5,
                };
                let was = self.panel;
                self.close();
                if was != panel {
                    self.panel = panel;
                }
                return;
            }
            "drop" | "drink" => {
                let code = if c.button == "drop" { "drop" } else { "drink:" };
                let Some(opt) = self.choices(sim, "").into_iter().find(|x| {
                    !x.confirm
                        && if code == "drop" {
                            x.code == "drop"
                        } else {
                            x.code.starts_with(code)
                        }
                }) else {
                    self.tip("지금 할 수 있는 행동이 없습니다");
                    return;
                };
                self.begin(sim, "", opt);
                return;
            }
            _ => {}
        }
        if self.panel != 0 {
            if self.panel == 3 && matches!(c.button.as_str(), "next" | "prev") {
                let count = self.journal_pages().len();
                self.selected =
                    (self.selected + if c.button == "next" { 1 } else { count - 1 }) % count;
                return;
            }
            if self.panel > 2 {
                return;
            }
            let choices = self.menu(sim);
            if choices.is_empty() {
                if c.button == "confirm" {
                    self.close();
                }
                return;
            }
            self.selected = self.selected.min(choices.len() - 1);
            let opt = c
                .button
                .strip_prefix("slot.")
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| *n < 8);
            if let Some(row) = opt {
                let idx = self.selected / 8 * 8 + row;
                if idx < choices.len() {
                    self.selected = idx;
                } else {
                    return;
                }
            }
            match c.button.as_str() {
                "next" => {
                    self.selected = (self.selected + 1) % choices.len();
                    self.confirm = None;
                }
                "prev" => {
                    self.selected = (self.selected + choices.len() - 1) % choices.len();
                    self.confirm = None;
                }
                _ if c.button == "confirm" || opt.is_some() || c.interact => {
                    let (id, choice) = choices.into_iter().nth(self.selected).unwrap();
                    let key = format!("{id}/{}", choice.code);
                    if choice.confirm && self.confirm.as_ref() != Some(&key) {
                        self.confirm = Some(key);
                        self.tip("선택을 한 번 더 눌러 확정하세요");
                        return;
                    }
                    self.begin(sim, &id, choice);
                }
                _ => {}
            }
            return;
        }
        if c.hold {
            if self.hold == 0 {
                self.held_target = self.sight.targets.first().cloned().unwrap_or_default();
                self.held_verb = self
                    .choices(sim, &self.held_target)
                    .first()
                    .map(|v| v.code.clone())
                    .unwrap_or_default();
            }
            self.hold = self.hold.saturating_add(1);
            if !self.sight.targets.contains(&self.held_target) {
                self.held_target.clear();
            }
            if self.hold == 21 && !self.held_target.is_empty() {
                self.panel = 2;
                self.panel_target = std::mem::take(&mut self.held_target);
                // The press has become a menu. Never let the held tick count
                // leak into the next interaction after this menu commits.
                self.hold = 0;
                self.held_verb.clear();
                self.selected = 0;
            }
            return;
        }
        let released = std::mem::take(&mut self.hold);
        let pressed_verb = std::mem::take(&mut self.held_verb);
        if c.interact || c.button == "interact" || (1..21).contains(&released) {
            let id = if released != 0 {
                std::mem::take(&mut self.held_target)
            } else {
                self.sight.targets.first().cloned().unwrap_or_default()
            };
            if let Some(choice) = self
                .choices(sim, &id)
                .into_iter()
                .next()
                .filter(|c| !id.is_empty() && (released == 0 || pressed_verb == c.code))
            {
                if choice.confirm {
                    self.panel = 2;
                    self.panel_target = id.clone();
                    self.confirm = Some(format!("{id}/{}", choice.code));
                    self.tip("비용을 확인하고 확정하세요");
                } else {
                    self.begin(sim, &id, choice);
                }
            } else {
                self.tip("물체를 바라보고 더 가까이 이동하세요");
            }
        }
    }
    fn begin(&mut self, sim: &mut Simulation, id: &str, c: Choice) {
        let k = if id.is_empty() {
            ""
        } else {
            kind(sim.actor(id))
        };
        let start = pos(sim.actor(&sim.player));
        let mut end = start;
        self.close();
        if self.ticks < 30 * HZ && self.scene.smoky(start) {
            self.tip("뜨거운 바닥에서 벗어나세요");
            return;
        }
        if self.inventory.worn("I09")
            && (matches!(c.code.as_str(), "climb" | "vault")
                || (c.code == "pickup" && matches!(k, "F05" | "W04")))
        {
            self.tip("우산을 접어야 합니다");
            return;
        }
        if self.inventory.held().is_some()
            && matches!(
                c.code.as_str(),
                "climb" | "vault" | "toggle" | "roll" | "lock"
            )
        {
            self.tip("G로 짐을 먼저 내려놓으세요");
            return;
        }
        match c.code.as_str() {
            "pump" if self.pump > 0 || self.inventory.power() < self.settings.pump_cost => {
                self.tip("배수기 작동 중이거나 전지 잔량이 부족합니다");
                return;
            }
            "climb" | "vault" => {
                let Some(dest) = self.crossing_destination(sim.actor(id), start, &c.code) else {
                    self.tip("지금은 통과할 수 없습니다");
                    return;
                };
                end = dest;
            }
            _ => {}
        }
        let ticks = (((c.ticks.max(1) as f32) * if self.hunger >= 80. { 1.25 } else { 1. }).ceil()
            as u32)
            .max(1);
        let mut j = Job {
            id: id.to_string(),
            kind: k.to_string(),
            code: c.code,
            label: c.label,
            ticks,
            remaining: ticks,
            units: c.units.max(1),
            done: 0,
            noise: c.noise,
            start: start.to_array(),
            end: end.to_array(),
        };
        if self.anxiety >= 75. && ticks >= 180 {
            j.remaining += 60;
            j.ticks += 60;
        }
        self.sound(sim, start, j.noise, "action");
        self.job = Some(j);
    }
    fn crossing_destination(&self, a: &Actor, start: Vec3, code: &str) -> Option<Vec3> {
        let p = pos(a);
        let mut end = start;
        let k = kind(a);
        match code {
            "climb" if matches!(k, "A12" | "A14") => {
                let up = start.y < 3.;
                end = Vec3::new(
                    p.x + p.x.signum() * if up { -0.72 } else { 0.85 },
                    if up { 4.5 } else { 0.9 },
                    p.z,
                );
                if k == "A14" {
                    end = Vec3::new(p.x, end.y, p.z + if up { -1.2 } else { 1.2 });
                }
                if up && !self.scene.bridge(end) {
                    return None;
                }
            }
            "vault" if matches!(k, "A07" | "A09" | "A11") && start.y < 3. => {
                if k == "A07" && !self.open.contains(&a.id) {
                    return None;
                }
                let axis = if a.size[0] > a.size[2] { 2 } else { 0 };
                end[axis] = p[axis] + (p[axis] - start[axis]).signum() * (a.size[axis] / 2. + 0.58);
            }
            _ => return None,
        }
        let closest = start.clamp(
            p - Vec3::from_array(a.size) * 0.5,
            p + Vec3::from_array(a.size) * 0.5,
        );
        if start.xz().distance(closest.xz()) > 1.41
            || end.xz().abs().max_element() > self.settings.half_extent - 0.325
            || self.scene.blocked(end, 0.325, 1.8, &a.id)
        {
            return None;
        }
        Some(end)
    }
    pub(super) fn valid_saved_action(&self, sim: &Simulation, j: &Job) -> bool {
        if matches!(j.code.as_str(), "climb" | "vault") {
            if j.id.is_empty()
                || j.units != 1
                || self.inventory.held().is_some()
                || self.inventory.worn("I09")
            {
                return false;
            }
            let start = Vec3::from_array(j.start);
            let Some(end) = self.crossing_destination(sim.actor(&j.id), start, &j.code) else {
                return false;
            };
            let base = if j.code == "climb" {
                240
            } else if j.kind == "A11" {
                90
            } else {
                120
            };
            if j.ticks < base || j.ticks > base * 5 / 4 + 60 || end.to_array() != j.end {
                return false;
            }
            let t = 1. - j.remaining as f32 / j.ticks as f32;
            let mut expected = start.lerp(end, t);
            if j.code == "vault" {
                expected.y += 3.6 * t * (1. - t);
            }
            return expected.distance_squared(pos(sim.actor(&sim.player))) < 0.00001;
        }
        j.start == j.end
            && self.choices(sim, &j.id).iter().any(|c| {
                j.code == c.code
                    && j.ticks >= c.ticks
                    && j.ticks <= c.ticks.div_ceil(4) * 5 + 60
                    && j.units - j.done <= c.units
                    && j.noise == c.noise
            })
    }
    fn advance_action(&mut self, sim: &mut Simulation) {
        let Some(mut j) = self.job.take() else {
            return;
        };
        let crossing = matches!(j.code.as_str(), "climb" | "vault");
        if j.code.starts_with("read:") && !self.enough_light(sim) {
            self.tip("읽기 중단   ·   조명이나 손전등이 필요합니다");
            return;
        }
        if !crossing && !j.id.is_empty() && !self.sight.targets.contains(&j.id) {
            self.tip("작업 중단   ·   손이 닿지 않습니다");
            return;
        }
        if !self.inventory.recipe_powered(&j.code) {
            self.job = Some(j);
            return;
        }
        j.remaining = j.remaining.saturating_sub(1);
        if crossing {
            let t = 1. - j.remaining as f32 / j.ticks as f32;
            let mut p = Vec3::from_array(j.start).lerp(Vec3::from_array(j.end), t);
            if j.code == "vault" {
                p.y += 3.6 * t * (1. - t);
            }
            sim.change(&sim.player.clone(), |a| a.pos = p.to_array());
            self.perceive(sim);
        }
        if j.remaining > 0 {
            self.job = Some(j);
            return;
        }
        match self.commit(sim, &j) {
            Err(msg) => {
                self.tip(msg);
                return;
            }
            Ok(msg) => {
                self.tip(msg);
            }
        }
        j.done += 1;
        if j.done < j.units {
            j.remaining = j.ticks;
            self.job = Some(j);
        } else {
            if !j.id.is_empty() {
                sim.emit("interact", &j.id);
            }
            if j.code == "pour" {
                sim.emit("signal", "water_stored");
            }
            if matches!(j.code.as_str(), "fill" | "pour" | "repair" | "craft") {
                *self.skills.entry(j.code.clone()).or_default() += 1;
            }
        }
        self.perceive(sim);
    }
    fn commit(&mut self, sim: &mut Simulation, j: &Job) -> Result<String, String> {
        if j.code.starts_with("care.") || j.code == "journal.write" {
            return self.personal_commit(sim, j);
        }
        if j.code.starts_with("ride.") {
            return self.vehicle_commit(sim, j);
        }
        if j.code.starts_with("facility.") {
            return self.fixture_commit(sim, j);
        }
        if j.code.starts_with("device.") || matches!(j.code.as_str(), "alarm" | "radio") {
            return self.device_commit(j);
        }
        let id = &j.id;
        let p = pos(sim.actor(&sim.player));
        let mut update = false;
        let msg = match j.code.as_str() {
            "toggle" => {
                if self.locked.contains(id) {
                    return Err("잠겨 있습니다".into());
                }
                let a = sim.game.actor(id).ok_or("대상 없음")?;
                if matches!(j.kind.as_str(), "A04" | "A05" | "A06" | "A07" | "N11") {
                    let wide = if a.size[0] > a.size[2] { 0 } else { 2 };
                    let mut mid = pos(a);
                    let mut half = Vec3::from_array(a.size) * 0.5;
                    if matches!(j.kind.as_str(), "A04" | "A05") {
                        half[2 - wide] = a.size[wide] / 2.;
                        // Open away from the hand. Closing sweeps the original side.
                        let reversed = if self.open.contains(id) {
                            self.reversed.contains(id)
                        } else {
                            p[2 - wide] > a.pos[2 - wide]
                        };
                        mid[2 - wide] += if reversed {
                            -half[2 - wide]
                        } else {
                            half[2 - wide]
                        };
                    }
                    if sim.visible().any(|b| {
                        (matches!(b.kind.as_str(), "player" | "npc") || kind(b) == "V01")
                            && (pos(b) - mid)
                                .abs()
                                .cmplt(half + Vec3::from_array(b.size) * 0.499)
                                .all()
                    }) {
                        return Err("지금은 통과할 수 없습니다".into());
                    }
                    if !self.open.contains(id) {
                        if p[2 - wide] > a.pos[2 - wide] {
                            self.reversed.insert(id.clone());
                        } else {
                            self.reversed.remove(id);
                        }
                    }
                }
                update = true;
                if self.open.remove(id) {
                    "닫았습니다"
                } else {
                    self.open.insert(id.clone());
                    "열었습니다"
                }
            }
            "check_key" => {
                if !self.inventory.record_lock(id) {
                    return Err("맞는 열쇠를 소지하고 있지 않습니다".into());
                }
                return Ok(self.inventory.lock_hint(id));
            }
            "lock" => {
                if j.kind == "A05" {
                    self.inventory.record_lock(id);
                    if !self.inventory.key_fits(id) {
                        return Err("맞는 열쇠를 소지하고 있지 않습니다".into());
                    }
                }
                if self.locked.remove(id) {
                    "잠금을 풀었습니다"
                } else {
                    self.locked.insert(id.clone());
                    "잠갔습니다"
                }
            }
            "sweep" => {
                if !self.inventory.has("K15") {
                    return Err("청소 세트가 필요합니다".into());
                }
                self.cleared.insert(id.clone());
                "파편을 치웠습니다"
            }
            "vault" | "climb" => {
                if j.kind == "A09" && !self.cleared.contains(id) {
                    sim.state.health -= 5;
                }
                "건넜습니다"
            }
            "lamp" => {
                if !self.lamp && !self.powered() && self.paid == 0 {
                    if !self.inventory.spend(1) {
                        return Err("전지 잔량 부족".into());
                    }
                    self.paid = 600;
                }
                self.lamp = !self.lamp;
                if self.lamp {
                    "거점등 켜짐"
                } else {
                    "거점등 꺼짐"
                }
            }
            "pump" => {
                if self.pump > 0 || !self.inventory.spend(self.settings.pump_cost) {
                    return Err("전지가 부족합니다".into());
                }
                self.pump = 90 * HZ;
                self.gate(sim);
                sim.emit("signal", "pump_started");
                "배수 시작   ·   90분간 낮은 길을 건널 수 있습니다"
            }
            "schedule" => {
                self.schedule = true;
                self.notes.insert("육교에는 양손 짐 없이 올라가세요".into());
                return Ok(format!(
                    "식수 {:.1} L   ·   {}",
                    self.settings.objective_ml as f32 / 1000.,
                    self.tide_table()
                ));
            }
            "send" => {
                if !self.inventory.supplied() {
                    return Err("전력이 필요합니다".into());
                }
                self.broadcast = true;
                "급수 기록을 송신했습니다"
            }
            "sleep" | "nap" => {
                if j.kind == "F11" {
                    self.inventory.dampen_sheet(id, self.wet);
                    self.bed = Some(id.clone());
                } else {
                    self.bed = None;
                }
                self.asleep = if j.code == "nap" {
                    self.minute() + 120
                } else {
                    self.minute() + 1440 - (self.time() + 1080) % 1440
                };
                "수면 중   ·   Esc 기상"
            }
            "sit" => {
                self.stamina = (self.stamina + 8.).min(100.);
                "잠시 쉬었습니다"
            }
            "roll" => {
                let a = sim.actor(id);
                let next = pos(a) + flat(dir(sim.state.yaw)) * 0.65;
                if self.scene.blocked(next, a.size[0] * 0.5, a.size[1], id) {
                    return Err("진행 방향이 막혀 있습니다".into());
                }
                sim.change(id, |a| a.pos = next.to_array());
                update = true;
                "옮겼습니다"
            }
            "net" => {
                let at = pos(sim.actor(id));
                let Some(thing) = sim
                    .visible()
                    .find(|a| {
                        kind(a) == "W04"
                            && self.inventory.available(&a.id)
                            && !self.moored(&a.id)
                            && self.has_geometry(a, &self.sight.cone)
                            && pos(a).distance(at) < 1.6
                    })
                    .map(|a| a.id.clone())
                else {
                    return Err("걸린 짐이 없습니다".into());
                };
                let landing = [Vec3::Z, Vec3::X, -Vec3::Z, -Vec3::X]
                    .into_iter()
                    .map(|d| p + d * 0.65)
                    .find(|v| {
                        v.xz().abs().max_element() <= self.settings.half_extent - 0.3
                            && !self.scene.blocked(*v, 0.26, 1.8, &thing)
                            && !self.scene.low(*v)
                    })
                    .ok_or("짐을 놓을 공간이 없습니다")?;
                self.adrift.remove(&thing);
                sim.change(&thing, |a| {
                    a.pos[0] = landing.x;
                    a.pos[2] = landing.z;
                });
                "통을 건져 옆에 놓았습니다"
            }
            "side" => "반대편에서 안쪽을 살펴볼 수 있습니다",
            "tied" => "고정점에서 먼저 밧줄을 풀어 주세요",
            "look" => return Ok(format!("{}   ·   {}", hud::name(&j.kind), id)),
            _ => {
                let before = self.inventory.held().is_some();
                if !id.is_empty() && !self.choices(sim, id).iter().any(|c| c.code == j.code) {
                    return Err("작업 조건이 바뀌었습니다".into());
                }
                let result = self
                    .inventory
                    .apply_with_wet(id, &j.kind, &j.code, self.wet)?;
                self.thirst = (self.thirst + result.thirst).clamp(0., 100.);
                self.hunger = (self.hunger + result.hunger).clamp(0., 100.);
                if result.hunger < 0. {
                    self.boredom = (self.boredom - 4.).max(0.);
                }
                if j.code.starts_with("read:") {
                    self.notes.insert(result.text.clone());
                    self.boredom = (self.boredom - 8.).max(0.);
                }
                self.wet = (self.wet + result.wet).clamp(0., 100.);
                sim.state.health = (sim.state.health + result.health).clamp(0, 100);
                if let Some(item) = result.dropped {
                    let mut at = p + flat(dir(sim.state.yaw)) * 0.7;
                    if self.scene.blocked(at, 0.2, 1.8, "") {
                        at = p;
                    }
                    sim.change(&item, |a| {
                        a.pos = [at.x, at.y - 0.9 + a.size[1] * 0.5, at.z]
                    });
                    self.rebuild(sim);
                }
                if j.code == "pickup" {
                    self.adrift.remove(id);
                }
                if j.code.starts_with("read:") || j.kind == "I12" {
                    self.rebuild(sim);
                }
                if self.inventory.held().is_some() {
                    self.flash = false;
                }
                if before != self.inventory.held().is_some() {
                    self.rebuild(sim);
                }
                return Ok(result.text);
            }
        };
        if update {
            self.rebuild(sim);
        }
        Ok(msg.into())
    }

    pub(super) fn drift(&mut self, sim: &mut Simulation) {
        for idx in &self.scene.dynamic {
            let a = &sim.game.actors[*idx];
            if kind(a) != "W04" || !self.inventory.available(&a.id) || self.moored(&a.id) {
                continue;
            }
            let id = a.id.clone();
            let mut p = pos(sim.actor(&id));
            if self.depth() > 0.45 && self.scene.low(p) {
                self.adrift.insert(id.clone());
                if p.x.abs() > 0.01 {
                    p.x -= p.x.signum() * p.x.abs().min(1.);
                }
            }
            if !self.adrift.contains(&id) {
                continue;
            }
            if self.depth() <= 0.1 {
                p.x = 0.;
                p.z = 24.;
            }
            if p.x.abs() < 0.01 && p.z >= -10. && p.z < 24. {
                p.z = if self.depth() <= 0.1 {
                    24.
                } else {
                    (p.z + 1.).min(24.)
                };
            }
            if p.z >= 24. {
                self.adrift.remove(&id);
            }
            sim.change(&id, |v| v.pos = p.to_array());
        }
    }
}
