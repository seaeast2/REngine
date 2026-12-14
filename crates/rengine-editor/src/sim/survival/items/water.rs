use super::*;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(super) struct Liquid {
    pub safe: u32,
    pub raw: u32,
    pub salt: u32,
}

impl Liquid {
    pub fn total(&self) -> u32 {
        self.safe.saturating_add(self.raw).saturating_add(self.salt)
    }
    pub fn drinkable(&self) -> bool {
        self.raw == 0 && self.salt == 0
    }
    pub fn quality(&self) -> &str {
        if self.total() == 0 {
            "빈 용기"
        } else if self.salt > 0 {
            "염수"
        } else if self.raw > 0 {
            "생활용수"
        } else {
            "식수"
        }
    }
    fn admissible(self, other: Self) -> bool {
        self.total() == 0 || other.total() == 0 || self.quality() == other.quality()
    }
    fn take(&mut self, n: u32) -> Self {
        let total = self.total();
        if total == 0 {
            return Self::default();
        }
        // Distribute integer remainders without creating or destroying a millilitre.
        let n = n.min(total);
        let safe = (n * self.safe / total).max(n.saturating_sub(self.raw + self.salt));
        let salt = (n * self.salt / total).max((n - safe).saturating_sub(self.raw));
        let raw = n - safe - salt;
        self.safe -= safe;
        self.raw -= raw;
        self.salt -= salt;
        Self { safe, raw, salt }
    }
    fn merge(&mut self, amount: Self) {
        self.safe += amount.safe;
        self.raw += amount.raw;
        self.salt += amount.salt;
    }
}

impl Record {
    pub(super) fn capacity(&self) -> u32 {
        match self.kind.as_str() {
            "W01" | "W12" => 8000,
            "W02" | "W15" | "W16" => 10000,
            "W03" if self.small => 500,
            "W03" => 1500,
            "W04" => 4000,
            "W05" | "N12" => 2000,
            _ => 0,
        }
    }
    fn free(&self) -> u32 {
        self.capacity().saturating_sub(self.liquid.total())
    }
}

impl Inventory {
    pub fn water(&self, id: &str) -> u32 {
        self.records.get(id).map_or(0, |r| r.liquid.total())
    }

    fn movable_water(&self) -> impl Iterator<Item = (&str, &Record)> {
        self.records
            .iter()
            .filter(|(id, r)| matches!(r.kind.as_str(), "W03" | "W04") && self.carried(id))
            .map(|(id, r)| (id.as_str(), r))
    }

    pub(super) fn consume_water(&mut self, n: u32, safe_only: bool) -> Effect {
        let mut ids: Vec<String> = self
            .movable_water()
            .filter(|(_, r)| {
                !r.favorite && r.liquid.salt == 0 && (!safe_only || r.liquid.drinkable())
            })
            .map(|(id, _)| id.into())
            .collect();
        // Use grey water before spending the survivor's personal drinking supply.
        ids.sort_by_key(|id| (self.records[id].liquid.drinkable(), self.records[id].small));
        let mut left = n;
        for id in ids {
            left -= self.record_mut(&id).liquid.take(left).total();
            if left == 0 {
                return Ok(());
            }
        }
        Err(format!(
            "{} {n}mL 필요",
            if safe_only { "식수" } else { "생활용수" }
        ))
    }

    fn transfers(&self, id: &str, verb: &str) -> Vec<(String, String, u32)> {
        self.transfers_for(id, verb, None)
    }

    fn transfers_for(
        &self,
        id: &str,
        verb: &str,
        target: Option<&str>,
    ) -> Vec<(String, String, u32)> {
        let source = &self.records[id];
        if source.kind == "W05" && !source.open {
            return vec![];
        }
        let incoming = matches!(verb, "pour" | "personal");
        let mut left = if incoming {
            source.free()
        } else {
            source.liquid.total()
        };
        if !incoming {
            left = left.min(self.limit().saturating_sub(self.load().0));
        }
        let mut plans = vec![];
        for (other, r) in self.movable_water() {
            if target.is_some_and(|wanted| wanted != other) {
                continue;
            }
            if matches!(verb, "personal" | "refill") {
                if !r.small {
                    continue;
                }
            } else if r.small || r.favorite || (self.held() == Some("W04")) != (r.kind == "W04") {
                continue;
            }
            if incoming && !r.liquid.drinkable() || !source.liquid.admissible(r.liquid) {
                continue;
            }
            let n = left.min(if incoming { r.liquid.total() } else { r.free() });
            if n > 0 {
                let (from, to) = if incoming { (other, id) } else { (id, other) };
                plans.push((from.into(), to.into(), n));
                left -= n;
            }
        }
        plans
    }

    pub(super) fn water_options(&self, id: &str, out: &mut Vec<Choice>) {
        let r = &self.records[id];
        let mut offer = |verb: &str, title: &str| {
            let plan = self.transfers(id, verb);
            let amount = plan.iter().map(|p| p.2).sum::<u32>();
            if amount == 0 {
                return;
            }
            let units = plan.iter().map(|p| p.2.div_ceil(250)).sum::<u32>();
            let choice = action(verb, format!("{title} {amount}mL"), 15, 1).repeated(units);
            out.push(if verb == "personal" {
                choice.warning()
            } else {
                choice
            });
        };
        match r.kind.as_str() {
            "W01" | "W02" | "W05" | "W12" | "W15" | "W16" | "N12" => {
                if matches!(r.kind.as_str(), "W02" | "W15" | "N12") {
                    offer("pour", "운반한 식수 붓기");
                    offer("personal", "개인 병에서 붓기");
                }
                if r.kind != "N12" {
                    let label = match r.kind.as_str() {
                        "W16" => "염수 채취",
                        "W05" | "W12" => "생활용수 받기",
                        _ => "식수 채우기",
                    };
                    offer("fill", label);
                    if r.liquid.drinkable() {
                        offer("refill", "개인 병 채우기")
                    }
                }
                if r.liquid.drinkable() && r.liquid.safe > 0 {
                    let mut sip = action(
                        format!("drink:{id}"),
                        format!("식수 {}mL 마시기", r.liquid.safe.min(250)),
                        15,
                        1,
                    );
                    if matches!(r.kind.as_str(), "W02" | "W15") {
                        sip = sip.warning()
                    }
                    out.push(sip)
                }
                // Keep the default multi-container job first. A targeted job
                // binds one particular bottle, even if a different one is empty.
                for (key, bottle) in self.movable_water() {
                    if bottle.small || bottle.favorite {
                        continue;
                    }
                    for (verb, title, code) in
                        [("fill", "받기", "draw"), ("pour", "붓기", "deposit")]
                    {
                        if verb == "pour" && !matches!(r.kind.as_str(), "W02" | "W15" | "N12")
                            || verb == "fill" && r.kind == "N12"
                        {
                            continue;
                        }
                        let Some((_, _, n)) =
                            self.transfers_for(id, verb, Some(key)).into_iter().next()
                        else {
                            continue;
                        };
                        let label = self.item_label(key);
                        out.push(action(
                            format!("{code}:{key}"),
                            format!("{title} {}mL · {label}", n.min(250)),
                            15,
                            1,
                        ));
                        out.push(
                            action(
                                format!("{code}_all:{key}"),
                                format!("{title} 전체 {n}mL · {label}"),
                                15,
                                1,
                            )
                            .repeated(n.div_ceil(250)),
                        );
                    }
                }
                if r.kind == "W05" {
                    out.push(action(
                        "tap",
                        if r.open {
                            "수도꼭지 잠그기"
                        } else {
                            "수도꼭지 열기"
                        },
                        30,
                        1,
                    ));
                }
                if r.kind == "W12" {
                    if r.liquid.total() > 0 {
                        out.push(
                            action(
                                format!("drain:{id}"),
                                format!("집수통 {}mL 비우기", r.liquid.total()),
                                60,
                                1,
                            )
                            .warning(),
                        );
                    }
                    out.push(action(
                        "rain",
                        if r.open {
                            "집수통 닫기"
                        } else {
                            "빗물받이 열기"
                        },
                        60,
                        1,
                    ))
                }
                out.push(action(
                    "inspect",
                    format!(
                        "{} {}/{}mL 잔량 확인",
                        r.liquid.quality(),
                        r.liquid.total(),
                        r.capacity()
                    ),
                    1,
                    0,
                ));
            }
            "W13" => {
                let filters = self
                    .records
                    .iter()
                    .filter(|(key, r)| {
                        r.kind == "filter"
                            && !r.favorite
                            && (r.owner == Owner::Inside(id.into()) || self.carried(key))
                    })
                    .count();
                out.push(action(
                    "filter",
                    format!("원수 1L → 식수 1L · 필터 잔량 {filters}회"),
                    480,
                    2,
                ));
            }
            "W14" => out.push(action(
                "valve",
                if r.open {
                    "급수 밸브 차단"
                } else {
                    "집수통과 생활용수관 연결"
                },
                180,
                2,
            )),
            _ => (),
        }
    }

    pub(super) fn water_action(
        &mut self,
        id: &str,
        verb: &str,
        arg: &str,
        result: &mut Outcome,
    ) -> Effect {
        match verb {
            "tap" => self.record_mut(id).open = !self.records[id].open,
            "cap" => self.record_mut(arg).open = !self.records[arg].open,
            "fill" | "pour" | "personal" | "refill" | "draw" | "deposit" | "draw_all"
            | "deposit_all" => {
                let (mode, target) = match verb {
                    "draw" | "draw_all" => ("fill", Some(arg)),
                    "deposit" | "deposit_all" => ("pour", Some(arg)),
                    _ => (verb, None),
                };
                let Some((from, to, n)) = self.transfers_for(id, mode, target).into_iter().next()
                else {
                    return Err("수질 또는 잔량 확인".into());
                };
                let amount = self.record_mut(&from).liquid.take(n.min(250));
                self.record_mut(&to).liquid.merge(amount);
                result.text = format!(
                    "{}mL 이송 · 남은 양 {}mL → 도착 {}mL",
                    amount.total(),
                    self.water(&from),
                    self.water(&to)
                );
            }
            "drink" => {
                let r = self.record_mut(arg);
                if !r.liquid.drinkable() || r.liquid.safe == 0 {
                    return Err("마실 수 없습니다".into());
                }
                let ml = r.liquid.take(250).total();
                result.thirst = -(ml as f32) * 0.1;
                result.text = format!("식수 {ml}mL 마심");
            }
            "drain" => {
                self.record_mut(arg).liquid = Liquid::default();
            }
            "rain" | "valve" => {
                let r = self.record_mut(id);
                r.open = !r.open;
            }
            "decant" => {
                let (from, to) = arg.split_once('>').ok_or("병 선택 오류")?;
                let n = self.records[to].free().min(250);
                let amount = self.record_mut(from).liquid.take(n);
                self.record_mut(to).liquid.merge(amount);
                result.text = format!(
                    "{}mL 옮김 · {}",
                    amount.total(),
                    self.records[to].liquid.quality()
                );
            }
            "filter" => {
                let Some(source) = self
                    .movable_water()
                    .find(|(_, r)| r.liquid.raw >= 1000 && r.liquid.salt == 0 && !r.favorite)
                    .map(|(id, _)| id.to_owned())
                else {
                    return Err("염수가 섞이지 않은 원수 1L가 필요합니다".into());
                };
                let dest = self
                    .movable_water()
                    .find(|(other, r)| {
                        *other != source && r.liquid.drinkable() && r.free() >= 1000 && !r.favorite
                    })
                    .map(|(id, _)| id.to_owned())
                    .or_else(|| (self.water(&source) == 1000).then(|| source.clone()))
                    .ok_or("식수 받을 빈 병 1L 필요")?;
                let filter = self
                    .records
                    .iter()
                    .find(|(key, r)| {
                        r.kind == "filter"
                            && !r.favorite
                            && (r.owner == Owner::Inside(id.into()) || self.carried(key))
                    })
                    .map(|(key, _)| key.clone())
                    .ok_or("교체용 필터 필요")?;
                self.record_mut(&filter).owner = Owner::Used;
                self.record_mut(&source).liquid.raw -= 1000;
                self.record_mut(&dest).liquid.safe += 1000;
                self.learn("설비");
            }
            _ => return Err("잘못된 급수 명령".into()),
        }
        Ok(())
    }

    pub(super) fn bottle_options(&self, out: &mut Vec<Choice>) {
        for (id, r) in self.movable_water() {
            if r.liquid.total() == 0 {
                continue;
            }
            if r.liquid.drinkable() {
                out.push(action(
                    format!("drink:{id}"),
                    format!(
                        "{} · {}mL 마시기",
                        self.item_label(id),
                        r.liquid.safe.min(250)
                    ),
                    15,
                    1,
                ));
            }
            for (dest, other) in self.movable_water() {
                if id == dest || other.free() == 0 || id.contains('>') {
                    continue;
                }
                let choice = action(
                    format!("decant:{id}>{dest}"),
                    format!("{} → {} 나누기", self.item_label(id), self.item_label(dest)),
                    15,
                    1,
                );
                if !r.liquid.admissible(other.liquid) {
                    out.push(Choice {
                        label: format!("{} · 혼합 후 음용 불가", choice.label),
                        confirm: true,
                        ..choice
                    })
                } else {
                    out.push(choice)
                }
            }
            out.push(
                action(
                    format!("drain:{id}"),
                    format!("{} 비우기", self.item_label(id)),
                    30,
                    1,
                )
                .warning(),
            )
        }
    }
}
