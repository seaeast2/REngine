use super::*;

// Display name, dry mass in grams, outer volume in ml.
pub(super) fn spec(kind: &str) -> (&str, u32, u32) {
    match kind {
        "W03" => ("휴대 물병", 100, 1700),
        "W04" => ("운반통", 800, 5000),
        "I01" => ("배낭", 500, 1500),
        "I02" => ("열쇠", 50, 30),
        "I03" => ("종이지도", 80, 100),
        "I04" => ("소형 전지", 50, 60),
        "I05" => ("비옷", 500, 1200),
        "I06" => ("작업복", 550, 900),
        "I07" => ("장화", 800, 1500),
        "I08" => ("장갑", 140, 300),
        "I09" => ("우산", 400, 900),
        "I10" => ("처치팩", 250, 300),
        "I11" => ("안내서", 300, 400),
        "I12" => ("사진과 녹음", 100, 100),
        "I13" => ("포대", 60, 100),
        "I14" => ("침낭", 900, 2400),
        "I15" => ("교환권", 10, 10),
        "E01" => ("충전 전지", 900, 800),
        "E03" => ("손전등", 240, 300),
        "E05" => ("라디오", 200, 300),
        "K01" => ("밀봉 간식", 100, 220),
        "K02" => ("채소", 150, 200),
        "K06" => ("냄비", 350, 900),
        "K09" => ("보존병", 180, 350),
        "K12" => ("수건", 200, 450),
        "K15" => ("청소 세트", 350, 500),
        "C02" => ("도구함", 800, 1000),
        "C03" => ("판재", 450, 700),
        "C04" => ("천 조각", 70, 100),
        "C06" => ("수리 부품", 250, 300),
        "C11" => ("분필", 50, 50),
        "N05" => ("씨앗", 10, 10),
        "N10" => ("사료", 250, 300),
        "N13" | "egg" => ("달걀", 60, 80),
        "V11" | "fuel" => ("연료", 800, 1000),
        "F05" => ("나무 상자", 1500, 9000),
        "filter" => ("필터", 100, 200),
        "soup" => ("수프", 400, 450),
        "compost" => ("퇴비", 120, 150),
        "bolt" => ("고정부품", 60, 40),
        "cord" => ("끈", 50, 40),
        "thread" => ("실", 10, 10),
        "pipe" => ("연결관", 350, 500),
        "fish" => ("생선", 350, 500),
        "dried" => ("건조식", 100, 120),
        "pickle" => ("절임", 300, 350),
        "rubbish" => ("빈 포장", 10, 20),
        "curtain" => ("커튼", 150, 200),
        "rack" => ("수납대", 1450, 1800),
        "anchor" => ("고정점", 160, 100),
        "sign" => ("표식판", 450, 700),
        "jar" => ("옹기", 300, 500),
        "frame" => ("가구 틀", 900, 1500),
        "panel" => ("가구 판", 700, 1000),
        "hinge" => ("가구 경첩", 120, 100),
        _ => ("물품", 200, 250),
    }
}

pub(super) fn is_station(k: &str) -> bool {
    storage(k) > 0
        || matches!(
            k,
            "W01"
                | "W02"
                | "W05"
                | "W12"
                | "W13"
                | "W14"
                | "W15"
                | "W16"
                | "E08"
                | "E09"
                | "E10"
                | "E12"
                | "F08"
                | "F11"
                | "E14"
                | "K05"
                | "K07"
                | "K13"
                | "K14"
                | "K16"
                | "C09"
                | "C12"
                | "C13"
                | "N02"
                | "N04"
                | "N06"
                | "N07"
                | "N08"
                | "N09"
                | "N12"
                | "N13"
                | "N14"
                | "N15"
                | "L07"
                | "L08"
                | "L10"
        )
}

fn storage(kind: &str) -> u32 {
    match kind {
        "I01" => 8000,
        "I13" => 3000,
        "V07" => 4000,
        "K07" | "K10" | "K11" => 6000,
        "F01" | "F02" | "F03" | "F04" | "F05" | "F06" | "F07" | "F12" | "F13" | "F14" | "F15"
        | "K03" | "K04" | "K05" | "K08" | "C01" | "C05" | "C07" | "L04" | "L11" | "rack" => 12000,
        "V03" | "V08" | "V13" => 30000,
        _ => 0,
    }
}

pub(super) fn clothes(kind: &str) -> bool {
    matches!(kind, "I01" | "I05" | "I06" | "I07" | "I08" | "I09" | "I14")
}
fn textile(kind: &str) -> bool {
    matches!(
        kind,
        "I05" | "I06" | "I07" | "I08" | "I09" | "K12" | "C04" | "curtain"
    )
}

fn packable(r: &Record) -> bool {
    r.wet == 0
        && matches!(
            r.kind.as_str(),
            "C03"
                | "C04"
                | "C06"
                | "bolt"
                | "thread"
                | "cord"
                | "filter"
                | "pipe"
                | "N05"
                | "N10"
                | "compost"
        )
}

impl Inventory {
    fn recover_jar(&mut self, id: &str) -> Effect {
        let Some(jar) = self.record_mut(id).origin.take() else {
            return Ok(());
        };
        if !self
            .records
            .get(&jar)
            .is_some_and(|v| v.kind == "K09" && v.owner == Owner::Used)
        {
            return Err("보존병 기록 오류".into());
        }
        self.record_mut(&jar).owner = Owner::Pack;
        self.record_mut(id).open = true;
        Ok(())
    }

    // Traverse ownership only. A descendant of a floor bag is never a carried item.
    pub(super) fn carried(&self, id: &str) -> bool {
        self.in_load(id, true)
    }

    pub(super) fn in_load<'a>(&'a self, mut id: &'a str, accessible: bool) -> bool {
        for _ in 0..self.records.len() {
            match self.records.get(id).map(|r| &r.owner) {
                Some(Owner::Pack | Owner::Hands | Owner::Worn) => return true,
                Some(Owner::Inside(parent)) => {
                    if parent == gear::RING {
                        return true;
                    }
                    if gear::device_slot(parent) {
                        if accessible {
                            return false;
                        }
                        if let Some(radio) = parent.strip_prefix("@cell.radio:") {
                            id = radio;
                            continue;
                        }
                        return true;
                    }
                    if accessible
                        && self
                            .records
                            .get(parent)
                            .is_some_and(|p| p.kind == "I01" && p.active)
                    {
                        return false;
                    }
                    id = parent;
                }
                _ => return false,
            }
        }
        false
    }

    pub(super) fn item_label(&self, id: &str) -> String {
        let r = &self.records[id];
        let mut label = r.description();
        if let Some(extra) = self.food_detail(r) {
            label.push_str(&format!(" · {extra}"));
        }
        if r.kind == "I02" {
            label = self.key_description(id);
            if r.favorite {
                label.push_str(" ★");
            }
        }
        if matches!(
            r.kind.as_str(),
            "W03" | "W04" | "I01" | "I12" | "E01" | "K09" | "I13"
        ) && !r.small
        {
            label.push_str(&format!(" ({id})"));
        }
        if let Some(origin) = &r.origin {
            label.push_str(&format!(" · {origin}"));
        }
        label
    }

    pub(super) fn in_bulk(&self, id: &str) -> bool {
        !self.records[id].favorite
            && !self
                .records
                .values()
                .any(|r| r.favorite && self.nested_in(r, id))
    }

    pub(super) fn limit(&self) -> u32 {
        if self.porter { 12000 } else { 10000 }
    }
    pub(super) fn volume_limit(&self) -> u32 {
        12000 + if self.worn("I01") { 8000 } else { 0 }
    }

    pub(super) fn load(&self) -> (u32, u32) {
        let (mut g, mut ml) = (0, 0);
        for (id, r) in &self.records {
            if !self.in_load(id, false) {
                continue;
            }
            g += r.mass();
            if r.owner == Owner::Pack || self.in_worn_bag(r) {
                ml += r.volume();
            }
        }
        (g, ml)
    }
    fn in_worn_bag(&self, r: &Record) -> bool {
        matches!(&r.owner,Owner::Inside(p) if self.records.get(p).is_some_and(|r|r.owner==Owner::Worn))
    }
    pub fn overloaded(&self) -> bool {
        let (g, v) = self.load();
        g > self.limit() || v > self.volume_limit()
    }

    pub(super) fn children(&self, id: &str) -> impl Iterator<Item = (&String, &Record)> {
        let slot = Owner::Inside(id.into());
        self.records.iter().filter(move |(_, r)| r.owner == slot)
    }

    pub fn seat_blocked(&self, id: &str) -> bool {
        self.children(id).any(|(_, r)| r.volume() >= 2000)
    }

    fn nested_in(&self, item: &Record, parent: &str) -> bool {
        let mut owner = &item.owner;
        for _ in 0..self.records.len() {
            let Owner::Inside(key) = owner else { break };
            if key == parent {
                return true;
            }
            let Some(next) = self.records.get(key) else {
                break;
            };
            owner = &next.owner;
        }
        false
    }

    pub(super) fn fits(&self, parent: &str, id: &str) -> bool {
        let Some(r) = self.records.get(id) else {
            return false;
        };
        if parent == gear::RING {
            return r.kind == "I02" && r.portable;
        }
        if gear::device_slot(parent) {
            return r.kind == "I04" && r.portable;
        }
        let Some(box_) = self.records.get(parent) else {
            return false;
        };
        if !r.portable || box_.owner == Owner::Used {
            return false;
        }
        let mut cursor = parent;
        // A container may never be put inside itself or its descendants.
        for depth in 0..=self.records.len() {
            if id == cursor || depth == self.records.len() {
                return false;
            }
            let Some(ancestor) = self.records.get(cursor) else {
                return false;
            };
            if let Owner::Inside(next) = &ancestor.owner {
                cursor = next
            } else {
                break;
            }
        }
        if r.surface {
            let max = match box_.kind.as_str() {
                "F01" => 5_000,
                "F08" if self.table_fit(parent, id) => u32::MAX,
                "F02" => 2_000,
                _ => return false,
            };
            return r.volume() <= max
                && !self
                    .children(parent)
                    .any(|(key, c)| key.as_str() != id && c.surface);
        }
        if box_.kind == "V03" {
            let grams = self
                .records
                .iter()
                .filter(|(key, item)| {
                    key.as_str() == id || self.nested_in(item, parent) || self.nested_in(item, id)
                })
                .map(|(_, item)| u64::from(item.mass()))
                .sum::<u64>();
            if grams > 25000 {
                return false;
            }
        }
        let space = match box_.kind.as_str() {
            "W13" if r.kind == "filter" => 2000,
            "C09" => 20000,
            "K16" if r.kind == "compost" || r.spoiled() => 5000,
            "F06" | "F15" if box_.active => return false,
            "F04"
                if self.matches_lock(parent, id)
                    || self.records.iter().any(|(key, v)| {
                        v.kind == "I02" && self.matches_lock(parent, key) && self.nested_in(v, id)
                    }) =>
            {
                return false;
            }
            "E10" if r.kind == "E01" => 800,
            "E12" if r.kind == "I12" => 100,
            "K06" if r.kind == "soup" => 2 * spec("soup").2,
            "K07" if !r.food() => return false,
            "K10" | "K11" if !textile(&r.kind) => return false,
            "K08" if !r.food() && !textile(&r.kind) => return false,
            "I13"
                if storage(&r.kind) > 0 || self.children(parent).any(|(_, c)| c.kind != r.kind) =>
            {
                return false;
            }
            "I01" if r.kind == "W04" || r.kind == "W03" && r.open => return false,
            _ => storage(&box_.kind),
        };
        let used = self
            .children(parent)
            .filter(|(key, child)| key.as_str() != id && !child.surface)
            .map(|(_, c)| c.volume())
            .sum::<u32>();
        used + r.volume() <= space
    }

    pub(super) fn personal_options(&self, out: &mut Vec<Choice>) {
        if self.held().is_some() {
            out.push(action("drop", "양손 짐 내려놓기", 30, 1))
        }
        self.bottle_options(out);
        let mut extras = vec![];
        for (key, r) in &self.records {
            if !self.carried(key) {
                continue;
            }
            let k = r.kind.as_str();
            let label = self.item_label(key);
            match k {
                "K01" if r.charge > 0 => out.push(action(
                    format!("eat:{key}"),
                    format!("{label} 한 번 먹기"),
                    120,
                    1,
                )),
                "K12" => {
                    if r.wet < 100 {
                        out.push(action(
                            format!("wipe:{key}"),
                            format!("물기 닦기 · 흡수 가능 {}%", (100 - r.wet).min(50)),
                            120,
                            1,
                        ))
                    }
                    if r.wet > 20 {
                        out.push(action(
                            format!("wring:{key}"),
                            "수건 짜기 · 젖음 20%로",
                            120,
                            1,
                        ))
                    }
                }
                "I10" => out.push(action(
                    format!("heal:{key}"),
                    "처치팩 사용 · 생명 +20",
                    240,
                    1,
                )),
                "I11" => out.push(action(
                    format!("read:{key}"),
                    format!(
                        "{label} {}",
                        if r.progress < 4 {
                            "다음 장 읽기"
                        } else {
                            "다시 읽기"
                        }
                    ),
                    300,
                    0,
                )),
                "I12" => out.push(action(
                    format!("read:{key}"),
                    format!("{label} 조사"),
                    120,
                    0,
                )),
                "I01" => out.push(action(
                    format!("zip:{key}"),
                    format!(
                        "{label} {} · {}개",
                        if r.active { "열기" } else { "닫기" },
                        self.children(key).count()
                    ),
                    60,
                    1,
                )),
                "I02" => {
                    let (command, description) = if matches!(&r.owner,Owner::Inside(p) if p==gear::RING)
                    {
                        ("unring", "고리에서 빼기")
                    } else {
                        ("ring", "고리에 걸기")
                    };
                    extras.push(action(
                        format!("{command}:{key}"),
                        format!("{label} · {description}"),
                        30,
                        1,
                    ));
                    extras.push(action(
                        format!("tag_key:{key}"),
                        format!(
                            "{label} · 이름표 {}",
                            ["빨강", "파랑", "노랑", "초록", "떼기"][r.charge.min(4) as usize]
                        ),
                        30,
                        0,
                    ));
                }
                "W03" if r.owner == Owner::Pack => extras.push(action(
                    format!("cap:{key}"),
                    format!("{label} 뚜껑 {}", if r.open { "닫기" } else { "열기" }),
                    15,
                    0,
                )),
                _ if r.food() && !r.spoiled() && r.thaw >= 30 => out.push(action(
                    format!("eat:{key}"),
                    format!("{label} 먹기"),
                    120,
                    1,
                )),
                _ => (),
            }
            if k == "K06" && r.active && self.children(key).next().is_none() {
                out.push(action(
                    format!("rinse:{key}"),
                    "냄비 세척 · 물 250mL",
                    120,
                    1,
                ));
            }
            if k == "pickle" && r.origin.is_some() {
                out.push(action(
                    format!("unseal:{key}"),
                    "절임 개봉 · 빈 병 회수",
                    180,
                    1,
                ));
            }
            if clothes(k) {
                let (verb, text) = if r.owner == Owner::Worn {
                    ("remove", "벗기")
                } else {
                    ("wear", "착용")
                };
                out.push(action(
                    format!("{verb}:{key}"),
                    format!("{label} {text}"),
                    60,
                    1,
                ))
            }
            if !key.starts_with('@') && r.owner != Owner::Hands {
                // Dropping a bag keeps its full ownership tree unchanged.
                let drop = action(format!("drop:{key}"), format!("{label} 내려놓기"), 30, 1);
                extras.push(if !self.in_bulk(key) {
                    drop.warning()
                } else {
                    drop
                })
            }
            if r.owner == Owner::Pack
                && storage(k) == 0
                && self
                    .records
                    .values()
                    .any(|p| p.kind == "I01" && p.owner == Owner::Worn && !p.active)
            {
                extras.push(action(
                    format!("bag:{key}"),
                    format!("{label} 배낭 안에 넣기"),
                    30,
                    1,
                ));
            }
            if matches!(&r.owner, Owner::Inside(p) if p!=gear::RING) {
                extras.push(action(
                    format!("unbag:{key}"),
                    format!("{label} 꺼내기"),
                    30,
                    1,
                ));
            }
            if k == "I13" {
                let count = self.children(key).count();
                let mut kinds = std::collections::BTreeSet::new();
                for v in self
                    .records
                    .values()
                    .filter(|v| v.owner == Owner::Pack && !v.favorite && packable(v))
                {
                    if kinds.insert(v.kind.as_str()) {
                        extras.push(action(
                            format!("bundle:{}:{key}", v.kind),
                            format!("{} 한 종류 포장", v.name()),
                            120,
                            1,
                        ));
                    }
                }
                if count > 0 {
                    extras.push(action(
                        format!("unpack:{key}"),
                        format!("포대 풀기 · {count}개"),
                        120,
                        1,
                    ))
                } else if !kinds.is_empty() {
                    extras.push(action(format!("pack:{key}"), "같은 재료 포장", 120, 1));
                }
            }
            extras.push(action(
                format!("details:{key}"),
                format!("{label} 상태 살피기"),
                15,
                0,
            ));
            extras.push(action(
                format!("favorite:{key}"),
                format!("{label} 즐겨찾기 전환"),
                1,
                0,
            ));
        }
        self.portion_options(out);
        out.extend(extras);
    }

    pub(super) fn storage_options(&self, id: &str, out: &mut Vec<Choice>) {
        let r = &self.records[id];
        if matches!(r.kind.as_str(), "F01" | "F02" | "F08") {
            if let Some((key, _)) = self.children(id).find(|(_, c)| c.surface) {
                out.push(action(
                    format!("lift:{key}"),
                    format!("상판 · {} 들기", self.item_label(key)),
                    30,
                    1,
                ));
            } else {
                for (key, _) in self
                    .records
                    .iter()
                    .filter(|(_, v)| v.owner == Owner::Hands)
                    .chain(self.records.iter().filter(|(_, v)| v.owner == Owner::Pack))
                {
                    if r.kind == "F08" && !self.table_fit(id, key) {
                        continue;
                    }
                    out.push(action(
                        format!("place:{key}"),
                        format!("상판에 {} 놓기", self.item_label(key)),
                        30,
                        1,
                    ));
                }
            }
        }
        if r.kind == "F04" {
            out.push(action(
                "locker",
                format!("사물함 대조 · {}", self.lock_hint(id)),
                30,
                0,
            ));
        }
        if r.kind == "F06" {
            if r.active || !r.open && self.children(id).next().is_none() {
                out.push(action(
                    "fold",
                    if r.active {
                        "상자 다시 펴기"
                    } else {
                        "빈 상자 접기"
                    },
                    60,
                    1,
                ));
            }
            if r.active {
                return;
            }
        }
        if storage(&r.kind) == 0 || r.kind == "F15" && r.active {
            return;
        }
        if !r.open {
            let (label, ticks, noise) = match r.kind.as_str() {
                "F04" => ("열쇠로 사물함 열기", 60, 2),
                "F06" if !r.discovered => ("포장 테이프 풀기", 60, 1),
                "F07" => ("수거함 뒤지기", 180, 2),
                "F14" => ("마루 밑 수색", 240, 2),
                "K10" => ("세탁기 열기", 120, 2),
                "F05" => ("상자 열기", 120, 2),
                "F01" => ("안쪽 수색", 120, 1),
                "F02" => ("진열대 1번 칸 수색", 60, 1),
                "F03" => ("선반 1번 칸 수색", 120, 1),
                _ => ("수납 열기", 60, 1),
            };
            out.insert(0, action("open", label, ticks, noise));
            if r.kind == "F05" && self.children(id).next().is_none() {
                out.push(action("pickup", "빈 상자 들기", 120, 2))
            }
            return;
        }
        self.shelf_choices(id, out);
        let count = self
            .children(id)
            .filter(|(key, r)| self.on_shelf(id, r) && self.in_bulk(key))
            .count() as u32;
        if count > 0 {
            out.push(action("all", format!("모두 꺼내기 · {count}개"), 30, 1).repeated(count))
        }
        for (key, _) in self.children(id).filter(|(_, v)| self.on_shelf(id, v)) {
            out.push(action(
                format!("take:{key}"),
                format!("{} 꺼내기", self.item_label(key)),
                30,
                1,
            ));
        }
        if r.kind == "F07" {
            for (key, _) in self.children(id) {
                if self.in_bulk(key)
                    && self.records[key].origin.is_none()
                    && !self.cell_attached_to(key)
                    && self.children(key).next().is_none()
                    && !matches!(key.as_str(), "@bag" | "@personal" | "@map")
                {
                    out.push(
                        action(
                            format!("bin:{key}"),
                            format!("{} 영구 폐기", self.item_label(key)),
                            180,
                            2,
                        )
                        .warning(),
                    );
                }
            }
        }
        let stored = self
            .children(id)
            .filter(|(_, r)| self.on_shelf(id, r))
            .map(|(_, r)| r.volume())
            .sum::<u32>();
        out.push(action(
            "close",
            if r.shelves() > 0 {
                format!("{}번 칸 닫기 · {stored}mL", r.selected_shelf() + 1)
            } else {
                format!("닫기 · {stored}/{}mL", storage(&r.kind))
            },
            30,
            1,
        ));
        let n = self
            .records
            .iter()
            .filter(|(key, r)| r.owner == Owner::Pack && self.in_bulk(key) && self.fits(id, key))
            .count() as u32;
        if n > 0 {
            out.push(action("store", "즐겨찾기 제외 모두 넣기", 30, 1).repeated(n))
        }
        for (key, r) in &self.records {
            if matches!(r.owner, Owner::Hands | Owner::Pack) {
                out.push(action(
                    format!("put:{key}"),
                    format!("{} 보관", self.item_label(key)),
                    30,
                    1,
                ));
            }
        }
    }

    pub(super) fn storage_action(
        &mut self,
        id: &str,
        verb: &str,
        arg: &str,
        wet: f32,
        out: &mut Outcome,
    ) -> Effect {
        match verb {
            "pickup" | "take" | "all" | "lift" => {
                let key = match verb {
                    "pickup" => id.to_string(),
                    "all" => self
                        .children(id)
                        .find(|(key, r)| self.on_shelf(id, r) && self.in_bulk(key))
                        .map(|(id, _)| id.clone())
                        .ok_or("수납이 비었습니다")?,
                    _ => arg.into(),
                };
                let r = &self.records[&key];
                let owner = if matches!(r.kind.as_str(), "W04" | "F05") {
                    if r.kind == "F05" && self.children(&key).next().is_some() {
                        return Err("내용물을 먼저 꺼내세요".into());
                    }
                    if self.held().is_some() || self.worn("I09") {
                        return Err("두 손을 먼저 비우세요".into());
                    }
                    Owner::Hands
                } else {
                    Owner::Pack
                };
                self.number_key(&key);
                out.text = format!("{} 획득", self.item_label(&key));
                self.record_mut(&key).surface = false;
                self.record_mut(&key).shelf = 0;
                self.record_mut(&key).owner = owner;
            }
            "drop" => {
                let key = if arg.is_empty() {
                    self.held_id().ok_or("빈손입니다")?
                } else {
                    arg
                }
                .to_string();
                self.record_mut(&key).owner = Owner::World;
                out.dropped = Some(key);
            }
            "place" => {
                self.record_mut(arg).surface = true;
                if !self.fits(id, arg) {
                    return Err("상판에 맞지 않거나 이미 물건이 있습니다".into());
                }
                self.record_mut(arg).owner = Owner::Inside(id.into());
            }
            "bin" => {
                self.record_mut(arg).owner = Owner::Used;
                out.text = "폐기 확정".into();
            }
            "fold" => {
                let carton = self.record_mut(id);
                if carton.wet > 0 {
                    return Err("젖은 상자는 마른 뒤 접으세요".into());
                }
                carton.active = !carton.active;
            }
            "zip" => self.record_mut(arg).active = !self.records[arg].active,
            "tag_key" => {
                self.number_key(arg);
                let key = self.record_mut(arg);
                key.charge = (key.charge + 1) % 5;
                out.text = self.item_label(arg);
            }
            "ring" => self.record_mut(arg).owner = Owner::Inside(gear::RING.into()),
            "unring" => self.record_mut(arg).owner = Owner::Pack,
            "locker" => {
                out.text = if self.record_lock(id) {
                    self.lock_hint(id)
                } else {
                    "사물함 · 맞는 열쇠 없음".into()
                };
            }
            "shelf" => self.select_shelf(id, arg.parse().map_err(|_| "선반 칸 오류")?, out)?,
            "details" | "examine" => {
                let target = if verb == "examine" { id } else { arg };
                let r = &self.records[target];
                out.text = format!(
                    "{} · {}g · {}mL",
                    self.item_label(target),
                    r.mass(),
                    r.volume()
                );
                if r.food() {
                    out.text.push_str(&format!(" · 경과 {}분", r.age / 1200));
                }
            }
            "put" | "store" | "bag" => {
                let container = if verb == "bag" {
                    self.records
                        .iter()
                        .find(|(_, r)| r.kind == "I01" && r.owner == Owner::Worn)
                        .map(|(k, _)| k.clone())
                        .ok_or("배낭이 없습니다")?
                } else {
                    id.into()
                };
                let key = if verb == "store" {
                    self.records
                        .iter()
                        .find(|(key, r)| {
                            r.owner == Owner::Pack
                                && self.in_bulk(key)
                                && self.fits(&container, key)
                        })
                        .map(|(k, _)| k.clone())
                        .ok_or("옮길 물건이 없습니다")?
                } else {
                    arg.to_string()
                };
                if !self.fits(&container, &key) {
                    return Err("수납 종류와 남은 공간을 확인하세요".into());
                }
                out.text = format!("{} 보관", self.item_label(&key));
                let shelf = self.records[&container].selected_shelf();
                self.record_mut(&key).shelf = shelf;
                self.record_mut(&key).owner = Owner::Inside(container);
            }
            "open" | "close" => {
                if self.records[id].kind == "F04" && !self.record_lock(id) {
                    return Err("이 사물함과 번호가 맞는 열쇠가 필요합니다".into());
                }
                if self.records[id].kind == "F14"
                    && !self
                        .records
                        .values()
                        .any(|r| r.kind == "I12" && r.discovered)
                {
                    return Err("기록에서 단서를 찾으세요".into());
                }
                let r = self.record_mut(id);
                r.open = verb == "open";
                if r.open && matches!(r.kind.as_str(), "K07" | "K10" | "K11") {
                    r.active = false;
                    r.progress = 0;
                }
                if !r.discovered {
                    r.discovered = true;
                    self.learn("탐색")
                }
                if verb == "open" && self.records[id].shelves() > 0 {
                    self.select_shelf(id, 1, out)?;
                }
            }
            "wear" => {
                if self.records[arg].kind == "I09" && self.held().is_some() {
                    return Err("양손 짐을 먼저 내려놓으세요".into());
                }
                if self.worn(&self.records[arg].kind) {
                    return Err("같은 부위의 옷부터 벗으세요".into());
                }
                self.record_mut(arg).owner = Owner::Worn
            }
            "remove" | "unbag" => self.record_mut(arg).owner = Owner::Pack,
            "rinse" => {
                self.consume_water(250, false)?;
                self.record_mut(arg).active = false;
            }
            "unseal" => self.recover_jar(arg)?,
            "eat" => {
                if self.records[arg].kind == "pickle" {
                    self.recover_jar(arg)?;
                }
                let r = self.record_mut(arg);
                if r.kind == "K01" {
                    r.charge -= 1;
                    out.hunger = -15.;
                    if r.charge == 0 {
                        r.owner = Owner::Used;
                        self.grant("rubbish", Owner::Pack);
                    }
                } else {
                    out.hunger = if r.kind == "soup" { -40. } else { -15. };
                    r.owner = Owner::Used;
                }
            }
            "wipe" => {
                let r = self.record_mut(arg);
                let amount = (100 - r.wet).min(50).min(wet.floor().clamp(0., 100.) as u8);
                if amount == 0 {
                    return Err("닦을 물기가 없습니다".into());
                }
                out.text = format!("물기 {amount}% 흡수 · 수건 젖음 {}%", r.wet + amount);
                r.wet += amount;
                out.wet = -(amount as f32)
            }
            "wring" => self.record_mut(arg).wet = 20,
            "heal" => {
                self.record_mut(arg).owner = Owner::Used;
                out.health = 20;
            }
            "read" => {
                let record = self.record_mut(arg);
                if record.kind == "I11" {
                    record.progress = (record.progress + 1).min(4);
                    out.text = format!(
                        "안내서 {}/4장 · {}",
                        record.progress,
                        [
                            "설비 전력 확인",
                            "급수의 수질 구분",
                            "냉장고 문 닫기",
                            "정비 도구 점검"
                        ][record.progress as usize - 1]
                    );
                    if record.progress == 4 && !record.discovered {
                        record.discovered = true;
                        self.learn("설비");
                    }
                } else {
                    if !record.discovered {
                        record.discovered = true;
                        self.learn("탐색");
                    }
                    out.text = "기록 확인 · 마루 밑 수납칸에 대한 단서".into()
                }
            }
            "favorite" => {
                let r = self.record_mut(arg);
                r.favorite = !r.favorite;
            }
            "pack" | "bundle" => {
                let (kind, arg) = if verb == "bundle" {
                    arg.split_once(':').ok_or("포대 선택 오류")?
                } else {
                    ("", arg)
                };
                let before = self.children(arg).count();
                let keys = self
                    .records
                    .iter()
                    .filter(|(_, r)| {
                        r.owner == Owner::Pack
                            && !r.favorite
                            && packable(r)
                            && (kind.is_empty() || r.kind == kind)
                    })
                    .map(|(k, _)| k.clone())
                    .collect::<Vec<_>>();
                for k in keys {
                    if self.fits(arg, &k) {
                        self.record_mut(&k).owner = Owner::Inside(arg.into())
                    }
                }
                if self.children(arg).count() == before {
                    return Err("포장할 품목이 없습니다".into());
                }
            }
            "unpack" => {
                for r in self.records.values_mut() {
                    if r.owner == Owner::Inside(arg.into()) {
                        r.owner = Owner::Pack
                    }
                }
            }
            "inspect" => {}
            _ => return Err("유효하지 않은 수납 명령".into()),
        }
        Ok(())
    }
}
