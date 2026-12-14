//! Personal state must never reveal the origin of unseen threats.
use super::*;

const LIMBS: [&str; 3] = ["팔", "다리", "몸통"];

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Condition {
    // Minutes of rest remaining, independent of the infection meter.
    rest: [u16; 3],
    next: u8,
    last_diary: Option<u32>,
}

impl Condition {
    pub(super) fn invalid(&self, minute: u32) -> bool {
        self.next >= 3
            || self.rest.into_iter().any(|r| r > 180)
            || self.last_diary.is_some_and(|m| m > minute)
    }
    pub(super) fn injury(&mut self) {
        let slot = self.next as usize;
        self.rest[slot] = 180;
        self.next = (self.next + 1) % 3;
    }
    pub(super) fn mobility(&self) -> f32 {
        if self.rest[1] > 0 { 0.75 } else { 1. }
    }
    pub(super) fn carry_drain(&self) -> f32 {
        if self.rest[0] > 0 { 2. } else { 1. }
    }
    pub(super) fn recovery(&self) -> f32 {
        if self.rest[2] > 0 { 0.5 } else { 1. }
    }
    pub(super) fn status(&self) -> Option<String> {
        let symptoms = ["팔 · 운반 소모 2배", "다리 · 속도 75%", "몸통 · 회복 절반"];
        let labels: Vec<_> = symptoms
            .into_iter()
            .zip(self.rest)
            .filter_map(|(name, mins)| (mins > 0).then(|| format!("{name}   휴식 {mins}분")))
            .collect();
        (!labels.is_empty()).then(|| labels.join("\n"))
    }
}

impl State {
    pub(super) fn personal_choices(&self, out: &mut Vec<Choice>) {
        if self.settings.days == 1 {
            return;
        }
        for c in out.clone() {
            if c.code.starts_with("heal:") {
                for (i, part) in LIMBS.iter().enumerate() {
                    if self.condition.rest[i] > 0 {
                        out.push(Choice {
                            code: format!("care.{i}/{}", c.code),
                            label: format!("{part} 처치   ·   생명 +20"),
                            ..c.clone()
                        });
                    }
                }
            }
        }
        out.push(actions::action(
            "journal.write",
            "일지 쓰기   ·   마음 가라앉히기",
            3 * HZ,
            0,
            false,
        ));
    }

    pub(super) fn personal_commit(
        &mut self,
        sim: &mut Simulation,
        j: &Job,
    ) -> Result<String, String> {
        if j.code == "journal.write" {
            let now = self.minute();
            if self.condition.last_diary.is_some_and(|m| now < m + 60) {
                return Err("다음 일지는 한 시간 뒤에 쓸 수 있습니다".into());
            }
            self.condition.last_diary = Some(now);
            self.anxiety = (self.anxiety - 15.).max(0.);
            self.boredom = (self.boredom - 10.).max(0.);
            return Ok("일지를 썼습니다   ·   불안과 무료함 감소".into());
        }
        let (slot, code) = j
            .code
            .strip_prefix("care.")
            .and_then(|s| s.split_once('/'))
            .ok_or("기록 오류")?;
        let i: usize = slot.parse().map_err(|_| "선택할 수 없는 부위입니다")?;
        if !code.starts_with("heal:") || i >= 3 || self.condition.rest[i] == 0 {
            return Err("처치할 장해가 없습니다".into());
        }
        let result = self.inventory.apply_with_wet("", "", code, self.wet)?;
        self.condition.rest[i] = 0;
        sim.state.health = (sim.state.health + result.health).clamp(0, 100);
        Ok(format!(
            "{} 장해 해소   ·   감염 수치는 유지됩니다",
            LIMBS[i]
        ))
    }

    pub(super) fn rest_and_stress(&mut self, sim: &Simulation) {
        if self.settings.days == 1 {
            return;
        }
        let asleep = self.asleep > 0;
        if asleep || (!self.walking && self.job.is_none()) {
            for rest in &mut self.condition.rest {
                *rest = rest.saturating_sub(if asleep { 2 } else { 1 });
            }
        }
        let seen = !asleep
            && self.agents.iter().any(|b| {
                if sim.state.hidden.contains(&b.id)
                    || !matches!(kind(sim.actor(&b.id)), "L01" | "L02" | "L03")
                {
                    return false;
                }
                let p = pos(sim.actor(&b.id));
                self.sight.cone.eye.distance_squared(p) <= 100.
                    && self.has_geometry(sim.actor(&b.id), &self.sight.cone)
            });
        self.anxiety = (self.anxiety
            + if seen {
                4.
            } else if asleep {
                -1.
            } else {
                -0.5
            })
        .clamp(0., 100.);
        self.boredom = (self.boredom
            + if asleep {
                -0.2
            } else if self.walking || seen {
                -0.1
            } else {
                0.05
            })
        .clamp(0., 100.);
        self.inventory.set_bored(self.boredom >= 80.);
    }

    pub(super) fn incident(&mut self) {
        if self.asleep > 0 {
            self.anxiety = (self.anxiety + 20.).min(100.);
        }
        if self.settings.days != 1 {
            self.condition.injury();
            self.infection = (self.infection + 4.).min(100.);
        }
    }
}
