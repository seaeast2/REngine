//! Job-specific information is advisory. It never unlocks or discounts an action.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Duty {
    Visitor,
    Porter,
    Engineer,
    Cook,
}

impl Duty {
    pub(super) fn from_name(name: &str) -> Self {
        match name {
            "porter" | "항만 인부" => Self::Porter,
            "engineer" | "시설 당직자" => Self::Engineer,
            "cook" | "급식 담당자" => Self::Cook,
            _ => Self::Visitor,
        }
    }
}

// The same emergency circuit policy is used by the live simulation and the
// forecast. A fully charged cell no longer competes for a refrigerator slot.
pub(super) fn allocate(
    power: bool,
    grid: bool,
    priority: bool,
    charging: bool,
    cold: bool,
) -> (bool, bool) {
    (
        power && (grid || !priority || !charging),
        power && (grid || priority || !cold),
    )
}

impl Inventory {
    pub fn restore_duty(&mut self, profession: &str) -> Effect {
        let role = Duty::from_name(profession);
        if self.duty.is_some_and(|saved| saved != role) || self.porter != (role == Duty::Porter) {
            return Err("선택한 직무와 저장한 물품 정보가 일치하지 않습니다".into());
        }
        self.duty = Some(role);
        Ok(())
    }

    pub(super) fn charge_demand(&self, r: &Record) -> u32 {
        if r.kind == "E01"
            && r.charge < 90
            && matches!(&r.owner,Owner::Inside(id) if self.records.get(id).is_some_and(|p|p.kind=="E10" && p.active))
        {
            90 - r.charge
        } else {
            0
        }
    }

    /// Conservative duration of the current source, assuming weather and
    /// switches remain unchanged. Active generators burn concurrently.
    fn backup_minutes(&self) -> u32 {
        let now = (self.elapsed % 1440) as u32;
        self.records
            .values()
            .filter(|r| r.active && r.wear < 100)
            .map(|r| match r.kind.as_str() {
                "E09" if r.charge > 0 => {
                    // Wear increases when remaining fuel crosses a whole hour.
                    let wear_limit = 1 + (r.charge - 1) % 60 + u32::from(99 - r.wear) * 60;
                    r.charge.min(wear_limit)
                }
                "E14" if !self.rain && (360..1080).contains(&now) => {
                    let wear_limit = 120 - now % 120 + u32::from(99 - r.wear) * 120;
                    (1080 - now).min(wear_limit)
                }
                _ => 0,
            })
            .max()
            .unwrap_or(0)
    }

    pub fn load_forecast(&self) -> Option<String> {
        if self.duty != Some(Duty::Engineer) {
            return None;
        }
        let mut priority = false;
        let mut cold = false;
        let mut remaining = 0;
        for r in self.records.values() {
            match r.kind.as_str() {
                "E08" => priority |= r.active,
                "K03" | "K04" => cold |= !r.open,
                "E01" => remaining = remaining.max(self.charge_demand(r)),
                _ => (),
            }
        }
        let reserve = self.backup_minutes();
        let charging = remaining > 0;
        let (cooled, plugged) = allocate(self.supplied(), self.grid, priority, charging, cold);
        let source = if self.grid {
            "계통"
        } else if reserve > 0 {
            "비상"
        } else {
            "정전"
        };
        let loads = match (cold, charging) {
            (true, true) if cooled && plugged => format!("냉장 · 충전 {remaining}분"),
            (true, true) if cooled => "냉장 우선 · 충전 대기".to_owned(),
            (true, true) if plugged => format!("충전 {remaining}분 · 냉장 대기"),
            (true, true) => "냉장·충전 중단".to_owned(),
            (true, false) if cooled => "냉장 중".to_owned(),
            (true, false) => "냉장 중단".to_owned(),
            (false, true) if plugged => format!("충전 {remaining}분"),
            (false, true) => "충전 중단".to_owned(),
            (false, false) => "냉장·충전 미사용".to_owned(),
        };
        let warning = if !self.grid && plugged && remaining > reserve {
            " · 완충 불가"
        } else {
            ""
        };
        Some(format!(
            "{source} · {loads} · 비상 전력 약 {reserve}분{warning}"
        ))
    }

    pub(super) fn food_detail(&self, r: &Record) -> Option<String> {
        if self.duty != Some(Duty::Cook) || !r.food() {
            return None;
        }
        if r.spoiled() {
            return Some("소비기한 지남".into());
        }
        let left = r.life().saturating_sub(r.age);
        let grade = if left <= r.life() / 4 {
            "먼저 사용"
        } else if left <= r.life() / 2 {
            "양호"
        } else {
            "신선"
        };
        // Stored age is already adjusted for refrigeration, drying and heat.
        // This estimate assumes room temperature from this instant onwards.
        let minutes = left.div_ceil(1200);
        Some(format!(
            "{grade} · 실온 {}시간 {}분",
            minutes / 60,
            minutes % 60
        ))
    }

    pub fn food_report(&self) -> Option<String> {
        if self.duty != Some(Duty::Cook) {
            return None;
        }
        let (mut sound, mut urgent, mut spoiled) = (0, 0, 0);
        for (id, r) in &self.records {
            if !r.food() || !self.carried(id) {
                continue;
            }
            if r.spoiled() {
                spoiled += 1;
            } else if r.life() - r.age <= r.life() / 4 {
                urgent += 1;
            } else {
                sound += 1;
            }
        }
        Some(format!(
            "휴대 식품 · 양호 {sound} · 임박 {urgent} · 상함 {spoiled}"
        ))
    }
}
