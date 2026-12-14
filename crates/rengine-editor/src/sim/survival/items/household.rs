use super::*;

impl Inventory {
    /// An authored floor compartment is not even a cursor target before its clue.
    pub fn discoverable(&self, id: &str) -> bool {
        self.records
            .get(id)
            .is_none_or(|r| r.kind != "F14" || r.discovered)
            || self
                .records
                .values()
                .any(|r| r.kind == "I12" && r.discovered)
    }

    pub fn sheet_wet(&self, id: &str) -> u8 {
        self.records
            .get(id)
            .filter(|r| r.kind == "F11")
            .map_or(0, |r| r.wet)
    }

    pub fn dampen_sheet(&mut self, id: &str, wet: f32) {
        if let Some(r) = self.records.get_mut(id).filter(|r| r.kind == "F11") {
            r.wet = r.wet.max(wet.clamp(0., 100.) as u8);
        }
    }

    pub fn clean_pen(&mut self) {
        if !self.has("K15")
            || self
                .last_pen_clean
                .is_some_and(|t| self.elapsed.saturating_sub(t) < 720)
        {
            return;
        }
        let (g, v) = self.load();
        let (_, mass, volume) = storage::spec("compost");
        if g + mass <= self.limit() && v + volume <= self.volume_limit() {
            self.grant("compost", Owner::Pack);
            self.last_pen_clean = Some(self.elapsed);
        }
    }

    pub fn media_noise(&self, id: &str) -> u8 {
        match self.records.get(id) {
            Some(r) if r.kind == "E12" && r.active && self.supplied() => {
                if r.open {
                    3
                } else {
                    1
                }
            }
            _ => 0,
        }
    }

    // The position belongs to the tape, so changing players preserves the bookmark.
    pub(super) fn play_minute(&mut self, powered: bool) {
        let mut playing = vec![];
        for (key, item) in &self.records {
            if item.kind != "I12" {
                continue;
            }
            let Owner::Inside(device) = &item.owner else {
                continue;
            };
            if self
                .records
                .get(device)
                .is_some_and(|r| r.kind == "E12" && r.active)
            {
                playing.push((key.clone(), device.clone()));
            }
        }
        for (key, device) in playing {
            if !powered {
                self.record_mut(&device).active = false;
                continue;
            }
            let tape = self.record_mut(&key);
            tape.progress = tape.progress.saturating_add(1).min(30);
            if tape.progress == 30 {
                let unseen = !tape.discovered;
                tape.discovered = true;
                self.record_mut(&device).active = false;
                if unseen {
                    self.learn("탐색");
                }
            }
        }
    }

    pub(super) fn household_options(&self, id: &str, out: &mut Vec<Choice>) {
        let r = &self.records[id];
        match r.kind.as_str() {
            "F11" => out.push(action(
                "linen",
                format!("시트 교체 · 젖음 {}% · 마른 천 1", r.wet),
                180,
                1,
            )),
            "F12" if r.open => {
                let n = self
                    .children(id)
                    .filter(|(_, v)| storage::clothes(&v.kind) && !v.favorite)
                    .count();
                if n > 0 {
                    out.insert(
                        0,
                        action("outfit", format!("옷장 착장 교환 · {n}벌"), 180, 1),
                    );
                }
            }
            "F13" if r.open => out.push(action("index", "책장 목차와 책갈피 확인", 120, 0)),
            "F15" if !r.open => {
                if r.active {
                    let n = self
                        .records
                        .iter()
                        .filter(|(key, v)| v.origin.as_deref() == Some(id) && self.carried(key))
                        .count();
                    out.push(action(
                        "assemble",
                        format!("가구 재조립 · 같은 세트 {n}/3"),
                        480,
                        3,
                    ));
                } else {
                    out.push(action("dismantle", "빈 가구 분리 · 도구함 필요", 480, 3));
                }
            }
            "E12" => {
                if let Some((_, tape)) = self.children(id).next() {
                    let button = if r.active {
                        "정지"
                    } else if tape.progress == 30 {
                        "다시 재생"
                    } else {
                        "재생"
                    };
                    out.push(action(
                        "play",
                        format!("{button} · {} / 30분", tape.progress),
                        60,
                        2,
                    ));
                    out.push(action(
                        "volume",
                        if r.open {
                            "음량 줄이기"
                        } else {
                            "음량 높이기"
                        },
                        60,
                        1,
                    ));
                    out.push(action("eject", "녹음 매체 꺼내기 · 위치 저장", 60, 2));
                } else {
                    for (key, tape) in &self.records {
                        if tape.kind == "I12" && self.carried(key) {
                            out.push(action(
                                format!("insert:{key}"),
                                format!("녹음 매체 삽입 · {} / 30분", tape.progress),
                                60,
                                2,
                            ));
                        }
                    }
                    if out.is_empty() {
                        out.push(action("empty_media", "매체 없음 · 녹음 찾기", 60, 0));
                    }
                }
            }
            _ => (),
        }
    }

    pub(super) fn household_action(
        &mut self,
        id: &str,
        verb: &str,
        arg: &str,
        out: &mut Outcome,
    ) -> Effect {
        match verb {
            "linen" => {
                let key = self.ingredient("C04")?;
                let wet = self.sheet_wet(id);
                if wet == 0 {
                    return Err("깨끗하고 마른 시트입니다".into());
                }
                // A sheet is installed at all times. Return the old cloth to the
                // pack with the exact wetness that had accumulated on the bed.
                self.record_mut(&key).owner = Owner::Used;
                let old = self.grant("C04", Owner::Pack);
                self.record_mut(&old).wet = wet;
                self.record_mut(id).wet = 0;
                out.text = format!("마른 시트 교체 · 젖음 {wet}% 천 회수");
            }
            "outfit" => {
                let mut set = BTreeMap::new();
                for (key, r) in self.children(id) {
                    if storage::clothes(&r.kind)
                        && !r.favorite
                        && set.insert(r.kind.clone(), key.clone()).is_some()
                    {
                        return Err("같은 부위의 옷은 한 벌씩만 남기세요".into());
                    }
                }
                if set.contains_key("I09") && self.held().is_some() {
                    return Err("양손에 짐이 있습니다".into());
                }
                let worn = self
                    .records
                    .iter()
                    .filter(|(_, r)| r.owner == Owner::Worn && set.contains_key(&r.kind))
                    .map(|(key, _)| key.clone())
                    .collect::<Vec<_>>();
                for new in set.values() {
                    self.record_mut(new).owner = Owner::Worn;
                }
                for old in worn {
                    if !self.in_bulk(&old) || !self.fits(id, &old) {
                        return Err("착장 교환 공간·즐겨찾기를 확인하세요".into());
                    }
                    self.record_mut(&old).owner = Owner::Inside(id.into());
                }
            }
            "index" => {
                let books = self
                    .children(id)
                    .filter(|(_, v)| matches!(v.kind.as_str(), "I11" | "I12"))
                    .map(|(_, v)| v.description())
                    .collect::<Vec<_>>();
                out.text = if books.is_empty() {
                    "빈 책장입니다".into()
                } else {
                    books.join(" · ")
                };
            }
            "dismantle" | "assemble" => {
                if self.children(id).next().is_some() {
                    return Err("가구를 먼저 비우세요".into());
                }
                let tool = self.ingredient("C02")?;
                let split = verb == "dismantle";
                for part in ["frame", "panel", "hinge"] {
                    let existing = self
                        .records
                        .iter()
                        .find(|(_, r)| r.kind == part && r.origin.as_deref() == Some(id))
                        .map(|(key, _)| key.clone());
                    if split {
                        let key = existing.unwrap_or_else(|| self.grant(part, Owner::Used));
                        let piece = self.record_mut(&key);
                        if piece.owner != Owner::Used {
                            return Err("분리된 부품이 이미 있습니다".into());
                        }
                        piece.origin = Some(id.into());
                        piece.owner = Owner::Pack;
                    } else {
                        let key = existing
                            .filter(|key| self.carried(key) && !self.records[key].favorite)
                            .ok_or_else(|| format!("이 가구의 {} 필요", storage::spec(part).0))?;
                        self.record_mut(&key).owner = Owner::Used;
                    }
                }
                self.record_mut(id).active = split;
                self.use_tool(&tool)?;
                self.learn("설비");
            }
            "insert" => self.record_mut(arg).owner = Owner::Inside(id.into()),
            "eject" => {
                let key = self.children(id).next().ok_or("빈 재생기입니다")?.0.clone();
                self.record_mut(&key).owner = Owner::Pack;
                self.record_mut(id).active = false;
            }
            "volume" => self.record_mut(id).open = !self.records[id].open,
            "empty_media" => return Err("녹음 매체가 필요합니다".into()),
            "play" => {
                let on = !self.records[id].active;
                if on && !self.supplied() {
                    return Err("재생할 전력이 없습니다".into());
                }
                let key = self.children(id).next().ok_or("매체를 넣으세요")?.0.clone();
                if on && self.records[&key].progress == 30 {
                    self.record_mut(&key).progress = 0;
                }
                self.record_mut(id).active = on;
                out.text = if on { "재생 중" } else { "재생 정지" }.into();
            }
            _ => return Err("유효하지 않은 설비 명령입니다".into()),
        }
        Ok(())
    }
}
