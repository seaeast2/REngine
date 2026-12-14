use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Plot {
    pub growing: bool,
    pub minutes: u32,
    pub moisture: u8,
    pub salt: u8,
    pub nutrients: u8,
}

impl Plot {
    pub fn new(growing: bool) -> Self {
        Self {
            growing,
            minutes: 0,
            moisture: 50,
            salt: 0,
            nutrients: 0,
        }
    }
    pub fn stage(&self) -> &str {
        if !self.growing {
            "빈 밭"
        } else {
            match self.minutes {
                0..=359 => "새싹",
                360..=719 => "성장",
                720..=2879 => "성숙",
                _ => "쇠퇴",
            }
        }
    }
}

impl Inventory {
    pub fn configure(&mut self, start_minute: u32, profession: &str) {
        self.elapsed = start_minute as u64;
        self.duty = Some(duty::Duty::from_name(profession));
        self.porter = false;
        let skill = match profession {
            "porter" | "항만 인부" => {
                self.porter = true;
                "운반"
            }
            "engineer" | "시설 당직자" => "설비",
            "cook" | "급식 담당자" => "조리",
            _ => return,
        };
        self.skills.insert(skill.into(), 5);
    }

    pub fn weather(&mut self, rain: bool) {
        self.rain = rain
    }
    pub fn noise(&mut self, level: u8) {
        if level >= 3 {
            self.quiet = 20
        }
    }

    pub fn supplied(&self) -> bool {
        self.grid
            || self.records.values().any(|r| {
                r.active
                    && match r.kind.as_str() {
                        "E09" => r.charge > 0,
                        "E14" => {
                            !self.rain
                                && (360..1080).contains(&(self.elapsed % 1440))
                                && r.wear < 100
                        }
                        _ => false,
                    }
            })
    }

    pub fn advance(&mut self, minutes: u32, powered: bool) {
        self.grid = powered;
        for _ in 0..minutes {
            self.elapsed = self.elapsed.saturating_add(1);
            self.quiet = self.quiet.saturating_sub(1);
            let power = self.supplied();
            self.play_minute(power);
            let daylight = (360..1080).contains(&(self.elapsed % 1440));
            let mut charging_priority = false;
            let mut connected = false;
            let mut refrigeration = false;
            for r in self.records.values_mut() {
                match r.kind.as_str() {
                    "E08" => charging_priority |= r.active,
                    "E09" if r.active => {
                        r.charge = r.charge.saturating_sub(1);
                        if r.charge.is_multiple_of(60) {
                            r.wear = (r.wear + 1).min(100);
                        }
                        if r.wear == 100 {
                            r.active = false;
                        }
                        if r.charge == 0 {
                            r.active = false
                        }
                    }
                    "E14" if r.active && daylight && self.elapsed.is_multiple_of(120) => {
                        r.wear = (r.wear + 1).min(100)
                    }
                    "W12" if r.open && self.rain => r.liquid.raw = (r.liquid.raw + 25).min(8000),
                    "W16" => r.liquid.salt = (r.liquid.salt + 100).min(10000),
                    "W14" => connected |= r.open,
                    "N09" if self.elapsed.is_multiple_of(360) => r.charge = (r.charge + 1).min(4),
                    "K10" | "K11" if r.active && power && !r.open => {
                        r.progress = r.progress.saturating_sub(1);
                        if r.progress == 0 {
                            r.wear = (r.wear + 1).min(100);
                            r.active = false
                        }
                    }
                    "C12" | "K16" | "C09" | "L07" | "N02" | "N04" | "N14" => {
                        r.progress = r.progress.saturating_sub(1)
                    }
                    "K07" if !power => r.active = false,
                    "K07" if r.active => {
                        r.progress = r.progress.saturating_add(1);
                        if r.progress.is_multiple_of(30) {
                            r.wear = (r.wear + 1).min(100);
                        }
                        if r.wear == 100 || r.progress > 60 {
                            r.active = false;
                        }
                    }
                    "F11" if self.elapsed.is_multiple_of(10) => r.wet = r.wet.saturating_sub(1),
                    "K03" | "K04" if !r.open => refrigeration = true,
                    _ => (),
                }
            }
            if connected {
                self.feed_sinks()
            }
            self.grow(daylight);
            if self.elapsed.is_multiple_of(720) {
                self.livestock()
            }
            // The emergency circuit supports a single high draw load. A full
            // battery releases the charger slot even before the player unplugs it.
            let charging = self.records.values().any(|r| self.charge_demand(r) > 0);
            let (cooling, charging_enabled) =
                duty::allocate(power, self.grid, charging_priority, charging, refrigeration);
            for r in self.records.values_mut() {
                if matches!(r.kind.as_str(), "K03" | "K04") {
                    r.thaw = if !cooling || r.open {
                        (r.thaw + 1).min(60)
                    } else {
                        r.thaw.saturating_sub(1)
                    };
                }
            }
            let mut pending = vec![];
            for (key, item) in &self.records {
                if item.owner == Owner::Used || !(item.food() || item.wet > 0 || item.kind == "E01")
                {
                    continue;
                }
                let mut parent = &item.owner;
                let mut factor = 1200;
                let mut dry = 0;
                let mut freeze = false;
                let mut charge = false;
                let mut rack = false;
                // Reject bad authoring references at validation time. This bound
                // also keeps direct simulation of a draft with a cycle finite.
                for _ in 0..self.records.len() {
                    let Owner::Inside(id) = parent else { break };
                    let Some(container) = self.records.get(id) else {
                        break;
                    };
                    let thaw = u64::from(container.thaw);
                    match container.kind.as_str() {
                        "K03" => factor = 300 + 15 * thaw,
                        "K04" => {
                            factor = 60 + 19 * thaw;
                            freeze = thaw < 30;
                        }
                        "K07" if container.active => {
                            factor = if container.progress >= 60 {
                                1200 * 10080
                            } else {
                                2400
                            }
                        }
                        "K08" if !self.rain => {
                            dry = 1;
                            rack = true;
                        }
                        "K11" if power && !container.open && container.active => dry = 5,
                        "E10" if charging_enabled && container.active => charge = true,
                        _ => (),
                    }
                    parent = &container.owner;
                }
                pending.push((key.clone(), factor, freeze, dry, charge, rack));
            }
            for (key, factor, freeze, dry, charge, rack) in pending {
                let item = self.record_mut(&key);
                if item.food() {
                    item.age = item.age.saturating_add(factor);
                    item.thaw = if freeze {
                        item.thaw.saturating_sub(1)
                    } else {
                        (item.thaw + 1).min(60)
                    };
                    if rack && matches!(item.kind.as_str(), "K02" | "fish") && !item.spoiled() {
                        item.progress = item.progress.saturating_add(1).min(180);
                    }
                }
                item.wet = item.wet.saturating_sub(dry);
                if charge {
                    item.charge = (item.charge + 1).min(90);
                }
            }
            self.finish_heating();
        }
    }

    fn feed_sinks(&mut self) {
        let source = self
            .records
            .iter()
            .find(|(_, r)| r.kind == "W12" && r.liquid.raw > 0)
            .map(|(id, _)| id.clone());
        let dest = self
            .records
            .iter()
            .find(|(_, r)| r.kind == "W05" && r.liquid.raw < 2000)
            .map(|(id, _)| id.clone());
        if let (Some(from), Some(to)) = (source, dest) {
            let n = 100.min(self.water(&from)).min(2000 - self.water(&to));
            self.record_mut(&from).liquid.raw -= n;
            self.record_mut(&to).liquid.raw += n;
        }
    }
}
