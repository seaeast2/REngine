use super::*;
mod farm;
mod kitchen;
mod sanitation;
#[cfg(test)]
mod tests;

/// Per-station state shared by timed jobs and world-minute updates. Coordinates
/// are authored links, never queried to reveal objects in the player's UI.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Production {
    links: farm::Links,
    grime: u8,
    spills: BTreeMap<String, u32>,
    smoke_until: BTreeMap<String, u64>,
    timers: BTreeMap<String, u32>,
    pending_weeds: BTreeMap<String, String>,
}

impl Inventory {
    pub fn connect_production(&mut self, actors: &[Actor]) {
        self.production.links = farm::Links::new(actors);
    }
    pub(super) fn validate_production(&self, actors: &[Actor]) -> Effect {
        let p = &self.production;
        let is = |id: &str, k: &str| {
            self.records
                .get(id)
                .is_some_and(|r| r.kind == k && !r.portable)
        };
        if p.grime > 100
            || p.links != farm::Links::new(actors)
            || p.spills
                .iter()
                .any(|(id, n)| !is(id, "K14") || *n == 0 || !n.is_multiple_of(250))
            || p.timers
                .iter()
                .any(|(id, n)| !is(id, "K07") || !(1..=30).contains(n))
            || p.smoke_until
                .iter()
                .any(|(id, n)| !is(id, "K07") || *n > self.elapsed.saturating_add(30))
            || p.pending_weeds
                .iter()
                .any(|(id, plot)| p.links.weeds.get(id) != Some(plot))
            || self.records.values().any(|r| match r.kind.as_str() {
                "K14" => r.charge > 1000 || !r.charge.is_multiple_of(250),
                "N13" => r.charge > 6,
                "N12" => !r.liquid.drinkable(),
                _ => false,
            })
            || self
                .plots
                .values()
                .any(|p| p.salt > 100 || p.moisture > 100 || p.nutrients > 1)
        {
            return Err("조리기·위생·경작 설비의 저장 상태를 확인하세요".into());
        }
        Ok(())
    }

    pub(super) fn portion_options(&self, out: &mut Vec<Choice>) {
        self.bowl_options(out);
    }

    pub(super) fn facility_options(&self, id: &str, out: &mut Vec<Choice>) {
        let r = &self.records[id];
        let power = if self.supplied() { "통전" } else { "정전" };
        let mut add = |code: &str, label: &str, seconds: u32, noise: u8| {
            out.push(action(code, label, seconds * 60, noise))
        };
        match r.kind.as_str() {
            "E08" => {
                add(
                    "priority",
                    if r.active {
                        "냉장 우선"
                    } else {
                        "충전 우선"
                    },
                    2,
                    1,
                );
                if let Some(plan) = self.load_forecast() {
                    add("power_plan", &format!("예측 · {plan}"), 1, 0);
                }
            }
            "E09" => {
                add(
                    "generator",
                    &format!(
                        "발전기 {} · 연료 {}분",
                        if r.active { "정지" } else { "가동" },
                        r.charge
                    ),
                    5,
                    4,
                );
                if !r.active {
                    add("fuel", "연료 1개 보충 · 120분", 2, 1)
                }
            }
            "E10" => {
                if let Some((_, cell)) = self.children(id).next() {
                    add(
                        "unplug",
                        &format!("충전 전지 회수 · {}/90", cell.charge),
                        2,
                        1,
                    )
                } else {
                    add("plug", &format!("충전 전지 장착 · {power}"), 2, 1)
                }
            }
            "E14" => add(
                "solar",
                &format!("태양광 설치·청소 · 오염 {}%", r.wear),
                5,
                2,
            ),
            "K05" => add("prep", "채소 1개 손질", 3, 1),
            "K07" => self.kitchen_options(id, out),
            "K10" | "K11" if !r.open && self.children(id).next().is_some() => {
                if r.active {
                    add(
                        "pause",
                        &format!("작동 중지 · 남은 {}분 · {power}", r.progress),
                        2,
                        1,
                    )
                } else if r.progress > 0 {
                    add(
                        "resume",
                        &format!("이어서 작동 · {}분 · {power}", r.progress),
                        2,
                        2,
                    )
                } else if r.kind == "K10" {
                    add("wash", &format!("세탁 · 물 500mL · {power}"), 2, 2)
                } else {
                    add("dry", &format!("건조 · {power}"), 2, 3)
                }
            }
            "K13" | "K14" => self.sanitation_options(id, out),
            "K16" => {
                if let Some((_, _)) = self.children(id).next() {
                    add(
                        "retrieve",
                        &if r.progress > 0 {
                            format!("미숙성 원재료 회수 · {}분 남음", r.progress)
                        } else {
                            "숙성 퇴비 회수".to_owned()
                        },
                        2,
                        1,
                    )
                } else {
                    add("compost", "상한 식품 → 퇴비 · 12시간", 2, 1)
                }
            }
            "C01" => {
                add("rack", "판재 3 · 고정부품 2 · 도구함 → 수납대", 8, 2);
                add("anchor", "끈 2 · 고정부품 → 고정점", 4, 2);
                add("sign", "판재 · 분필 → 안내 표식", 3, 1);
                add("salvage", "수납대 분리 → 판재 2", 4, 2);
            }
            "C05" => {
                add("curtain", "마른 천 2 · 실 → 커튼", 5, 2);
                add("mend", "마른 천 · 실 → 작업복 내구도 +20", 5, 2)
            }
            "L07" | "C09" => {
                if r.active {
                    add(
                        "collect",
                        &format!("교환품 수령 · 남은 {}분", r.progress),
                        3,
                        1,
                    )
                } else {
                    add("trade", "교환권 또는 채소 → 내일 식수 1.5L·씨앗·필터", 3, 1)
                }
            }
            "C12" => {
                if r.active {
                    add(
                        "fire",
                        &format!("옹기 굽기 · 건조 {}분 남음", r.progress),
                        8,
                        3,
                    )
                } else {
                    add("shape", "점토 성형 · 건조 120분", 8, 3)
                }
            }
            "C13" => {
                add(
                    "vent",
                    if r.open {
                        "온실 환기창 닫기 · 빗물 차단"
                    } else {
                        "온실 환기창 열기 · 빗물 유입"
                    },
                    2,
                    1,
                );
                add(
                    "shade",
                    if r.active {
                        "차광막 걷기 · 일조 회복"
                    } else {
                        "차광막 펼치기 · 증발과 일조 감소"
                    },
                    2,
                    1,
                );
            }
            "N04" => self.forage_options(id, out),
            "N02" | "N14" => add(
                "gather",
                &format!("주변 채집 · 회복 {}분", r.progress),
                4,
                1,
            ),
            "N06" | "N07" => {
                let plot = &self.plots[id];
                add(
                    if plot.growing { "harvest" } else { "sow" },
                    &format!(
                        "{} · {} · 수분 {}% · 염도 {}% · 영양 {}",
                        if plot.growing { "수확" } else { "파종" },
                        plot.stage(),
                        plot.moisture,
                        plot.salt,
                        plot.nutrients
                    ),
                    3,
                    1,
                );
                add("irrigate", "물 250mL 주기", 3, 1);
                add("fertilize", "퇴비 1개 주기", 3, 1);
            }
            "N08" | "N15" => {
                if !self.production.pending_weeds.contains_key(id) {
                    let mut task = action("weed", "인접 밭 제염 · 다음 갱신에 반영", 120, 1);
                    task.confirm = r.kind == "N08";
                    out.push(task);
                }
            }
            "N09" | "L10" => add("fish", "물결 살펴 낚시", 8, 1),
            "N12" => add(
                "feed",
                &format!("사료 보충 · {}회 · 식수 {}mL", r.charge, r.liquid.safe),
                2,
                1,
            ),
            "N13" => add(
                "eggs",
                &format!("달걀 수집 · 잔여 {} · 누적 {}", r.charge, r.progress),
                2,
                1,
            ),
            _ => (),
        }
    }

    // Favorite, frozen and spoiled ingredients are unavailable to automatic recipes.
    pub(super) fn use_tool(&mut self, key: &str) -> Effect {
        let r = self.record_mut(key);
        if r.wear >= 100 {
            return Err("도구함을 수리하세요".into());
        }
        r.wear = r.wear.saturating_add(5).min(100);
        r.progress = r.progress.saturating_add(1);
        Ok(())
    }

    pub(super) fn ingredient(&self, kind: &str) -> Result<String, String> {
        self.records
            .iter()
            .find(|(key, r)| {
                r.kind == kind
                    && !r.favorite
                    && self.carried(key)
                    && !r.spoiled()
                    && r.thaw >= 30
                    && r.wet == 0
            })
            .map(|(key, _)| key.clone())
            .ok_or_else(|| {
                format!(
                    "{} 필요 · 즐겨찾기·젖음·보존 상태 확인",
                    storage::spec(kind).0
                )
            })
    }

    pub(super) fn consume(&mut self, kind: &str, n: usize) -> Effect {
        for _ in 0..n {
            let key = self.ingredient(kind)?;
            self.record_mut(&key).owner = Owner::Used;
        }
        Ok(())
    }

    pub(super) fn facility_action(
        &mut self,
        id: &str,
        verb: &str,
        arg: &str,
        out: &mut Outcome,
    ) -> Effect {
        if self.records.get(id).is_some_and(|r| r.wear == 100)
            && matches!(
                verb,
                "wash" | "dry" | "heat" | "resume" | "soup" | "soup_one" | "plug" | "generator"
            )
        {
            return Err("설비 부품과 도구함으로 먼저 수리하세요".into());
        }
        match verb {
            "priority" | "generator" => {
                let r = self.record_mut(id);
                if r.kind == "E09" && r.charge == 0 {
                    return Err("연료를 넣으세요".into());
                }
                r.active = !r.active;
            }
            "fuel" => {
                self.consume("fuel", 1)?;
                self.record_mut(id).charge += 120;
            }
            "plug" => {
                let key = self.ingredient("E01")?;
                self.record_mut(&key).owner = Owner::Inside(id.to_owned());
                self.record_mut(id).active = true;
            }
            "unplug" => {
                let key = self.children(id).next().ok_or("빈 충전대입니다")?.0.clone();
                self.record_mut(&key).owner = Owner::Pack;
                self.record_mut(id).active = false;
            }
            "solar" => {
                let r = self.record_mut(id);
                r.active = true;
                r.wear = 0;
            }
            "prep" | "prepare" => {
                let key = self
                    .records
                    .iter()
                    .find(|(key, r)| {
                        r.kind == "K02"
                            && !r.discovered
                            && !r.dried()
                            && !r.favorite
                            && !r.spoiled()
                            && r.thaw >= 30
                            && self.carried(key)
                            && (arg.is_empty() || key.as_str() == arg)
                    })
                    .map(|(key, _)| key.clone())
                    .ok_or("손질 가능한 채소가 없습니다")?;
                self.record_mut(&key).discovered = true;
                self.learn("조리");
            }
            "heat" | "timer" | "soup" | "soup_one" | "serve" | "ladle" => {
                self.kitchen_action(id, verb, arg, out)?
            }
            "preserve" => {
                let jar = self.ingredient("K09")?;
                let vegetable = self.ingredient("K02")?;
                let age = self.records[&vegetable].age;
                self.record_mut(&jar).owner = Owner::Used;
                self.record_mut(&vegetable).owner = Owner::Used;
                let preserved = self.grant("pickle", Owner::Pack);
                let jarred = self.record_mut(&preserved);
                jarred.origin = Some(jar);
                jarred.age = age;
                self.learn("조리");
            }
            "wash" | "dry" | "resume" => {
                if !self.supplied() {
                    return Err("전력이 필요합니다".into());
                }
                if verb == "resume" {
                    self.record_mut(id).active = true;
                    return Ok(());
                }
                if verb == "dry" && !self.children(id).any(|(_, r)| r.wet > 0) {
                    return Err("젖은 섬유가 없습니다".into());
                }
                if verb == "wash" {
                    self.consume_water(500, false)?;
                    for r in self.records.values_mut() {
                        if r.owner == Owner::Inside(id.into()) {
                            r.wet = 100;
                            if storage::clothes(&r.kind) {
                                r.wear = (r.wear + 1).min(100);
                            }
                        }
                    }
                }
                let r = self.record_mut(id);
                r.active = true;
                r.progress = if verb == "wash" { 15 } else { 25 };
            }
            "pause" => self.record_mut(id).active = false,
            "shower" | "shower_long" | "flush" | "empty_waste" | "scrub" => {
                self.sanitation_action(id, verb, out)?
            }
            "compost" => {
                let bad = self
                    .records
                    .iter()
                    .find(|(key, r)| r.spoiled() && self.carried(key) && !r.favorite)
                    .map(|(key, _)| key.clone())
                    .ok_or("상한 음식이 없습니다")?;
                if self.records[&bad].origin.is_some() {
                    return Err("보존병을 먼저 개봉하세요".into());
                }
                self.record_mut(&bad).owner = Owner::Inside(id.into());
                self.record_mut(id).progress = 720;
            }
            "retrieve" => {
                let key = self
                    .children(id)
                    .next()
                    .ok_or("퇴비통이 비었습니다")?
                    .0
                    .clone();
                if self.records[id].progress == 0 && self.records[&key].kind != "compost" {
                    self.record_mut(&key).owner = Owner::Used;
                    self.grant("compost", Owner::Pack);
                } else {
                    self.record_mut(&key).owner = Owner::Pack;
                }
                self.record_mut(id).progress = 0;
            }
            "rack" | "racks" => {
                let tool = self.ingredient("C02")?;
                self.consume("C03", 3)?;
                self.consume("bolt", 2)?;
                self.use_tool(&tool)?;
                self.grant("rack", Owner::Pack);
                self.learn("설비");
            }
            "salvage" => {
                self.consume("rack", 1)?;
                for _ in 0..2 {
                    let key = self.grant("C03", Owner::Pack);
                    self.record_mut(&key).wear = 25;
                }
            }
            "anchor" | "anchors" => {
                self.consume("cord", 2)?;
                self.consume("bolt", 1)?;
                self.grant("anchor", Owner::Pack);
                self.learn("설비");
            }
            "sign" => {
                let chalk = self.ingredient("C11")?;
                if self.records[&chalk].charge == 0 {
                    return Err("분필이 닳았습니다".into());
                }
                self.consume("C03", 1)?;
                self.record_mut(&chalk).charge -= 1;
                self.grant("sign", Owner::Pack);
                self.learn("설비");
            }
            "curtain" => {
                self.consume("C04", 2)?;
                self.consume("thread", 1)?;
                self.grant("curtain", Owner::Pack);
                self.learn("재봉");
            }
            "mend" => {
                let key = self.ingredient("I06")?;
                if self.records[&key].wear == 0 {
                    return Err("수선할 부분이 없습니다".into());
                }
                self.consume("C04", 1)?;
                self.consume("thread", 1)?;
                let r = self.record_mut(&key);
                r.wear = r.wear.saturating_sub(20);
                self.learn("재봉");
            }
            "trade" => {
                if self.consume("I15", 1).is_err() {
                    self.consume("K02", 1)?
                }
                let wait = (1440 - self.elapsed % 1440) as u32;
                let r = self.record_mut(id);
                r.active = true;
                r.progress = wait;
            }
            "collect" => {
                if self.records[id].progress > 0 {
                    return Err("다음 날에 수령하세요".into());
                }
                self.record_mut(id).active = false;
                self.grant("N05", Owner::Pack);
                self.grant("filter", Owner::Pack);
                // A finite daily exchange keeps a dry seven-day world viable
                // without making the original drinking-water store respawn.
                // Return an empty transport bottle at the counter when possible.
                // Never overwrite a partial fill or the survivor's half-litre bottle.
                let empty = self
                    .records
                    .iter()
                    .find(|(key, r)| {
                        r.kind == "W03"
                            && !r.small
                            && !r.favorite
                            && r.liquid.total() == 0
                            && self.carried(key)
                    })
                    .map(|(key, _)| key.clone());
                let bottle = empty.unwrap_or_else(|| self.grant("W03", Owner::Pack));
                let refill = self.record_mut(&bottle);
                refill.liquid.safe = 1500;
                refill.open = false;
                out.text = format!("교환 완료 · 식수 1.5L ({bottle}) · 씨앗 · 필터");
                if self
                    .records
                    .values()
                    .any(|r| r.kind == "W02" && r.liquid.safe >= 3000)
                {
                    self.grant("fuel", Owner::Pack);
                }
                self.learn("운반");
            }
            "shape" => {
                let r = self.record_mut(id);
                r.active = true;
                r.progress = 120;
            }
            "fire" => {
                if self.records[id].progress > 0 {
                    return Err("건조 후 소성하세요".into());
                }
                if !self.supplied() {
                    return Err("소성 전력이 필요합니다".into());
                }
                self.record_mut(id).active = false;
                self.grant("jar", Owner::Pack);
                self.learn("설비");
            }
            "vent" => {
                let r = self.record_mut(id);
                r.open = !r.open
            }
            "shade" => self.record_mut(id).active = !self.records[id].active,
            "power_plan" => out.text = self.load_forecast().ok_or("시설 당직자 전용입니다")?,
            "survey" => self.survey(id, out),
            "recovery" => out.text = format!("채집지 회복까지 {}분", self.records[id].progress),
            "gather" | "gather_alt" => {
                if self.records[id].progress > 0 {
                    return Err("아직 채집물이 없습니다".into());
                }
                let product = match self.records[id].kind.as_str() {
                    "N02" => "C03",
                    "N14" => "compost",
                    _ => self.gather_site(id, verb)?,
                };
                self.grant(product, Owner::Pack);
                self.record_mut(id).progress = 720;
                self.learn("탐색");
                out.text = format!("{} 채집", storage::spec(product).0);
            }
            "sow" => {
                self.consume("N05", 1)?;
                let p = self.plots.get_mut(id).ok_or("재배지 없음")?;
                p.growing = true;
                p.minutes = 0;
            }
            "irrigate" => {
                self.consume_water(250, false)?;
                let p = self.plots.get_mut(id).ok_or("재배지 없음")?;
                p.moisture = (p.moisture + 30).min(100);
            }
            "fertilize" => {
                self.consume("compost", 1)?;
                self.plots.get_mut(id).ok_or("재배지 없음")?.nutrients = 1;
            }
            "harvest" => {
                let p = self.plots.get_mut(id).ok_or("재배지 없음")?;
                if p.minutes < 360 {
                    return Err("아직 수확할 수 없습니다".into());
                }
                let age = p.minutes;
                p.growing = false;
                p.minutes = 0;
                p.nutrients = 0;
                if age >= 2880 {
                    self.grant("compost", Owner::Pack);
                } else {
                    self.grant("K02", Owner::Pack);
                    if age >= 720 {
                        self.grant("N05", Owner::Pack);
                        self.grant("K02", Owner::Pack);
                    }
                }
                self.learn("재배");
            }
            "weed" => {
                let plot = self
                    .production
                    .links
                    .weeds
                    .get(id)
                    .ok_or("연결된 재배지가 없습니다")?
                    .clone();
                self.production.pending_weeds.insert(id.into(), plot);
                self.record_mut(id).discovered = true;
            }
            "fish" => {
                if self.quiet > 0 {
                    return Err("소음이 가라앉은 뒤 다시 시도하세요".into());
                }
                let key = self
                    .records
                    .iter()
                    .find(|(_, r)| r.kind == "N09" && r.charge > 0)
                    .map(|(key, _)| key.clone())
                    .ok_or("어장이 회복 중입니다")?;
                self.record_mut(&key).charge -= 1;
                self.grant("fish", Owner::Pack);
                self.learn("탐색");
            }
            "feed" => {
                self.consume("N10", 1)?;
                let r = self.record_mut(id);
                r.charge = r.charge.saturating_add(1);
                r.wear = (r.wear + 1).min(100);
            }
            "eggs" => {
                if self.records[id].charge == 0 {
                    return Err("빈 둥지입니다".into());
                }
                self.record_mut(id).charge -= 1;
                self.grant("egg", Owner::Pack);
            }
            _ => self.workshop_action(id, verb, arg, out)?,
        }
        Ok(())
    }
}
