use super::*;

impl Inventory {
    /// Both the timed world job and the final transaction check power. A
    /// carried cell pays only for a completed batch when mains are absent.
    pub fn recipe_powered(&self, code: &str) -> bool {
        let demand = match code {
            "soup" => 2,
            "soup_one" => 1,
            _ => return true,
        };
        self.supplied() || self.power() >= demand
    }

    fn clean_pan(&self) -> Option<String> {
        self.records
            .iter()
            .find(|(id, r)| {
                r.kind == "K06"
                    && !r.active
                    && !r.favorite
                    && self.carried(id)
                    && self.children(id).next().is_none()
            })
            .map(|(id, _)| id.clone())
    }

    pub(super) fn bowl_options(&self, out: &mut Vec<Choice>) {
        if !self
            .records
            .values()
            .any(|r| r.kind == "soup" && r.owner != Owner::Used)
        {
            return;
        }
        let clean = self.clean_pan();
        for (id, r) in &self.records {
            if r.kind != "soup" || r.favorite || !self.carried(id) {
                continue;
            }
            if let Owner::Inside(parent) = &r.owner
                && self.records.get(parent).is_some_and(|p| p.kind == "K06")
            {
                out.push(action(
                    format!("ladle:{id}"),
                    format!("냄비 {parent} · 수프 1인분 꺼내기"),
                    120,
                    1,
                ));
            }
            if let Some(pan) = &clean
                && !r.spoiled()
                && r.thaw >= 30
            {
                out.push(action(
                    format!("serve:{id}"),
                    format!("수프 1인분 → 빈 그릇 {pan}"),
                    120,
                    1,
                ));
            }
        }
    }

    pub(super) fn kitchen_options(&self, id: &str, out: &mut Vec<Choice>) {
        let stove = &self.records[id];
        let timer = self
            .production
            .timers
            .get(id)
            .map_or_else(|| "수동".to_owned(), |n| format!("{n}분 남음"));
        let heat = 60u32.saturating_sub(stove.progress);
        if stove.active {
            out.push(action(
                "pause",
                format!("가열 중지 · {timer} · 과열까지 {heat}분"),
                120,
                1,
            ));
            return;
        }
        if !stove.open && self.children(id).next().is_none() {
            for (code, n) in [("soup", 2), ("soup_one", 1)] {
                let power = if self.supplied() {
                    "통전"
                } else if self.power() >= n {
                    "전지"
                } else {
                    "전력 대기"
                };
                let mut recipe = action(
                    code,
                    format!("수프 {n}인분 · 채소 {n} · 식수 {}mL · {power} {n}", n * 250),
                    360 * n,
                    1,
                );
                recipe.confirm = !self.supplied();
                out.push(recipe);
            }
        } else if !stove.open {
            out.push(action(
                "heat",
                format!("가열 · {timer} · 과열까지 {heat}분"),
                120,
                1,
            ));
            for n in [5, 15, 30] {
                out.push(action(
                    format!("timer:{n}"),
                    format!("자동 정지 · 가열 {n}분 뒤"),
                    120,
                    1,
                ));
            }
            if self.production.timers.contains_key(id) {
                out.push(action("timer:0", "자동 정지 해제", 120, 1).warning());
            }
        }
        out.push(action("preserve", "채소 1 · 보존병 → 절임", 180, 1));
    }

    pub(super) fn kitchen_action(
        &mut self,
        id: &str,
        verb: &str,
        arg: &str,
        out: &mut Outcome,
    ) -> Effect {
        match verb {
            "ladle" => self.record_mut(arg).owner = Owner::Pack,
            "serve" => {
                let pan = self.clean_pan().ok_or("깨끗한 빈 그릇이 필요합니다")?;
                if !self.fits(&pan, arg) {
                    return Err("그릇에 빈 자리가 없습니다".into());
                }
                // Transfer the original portion. Age and quality must not reset.
                self.record_mut(&pan).active = true;
                self.record_mut(arg).owner = Owner::Inside(pan);
            }
            "timer" => {
                let n: u32 = arg.parse().map_err(|_| "타이머 설정 확인")?;
                if n == 0 {
                    self.production.timers.remove(id);
                } else {
                    self.production.timers.insert(id.into(), n);
                }
            }
            "heat" => {
                if !self.supplied() {
                    return Err("가열 전력이 필요합니다".into());
                }
                if self.records[id].progress >= 60 {
                    return Err("문을 열고 탄 음식을 꺼내세요".into());
                }
                self.record_mut(id).active = true;
            }
            "soup" | "soup_one" => {
                let n = if verb == "soup" { 2 } else { 1 };
                let pan = self.clean_pan().ok_or("깨끗한 냄비가 필요합니다")?;
                self.consume_water(250 * n, true)?;
                if !self.supplied() && !self.spend(n) {
                    return Err(format!("조리 전력 {n}이 부족합니다"));
                }
                self.record_mut(&pan).active = true;
                for _ in 0..n {
                    let vegetable = self.ingredient("K02")?;
                    // Preserve the used fraction of the ingredient's shelf life.
                    let age = self.records[&vegetable].age / 2;
                    self.record_mut(&vegetable).owner = Owner::Used;
                    let key = self.grant("soup", Owner::Inside(pan.clone()));
                    if !self.fits(&pan, &key) {
                        return Err("냄비에 빈 자리가 없습니다".into());
                    }
                    self.record_mut(&key).age = age;
                }
                self.learn("조리");
                out.text = format!("냄비 {pan} · 식수 {}mL로 수프 {n}인분 완성", 250 * n);
            }
            _ => return Err("알 수 없는 조리 작업입니다".into()),
        }
        Ok(())
    }

    pub fn smoky_at(&self, position: [f32; 3]) -> bool {
        self.production.smoke_until.iter().any(|(id, until)| {
            *until > self.elapsed && self.production.links.near(id, position, 2.5)
        })
    }

    // Called after aging food, so even the final timer minute counts as hot.
    pub(in crate::sim::survival::items) fn finish_heating(&mut self) {
        self.production.smoke_until.retain(|_, t| *t > self.elapsed);
        for (id, r) in &mut self.records {
            if r.kind != "K07" || !r.active {
                continue;
            }
            if r.progress >= 60 {
                self.production
                    .smoke_until
                    .insert(id.clone(), self.elapsed.saturating_add(30));
                self.production.timers.remove(id);
                r.active = false;
            } else if let Some(n) = self.production.timers.get_mut(id) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    r.active = false;
                    self.production.timers.remove(id);
                }
            }
        }
    }
}
