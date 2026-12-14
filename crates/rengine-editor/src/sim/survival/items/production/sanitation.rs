use super::*;

impl Inventory {
    pub fn hygiene(&self) -> u8 {
        100u8.saturating_sub(self.production.grime)
    }

    /// Soil only the survivor's current floor. Emptying the waste tank does
    /// not remove a spill already on the floor beside it.
    pub fn exposure(&mut self, position: [f32; 3], muddy: bool) {
        let spill = self.production.spills.iter().any(|(id, n)| {
            let radius = 1. + (*n / 250).min(4) as f32 * 0.25;
            self.production.links.near(id, position, radius)
        });
        let extra = if spill {
            15
        } else if muddy {
            5
        } else {
            0
        };
        self.production.grime = self.production.grime.saturating_add(extra).min(100);
    }

    pub(super) fn sanitation_options(&self, id: &str, out: &mut Vec<Choice>) {
        let r = &self.records[id];
        if r.kind == "K13" {
            out.push(action(
                "shower",
                format!("씻기 250mL · 청결 {}%", self.hygiene()),
                240,
                2,
            ));
            return;
        }
        let mut flush = action(
            "flush",
            format!("물 내리기 250mL · 오수 {}/1000mL", r.charge),
            120,
            2,
        );
        if r.charge >= 1000 {
            flush.label = "오수 넘침 경고 · 물 내리기 250mL".into();
            flush.confirm = true;
        }
        out.push(flush);
        if r.charge > 0 {
            out.push(action(
                "empty_waste",
                format!("오수통 {}mL 비우기", r.charge),
                120,
                2,
            ));
        }
        if let Some(n) = self.production.spills.get(id) {
            out.push(action(
                "scrub",
                format!("바닥 오수 {n}mL 청소 · 청소 세트와 물 250mL"),
                120,
                2,
            ));
        }
    }

    pub(super) fn sanitation_action(&mut self, id: &str, verb: &str, out: &mut Outcome) -> Effect {
        match verb {
            "shower" | "shower_long" => {
                // shower_long re-enters once per completed 250 mL. If the next
                // unit is cancelled or runs dry, earlier units stay committed.
                self.consume_water(250, false)?;
                self.production.grime = self.production.grime.saturating_sub(25);
                out.wet = 10.;
                out.text = format!("물 250mL 사용 · 청결 {}%", self.hygiene());
            }
            "flush" => {
                self.consume_water(250, false)?;
                if self.records[id].charge < 1000 {
                    self.record_mut(id).charge += 250;
                    out.text = format!("오수통 {}/1000mL", self.records[id].charge);
                } else {
                    let spilled = self.production.spills.entry(id.into()).or_default();
                    *spilled = spilled.checked_add(250).ok_or("주변부터 청소하세요")?;
                    out.text = format!("바닥 오수 {spilled}mL · 오수통을 비우고 바닥을 청소하세요");
                }
            }
            "empty_waste" => self.record_mut(id).charge = 0,
            "scrub" => {
                if !self.has("K15") {
                    return Err("청소 세트가 필요합니다".into());
                }
                self.consume_water(250, false)?;
                self.production.spills.remove(id);
            }
            _ => return Err("알 수 없는 위생 작업입니다".into()),
        }
        let r = self.record_mut(id);
        r.progress = r.progress.saturating_add(1);
        Ok(())
    }
}
