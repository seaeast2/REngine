//! Persistent equipment ownership. Device slots and the key ring are not world actors.
use super::*;

pub(super) const RING: &str = "@keyring";
pub(super) const STARTER: &str = "@starter_cell";
const DEVICE_PREFIX: &str = "@cell.";
const CAPACITY: u32 = 180 * 60;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Gear {
    // Only successful comparisons appear here. Definitions stay separate
    // from the knowledge shown on a key's label.
    known: BTreeMap<String, (String, u32)>,
    cells: BTreeMap<String, String>,
    radios: std::collections::BTreeSet<String>,
    keys: BTreeMap<String, String>,
    locks: BTreeMap<String, String>,
}

pub(super) fn device_slot(id: &str) -> bool {
    id.starts_with(DEVICE_PREFIX)
}

impl Record {
    pub(super) fn remaining(&self) -> u32 {
        self.cell_ticks
            .unwrap_or_else(|| self.charge.saturating_mul(60))
    }
    fn set_remaining(&mut self, ticks: u32) {
        self.cell_ticks = Some(ticks);
        self.charge = ticks.div_ceil(60);
    }
}

impl Inventory {
    pub(super) fn reset_lock_definitions(&mut self, actors: &[Actor]) {
        self.gear.keys.clear();
        self.gear.locks.clear();
        self.gear.radios.clear();
        for a in actors {
            let target = match a.tags.first().map(String::as_str) {
                Some("A05" | "F04") => &mut self.gear.locks,
                Some("I02") => &mut self.gear.keys,
                Some("E05") => {
                    self.gear.radios.insert(a.id.clone());
                    continue;
                }
                _ => continue,
            };
            let group = a
                .tags
                .iter()
                .find_map(|t| t.strip_prefix("key:"))
                .filter(|s| !s.is_empty())
                .unwrap_or("관리실");
            target.insert(a.id.clone(), group.to_owned());
        }
    }

    pub(super) fn matches_lock(&self, lock: &str, key: &str) -> bool {
        matches!((self.gear.locks.get(lock),self.gear.keys.get(key)),(Some(group),Some(code)) if group==code)
    }

    fn matching_key(&self, lock: &str) -> Option<&str> {
        self.gear
            .keys
            .keys()
            .find(|key| self.matches_lock(lock, key) && self.carried(key))
            .map(String::as_str)
    }

    pub fn key_fits(&self, id: &str) -> bool {
        self.matching_key(id).is_some()
    }

    /// Called only at the actual door or locker, never during world discovery.
    pub fn record_lock(&mut self, id: &str) -> bool {
        let Some(key) = self.matching_key(id).map(str::to_owned) else {
            return false;
        };
        self.number_key(&key);
        let index = self.gear.known.len() as u32 + 1;
        self.gear.known.entry(id.into()).or_insert((key, index));
        true
    }

    pub(super) fn number_key(&mut self, key: &str) {
        if self.records[key].kind != "I02" || self.records[key].progress != 0 {
            return;
        }
        let next = self
            .records
            .values()
            .filter(|r| r.kind == "I02")
            .map(|r| r.progress)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.record_mut(key).progress = next;
    }

    fn lock_name(&self, id: &str, index: u32) -> String {
        let noun = if self.records.get(id).is_some_and(|r| r.kind == "F04") {
            "사물함"
        } else {
            "출입문"
        };
        format!("{noun} {index}")
    }

    fn key_name(&self, key: &str) -> String {
        let r = &self.records[key];
        let mut label = "열쇠".to_owned();
        if r.progress > 0 {
            label.push_str(&format!(" {}", r.progress));
        }
        if let Some(alias) = ["빨강", "파랑", "노랑", "초록"].get(r.charge.wrapping_sub(1) as usize)
        {
            label.push_str(&format!(" · {alias} 이름표"));
        }
        label
    }

    pub fn lock_hint(&self, id: &str) -> String {
        match self.gear.known.get(id) {
            Some((key, index)) => {
                let status = if self.carried(key) {
                    "소지 중"
                } else if self.key_fits(id) {
                    "같은 규격 소지"
                } else {
                    "현재 없음"
                };
                format!(
                    "{} · {} · {status}",
                    self.lock_name(id, *index),
                    self.key_name(key)
                )
            }
            None => "열쇠 대조 전".into(),
        }
    }

    pub(super) fn key_description(&self, key: &str) -> String {
        let mut text = self.key_name(key);
        if matches!(&self.records[key].owner,Owner::Inside(p) if p==RING) {
            text.push_str(" · 열쇠고리");
        }
        for (id, (known_key, index)) in &self.gear.known {
            if known_key == key {
                text.push_str(&format!(" · {}", self.lock_name(id, *index)));
            }
        }
        text
    }

    pub(super) fn cell_attached_to(&self, id: &str) -> bool {
        self.gear
            .cells
            .keys()
            .any(|device| device.strip_prefix("radio:") == Some(id))
    }

    fn slot(&self, device: &str) -> Option<String> {
        (matches!(device, "flashlight" | "radio")
            || device
                .strip_prefix("radio:")
                .is_some_and(|id| self.gear.radios.contains(id)))
        .then(|| format!("{DEVICE_PREFIX}{device}"))
    }

    #[cfg(test)]
    pub fn cell_installed(&self, device: &str) -> bool {
        self.cell_ticks(device).is_some()
    }

    pub fn cell_ticks(&self, device: &str) -> Option<u32> {
        let id = self.gear.cells.get(device)?;
        self.records.get(id).map(Record::remaining)
    }

    /// The host decrements a clock in ticks. Reject backwards transfers
    /// instead of rounding up to a whole minute at each swap.
    pub fn set_cell_ticks(&mut self, device: &str, ticks: u32) -> bool {
        let Some(key) = self.gear.cells.get(device) else {
            return false;
        };
        let Some(cell) = self.records.get_mut(key) else {
            return false;
        };
        if ticks > cell.remaining() || ticks > CAPACITY {
            return false;
        }
        cell.set_remaining(ticks);
        true
    }

    /// First session or legacy save. A removed, stored or spent starter cell
    /// still exists in the ledger and must never be granted a second time.
    pub fn restore_cell(&mut self, device: &str, ticks: u32) {
        if device != "flashlight"
            || self.records.contains_key(STARTER)
            || self.gear.cells.contains_key(device)
        {
            return;
        }
        let Some(parent) = self.slot(device) else {
            return;
        };
        let mut cell = Record::new("I04", Owner::Inside(parent), true);
        cell.set_remaining(ticks.min(CAPACITY));
        self.records.insert(STARTER.into(), cell);
        self.gear.cells.insert(device.into(), STARTER.into());
    }

    pub fn insert_cell(&mut self, device: &str) -> Result<u32, String> {
        let parent = self.slot(device).ok_or("호환되지 않는 기기입니다")?;
        if self.gear.cells.contains_key(device) {
            return Err("장착된 전지를 먼저 꺼내세요".into());
        }
        let (id, ticks) = self
            .records
            .iter()
            .filter(|(key, r)| r.kind == "I04" && r.remaining() > 0 && self.carried(key))
            .map(|(key, r)| (key.clone(), r.remaining()))
            .max_by_key(|(_, ticks)| *ticks)
            .ok_or("잔량이 있는 소형 전지가 필요합니다")?;
        self.record_mut(&id).owner = Owner::Inside(parent);
        self.gear.cells.insert(device.into(), id);
        Ok(ticks)
    }

    pub fn eject_cell(&mut self, device: &str, ticks: u32) -> Effect {
        let Some(key) = self.gear.cells.get(device).cloned() else {
            return Err("장착된 전지가 없습니다".into());
        };
        let (mass, volume) = self.load();
        if volume + self.records[&key].volume() > self.volume_limit()
            || (!self.in_load(&key, false) && mass + self.records[&key].mass() > self.limit())
        {
            return Err("소형 전지를 넣을 공간이 없습니다".into());
        }
        if !self.set_cell_ticks(device, ticks) {
            return Err("전지 잔량이 일치하지 않습니다".into());
        }
        self.gear.cells.remove(device);
        self.record_mut(&key).owner = Owner::Pack;
        Ok(())
    }

    pub(super) fn validate_gear(&self, original: &Self) -> Effect {
        if self.gear.radios != original.gear.radios
            || self.gear.keys != original.gear.keys
            || self.gear.locks != original.gear.locks
            || self.gear.known.iter().any(|(lock, (key, n))| {
                !self.matches_lock(lock, key) || *n == 0 || *n as usize > self.gear.known.len()
            })
        {
            return Err("열쇠 연결 정보 오류".into());
        }
        for (device, key) in &self.gear.cells {
            let owner = self.slot(device).ok_or("알 수 없는 전지 장치")?;
            if !self
                .records
                .get(key)
                .is_some_and(|r| r.kind == "I04" && r.owner == Owner::Inside(owner))
            {
                return Err("전지 소유권 오류".into());
            }
        }
        for (id, r) in &self.records {
            if r.kind == "I02" && (r.charge > 4 || r.progress as usize > self.gear.keys.len()) {
                return Err("열쇠 번호 오류".into());
            }
            if id == STARTER && (r.kind != "I04" || !r.portable)
                || r.cell_ticks.is_some()
                    && (r.kind != "I04"
                        || r.remaining() > CAPACITY
                        || r.charge != r.remaining().div_ceil(60))
            {
                return Err("전지 잔량 오류".into());
            }
            if let Owner::Inside(parent) = &r.owner {
                if let Some(device) = parent.strip_prefix(DEVICE_PREFIX) {
                    if self.gear.cells.get(device) != Some(id) {
                        return Err("전지 중복 장착 오류".into());
                    }
                }
            }
        }
        Ok(())
    }
}
