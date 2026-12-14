use super::*;

impl Inventory {
    fn eligible(&self, kind: &str) -> u32 {
        self.records
            .iter()
            .filter(|(key, r)| {
                r.kind == kind
                    && self.carried(key)
                    && !r.favorite
                    && r.wet == 0
                    && !r.spoiled()
                    && r.thaw >= 30
            })
            .count() as u32
    }

    pub(super) fn workshop_options(&self, id: &str, out: &mut Vec<Choice>) {
        let station = &self.records[id];
        match station.kind.as_str() {
            "C01" => {
                let boards = self.eligible("C03");
                let bolts = self.eligible("bolt");
                let cord = self.eligible("cord");
                for (code, n, what, seconds) in [
                    ("racks", (boards / 3).min(bolts / 2), "수납대", 8),
                    ("anchors", (cord / 2).min(bolts), "고정점", 4),
                ] {
                    if n > 0 {
                        out.push(
                            action(
                                code,
                                format!("{what} 반복 제작 · 최대 {n}회"),
                                seconds * 60,
                                2,
                            )
                            .repeated(n),
                        );
                    }
                }
                for (key, r) in &self.records {
                    if r.kind == "C02" && r.wear > 0 && !r.favorite && self.carried(key) {
                        out.push(action(
                            format!("fix_tool:{key}"),
                            format!("부품 1 · {} 수리", r.description()),
                            360,
                            2,
                        ))
                    }
                }
            }
            "C05" => {
                for (key, r) in &self.records {
                    if !r.favorite
                        && matches!(r.kind.as_str(), "I05" | "I06" | "I07" | "I08" | "I09")
                        && r.wear > 0
                        && self.carried(key)
                    {
                        out.push(action(
                            format!("patch:{key}"),
                            format!("{} 수선 · 천 1 · 실 1", self.item_label(key)),
                            300,
                            2,
                        ));
                    }
                }
            }
            "K03" | "K04" => {
                out.push(action(
                    "temperature",
                    format!(
                        "냉각 상태 {}% · {}",
                        (60 - station.thaw) as u32 * 100 / 60,
                        if station.open {
                            "문 열림"
                        } else {
                            "문 닫힘"
                        }
                    ),
                    60,
                    0,
                ));
            }
            "K05" => {
                for (key, r) in &self.records {
                    if r.kind == "K02"
                        && !r.dried()
                        && !r.discovered
                        && !r.favorite
                        && r.thaw >= 30
                        && !r.spoiled()
                        && self.carried(key)
                    {
                        out.push(action(
                            format!("prepare:{key}"),
                            format!("채소 {key} 손질 · 경과 {}분", r.age / 1200),
                            180,
                            1,
                        ));
                    }
                }
            }
            "K13" => {
                out.push(action("shower_long", "물 750mL로 씻기 · 250mL씩", 240, 2).repeated(3))
            }
            "E09" | "E10" | "K10" | "K11" | "K07" if station.wear > 0 && !station.active => {
                out.push(action(
                    "fix_device",
                    format!("설비 수리 · 부품 1 · 내구도 {}%", 100 - station.wear),
                    360,
                    2,
                ));
            }
            "N06" | "N07" => {
                if self
                    .records
                    .iter()
                    .any(|(key, r)| r.liquid.salt >= 250 && self.carried(key) && !r.favorite)
                {
                    out.push(
                        action("brine", "염수 250mL · 염도 상승, 생장 정지 위험", 180, 1).warning(),
                    );
                }
            }
            "N12" if station.charge == 0 && station.liquid.total() == 0 && station.wear > 0 => {
                out.push(action("trough", "빈 먹이통 세척 · 물 250mL", 120, 1));
            }
            _ => (),
        }
    }

    pub(super) fn workshop_action(
        &mut self,
        id: &str,
        verb: &str,
        arg: &str,
        out: &mut Outcome,
    ) -> Effect {
        match verb {
            "temperature" => {}
            "patch" => {
                if self.records[arg].wet > 0 {
                    return Err("옷을 먼저 말리세요".into());
                }
                self.consume("C04", 1)?;
                self.consume("thread", 1)?;
                let r = self.record_mut(arg);
                r.wear = r.wear.saturating_sub(20);
                out.text = format!("{} 수선 완료", r.description());
                self.learn("재봉");
            }
            "fix_device" | "fix_tool" => {
                let target = if verb == "fix_tool" { arg } else { id };
                if self.records[target].wear == 0 {
                    return Err("수리할 부분이 없습니다".into());
                }
                self.consume("C06", 1)?;
                if verb == "fix_device" {
                    let tool = self.ingredient("C02")?;
                    self.use_tool(&tool)?;
                }
                let r = self.record_mut(target);
                r.wear = r.wear.saturating_sub(50);
                out.text = format!("수리 완료 · 내구도 {}%", 100 - r.wear);
                self.learn("설비");
            }
            "brine" => {
                let key = self
                    .records
                    .iter()
                    .find(|(key, r)| r.liquid.salt >= 250 && self.carried(key) && !r.favorite)
                    .map(|(key, _)| key.clone())
                    .ok_or("염수가 없습니다")?;
                self.record_mut(&key).liquid.salt -= 250;
                let p = self.plots.get_mut(id).ok_or("재배지 없음")?;
                p.moisture = (p.moisture + 30).min(100);
                p.salt = p.salt.saturating_add(30).min(100);
                out.text = format!("토양 염도 {}% · 제염 필요", p.salt);
            }
            "trough" => {
                self.consume_water(250, false)?;
                self.record_mut(id).wear = 0;
            }
            _ => self.household_action(id, verb, arg, out)?,
        }
        Ok(())
    }
}
