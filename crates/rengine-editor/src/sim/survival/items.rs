//! Inventory and the persistent resource ledger for the port.
//! Actor IDs are immutable. Only a record's owner moves between world, hands and storage.
use crate::model::Actor;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod duty;
mod economy;
mod forage;
mod gear;
mod household;
mod production;
mod shelves;
mod storage;
mod water;
mod workshop;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub code: String,
    pub label: String,
    pub ticks: u32,
    pub units: u32,
    pub noise: u8,
    pub confirm: bool,
}

fn action(code: impl Into<String>, label: impl Into<String>, ticks: u32, noise: u8) -> Choice {
    Choice {
        code: code.into(),
        label: label.into(),
        ticks,
        units: 1,
        noise,
        confirm: false,
    }
}

impl Choice {
    fn repeated(mut self, n: u32) -> Self {
        self.units = n;
        self
    }
    fn warning(mut self) -> Self {
        self.confirm = true;
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub text: String,
    pub thirst: f32,
    pub hunger: f32,
    pub wet: f32,
    pub health: i32,
    pub dropped: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Owner {
    World,
    Pack,
    Hands,
    Worn,
    Inside(String),
    Used,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    kind: String,
    owner: Owner,
    portable: bool,
    small: bool,
    favorite: bool,
    open: bool,
    discovered: bool,
    active: bool,
    liquid: water::Liquid,
    charge: u32,
    wear: u8,
    wet: u8,
    // Units are 1/1200 min, exact for a 60-minute thaw and 1, 1/4, 1/20 coefficients.
    age: u64,
    thaw: u8,
    progress: u32,
    #[serde(default)]
    surface: bool,
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    cell_ticks: Option<u32>,
    #[serde(default)]
    shelf: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Inventory {
    records: BTreeMap<String, Record>,
    serial: u64,
    elapsed: u64,
    grid: bool,
    porter: bool,
    #[serde(default)]
    duty: Option<duty::Duty>,
    #[serde(default)]
    sites: BTreeMap<String, forage::Ground>,
    #[serde(default)]
    bored: bool,
    #[serde(default)]
    half_credit: BTreeSet<String>,
    rain: bool,
    quiet: u8,
    #[serde(default)]
    last_pen_clean: Option<u64>,
    skills: BTreeMap<String, u32>,
    plots: BTreeMap<String, economy::Plot>,
    #[serde(default)]
    gear: gear::Gear,
    #[serde(default)]
    layout: shelves::Layout,
    #[serde(default)]
    production: production::Production,
}

type Effect = Result<(), String>;

impl Record {
    fn new(kind: &str, owner: Owner, portable: bool) -> Self {
        let mut obj = Self {
            kind: kind.into(),
            owner,
            portable,
            small: false,
            favorite: false,
            open: false,
            discovered: false,
            active: false,
            liquid: Default::default(),
            charge: match kind {
                "E01" => 90,
                "I04" => 180,
                "K01" => 2,
                "N09" => 4,
                "E09" => 120,
                "C11" => 5,
                _ => 0,
            },
            wear: 0,
            wet: 0,
            age: 0,
            thaw: 60,
            progress: 0,
            surface: false,
            origin: None,
            cell_ticks: None,
            shelf: 0,
        };
        match kind {
            "W01" => obj.liquid.safe = 8000,
            "W05" => {
                obj.liquid.raw = 2000;
                obj.open = true;
            }
            "W16" => obj.liquid.salt = 10000,
            "K03" | "K04" => obj.thaw = 0,
            "I06" => obj.wear = 25,
            _ => (),
        }
        obj
    }

    fn name(&self) -> &str {
        if self.dried() {
            "건조식"
        } else {
            storage::spec(&self.kind).0
        }
    }
    fn volume(&self) -> u32 {
        if self.small {
            600
        } else {
            storage::spec(&self.kind).2
        }
    }
    fn mass(&self) -> u32 {
        storage::spec(&self.kind).1 + self.liquid.total() + u32::from(self.wet) * 2
    }
    fn food(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "K02" | "soup" | "fish" | "egg" | "dried" | "pickle"
        )
    }
    fn dried(&self) -> bool {
        matches!(self.kind.as_str(), "K02" | "fish") && self.progress >= 180
    }
    fn life(&self) -> u64 {
        let limit = match self.kind.as_str() {
            _ if self.dried() => 10080,
            "soup" | "fish" => 720,
            "pickle" if self.open => 1440,
            "dried" | "pickle" => 10080,
            "egg" => 4320,
            _ => 1440,
        };
        limit * 1200
    }
    fn spoiled(&self) -> bool {
        self.food() && self.age >= self.life()
    }
    fn description(&self) -> String {
        let mut s = self.name().to_owned();
        if self.kind == "W03" && self.capacity() == 500 {
            s = "개인 병".into()
        }
        if self.capacity() > 0 {
            s.push_str(&format!(
                " {} {}/{}mL",
                self.liquid.quality(),
                self.liquid.total(),
                self.capacity()
            ));
        }
        if self.kind == "I04" {
            let ticks = self.remaining();
            s.push_str(&format!(" {}분 {:02}초", ticks / 60, ticks % 60));
        } else if matches!(self.kind.as_str(), "E01" | "K01") {
            s.push_str(&format!(" ×{}", self.charge));
        }
        match self.kind.as_str() {
            "I01" if self.active => s.push_str(" (닫힘)"),
            "I11" => s.push_str(&format!(" {}/4장", self.progress)),
            "I12" => s.push_str(&format!(" {}/30분", self.progress)),
            "C02" => s.push_str(&format!(" {}회 사용", self.progress)),
            "C11" => s.push_str(&format!(" {}회 남음", self.charge)),
            "W03" if self.open => s.push_str(" (열림)"),
            "K02" if self.discovered => s.push_str(" (손질)"),
            "K06" if self.active => s.push_str(" (세척 필요)"),
            _ => (),
        }
        if self.spoiled() {
            s.push_str(" (상함)")
        } else if self.food() && self.thaw < 30 {
            s.push_str(&format!(" (해동 {}/30)", self.thaw))
        } else if self.food() && !self.dried() && self.progress > 0 {
            s.push_str(&format!(" (건조 {}/180)", self.progress))
        }
        if self.wet > 0 {
            s.push_str(&format!(" 젖음 {}%", self.wet))
        }
        if self.wear > 0 {
            s.push_str(&format!(" 내구도 {}%", 100 - self.wear))
        }
        if self.favorite {
            s.push_str(" ★")
        }
        s
    }
}

impl Inventory {
    pub fn tune_stock(&mut self, ml: u32) {
        for r in self.records.values_mut().filter(|r| r.kind == "W01") {
            r.liquid.safe = ml.min(8000);
        }
    }
    pub fn new(actors: &[Actor]) -> Self {
        let mut inv = Self {
            grid: true,
            ..Self::default()
        };
        for (id, kind, owner) in [
            ("@personal", "W03", Owner::Pack),
            ("@bag", "I01", Owner::Worn),
            ("@map", "I03", Owner::Pack),
        ] {
            inv.records
                .insert(id.into(), Record::new(kind, owner, true));
        }
        inv.record_mut("@personal").liquid.safe = 500;
        inv.record_mut("@personal").small = true;
        for actor in actors {
            let Some(kind) = actor.tags.first() else {
                continue;
            };
            let portable = actor.tags.iter().any(|t| t == "item") || kind == "F05";
            if !portable && !storage::is_station(kind) {
                continue;
            }
            let owner = actor
                .tags
                .iter()
                .find_map(|tag| tag.strip_prefix("inside:"))
                .map_or(Owner::World, |id| Owner::Inside(id.into()));
            let mut object = Record::new(kind, owner, portable);
            if let Some(shelf) = actor.tags.iter().find_map(|tag| tag.strip_prefix("shelf:")) {
                object.shelf = shelf
                    .parse::<u8>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .unwrap_or(u8::MAX);
            }
            inv.records.insert(actor.id.clone(), object);
            let stock: &[&str] = match kind.as_str() {
                "F04" => &["W03"],
                "F13" => &["I11", "I12"],
                "F14" => &["I15"],
                "C01" => &[
                    "C03", "C03", "C03", "bolt", "bolt", "bolt", "cord", "cord", "pipe", "filter",
                    "fuel",
                ],
                "C05" => &["C04", "C04", "C04", "thread", "thread"],
                "K05" => &["K02", "K02"],
                "W13" => &["filter", "filter", "filter"],
                "K16" => &["compost"],
                "N06" | "N07" => {
                    inv.plots
                        .insert(actor.id.clone(), economy::Plot::new(kind == "N07"));
                    &[]
                }
                _ => &[],
            };
            for item in stock {
                inv.grant(item, Owner::Inside(actor.id.clone()));
            }
        }
        inv.restore_layout(actors);
        inv.connect_production(actors);
        inv
    }

    fn grant(&mut self, kind: &str, owner: Owner) -> String {
        self.serial += 1;
        let id = format!("@{}", self.serial);
        self.records
            .insert(id.clone(), Record::new(kind, owner, true));
        id
    }

    fn record_mut(&mut self, id: &str) -> &mut Record {
        self.records.get_mut(id).expect("previously checked item")
    }

    pub fn available(&self, id: &str) -> bool {
        self.records.get(id).is_none_or(|r| r.owner == Owner::World)
    }

    pub fn held_id(&self) -> Option<&str> {
        self.records
            .iter()
            .find(|(_, r)| r.owner == Owner::Hands)
            .map(|(id, _)| id.as_str())
    }

    pub fn held(&self) -> Option<&str> {
        self.held_id().map(|id| self.records[id].kind.as_str())
    }

    pub fn worn(&self, kind: &str) -> bool {
        self.records
            .values()
            .any(|r| r.kind == kind && r.owner == Owner::Worn)
    }

    pub fn has(&self, kind: &str) -> bool {
        self.records
            .iter()
            .any(|(id, r)| r.kind == kind && self.carried(id))
    }

    pub fn power(&self) -> u32 {
        self.records
            .iter()
            .filter(|(id, r)| r.kind == "E01" && self.carried(id))
            .map(|(_, r)| r.charge)
            .max()
            .unwrap_or(0)
    }

    pub fn spend(&mut self, n: u32) -> bool {
        if n == 0 {
            return true;
        }
        let Some(id) = self
            .records
            .iter()
            .find(|(id, r)| r.kind == "E01" && r.charge >= n && self.carried(id))
            .map(|(id, _)| id.clone())
        else {
            return false;
        };
        self.record_mut(&id).charge -= n;
        true
    }

    pub fn list(&self) -> Vec<String> {
        let (grams, volume) = self.load();
        let mut lines = vec![format!(
            "짐 {:.2}/{:.0}kg · {:.1}/{:.0}L",
            grams as f32 / 1000.,
            self.limit() as f32 / 1000.,
            volume as f32 / 1000.,
            self.volume_limit() as f32 / 1000.
        )];
        for (id, r) in &self.records {
            if self.carried(id) {
                let prefix = match r.owner {
                    Owner::Hands => "양손 ",
                    Owner::Worn => "착용 ",
                    Owner::Inside(_) => "└ ",
                    _ => "",
                };
                lines.push(format!("{prefix}{}", self.item_label(id)));
            }
        }
        if !self.skills.is_empty() {
            lines.push(
                self.skills
                    .iter()
                    .map(|(name, &count)| {
                        let level = [5, 12, 24].into_iter().filter(|&n| count >= n).count();
                        format!("{name} {level}단계({count})")
                    })
                    .collect::<Vec<_>>()
                    .join(" · "),
            );
        }
        lines
    }

    pub fn set_bored(&mut self, value: bool) {
        self.bored = value;
    }

    fn learn(&mut self, name: &str) {
        if self.bored && !self.half_credit.remove(name) {
            self.half_credit.insert(name.to_owned());
            return;
        }
        let count = self.skills.entry(name.to_owned()).or_default();
        *count = count.saturating_add(1);
    }

    pub fn options(&self, id: &str, kind: &str) -> Vec<Choice> {
        let mut choices = vec![];
        if id.is_empty() && kind.is_empty() {
            self.personal_options(&mut choices);
            return choices;
        }
        let Some(r) = self.records.get(id) else {
            return choices;
        };
        if r.kind != kind || r.owner != Owner::World || !self.discoverable(id) {
            return choices;
        }
        if r.portable && kind != "F05" {
            choices.push(action(
                "pickup",
                format!(
                    "{} 줍기",
                    if r.food() {
                        self.item_label(id)
                    } else {
                        r.description()
                    }
                ),
                if kind == "W04" { 60 } else { 30 },
                1,
            ));
            choices.push(action("examine", "물건 상태·질량 살피기", 30, 0));
            return choices;
        }
        self.water_options(id, &mut choices);
        self.storage_options(id, &mut choices);
        self.facility_options(id, &mut choices);
        self.household_options(id, &mut choices);
        self.workshop_options(id, &mut choices);
        choices
    }

    #[cfg(test)]
    pub fn apply(&mut self, id: &str, kind: &str, code: &str) -> Result<Outcome, String> {
        self.apply_with_wet(id, kind, code, 100.)
    }

    /// Each call commits one timed unit. Errors discard *all* tentative changes,
    /// including a recipe's inputs, output IDs, skill credit and power use.
    pub fn apply_with_wet(
        &mut self,
        id: &str,
        kind: &str,
        code: &str,
        wet: f32,
    ) -> Result<Outcome, String> {
        let choice = self
            .options(id, kind)
            .into_iter()
            .find(|c| c.code == code)
            .ok_or_else(|| "이제 할 수 없는 행동입니다".to_owned())?;
        let mut result = Outcome {
            text: choice.label,
            ..Default::default()
        };
        let mut next = self.clone();
        let (verb, arg) = code.split_once(':').unwrap_or((code, ""));
        match verb {
            "fill" | "pour" | "refill" | "drink" | "drain" | "filter" | "decant" | "personal"
            | "valve" | "rain" | "tap" | "cap" | "draw" | "deposit" | "draw_all"
            | "deposit_all" => next.water_action(id, verb, arg, &mut result)?,
            "pickup" | "drop" | "take" | "put" | "all" | "store" | "open" | "close" | "wear"
            | "remove" | "eat" | "wipe" | "wring" | "heal" | "favorite" | "read" | "bag"
            | "unbag" | "inspect" | "unpack" | "pack" | "place" | "lift" | "zip" | "examine"
            | "ring" | "unring" | "shelf" | "tag_key" | "details" | "bin" | "fold" | "locker"
            | "bundle" | "rinse" | "unseal" => {
                next.storage_action(id, verb, arg, wet, &mut result)?
            }
            _ => next.facility_action(id, verb, arg, &mut result)?,
        }
        let (g, v) = next.load();
        let (old_g, old_v) = self.load();
        if g > next.limit() && g > old_g {
            return Err("짐이 무겁습니다. 물건을 꺼내세요".into());
        }
        if v > next.volume_limit() && (v > old_v || next.volume_limit() < self.volume_limit()) {
            return Err("수납 공간이 부족합니다".into());
        }
        *self = next;
        Ok(result)
    }

    pub fn validate(&self, actors: &[Actor]) -> Result<(), String> {
        let initial = Self::new(actors);
        self.validate_production(actors)?;
        self.validate_gear(&initial)?;
        self.validate_layout(&initial)?;
        if self.sites != initial.sites
            || self
                .duty
                .is_some_and(|role| self.porter != (role == duty::Duty::Porter))
        {
            return Err("채집지 또는 직무 정보 오류".into());
        }
        if initial.records.iter().any(|(id, base)| {
            self.records
                .get(id)
                .is_none_or(|r| r.kind != base.kind || r.portable != base.portable)
        }) {
            return Err("기존 물품 또는 시설 정보가 일치하지 않습니다".into());
        }
        if self.serial == u64::MAX
            || self.serial < initial.serial
            || self.serial - initial.serial
                != self.records.len().saturating_sub(
                    initial.records.len() + usize::from(self.records.contains_key(gear::STARTER)),
                ) as u64
        {
            return Err("저장된 물품 번호가 잘못되었습니다".into());
        }
        let mut hands = 0;
        for (id, r) in &self.records {
            if id != gear::STARTER
                && !initial.records.contains_key(id)
                && (!r.portable
                    || id
                        .strip_prefix('@')
                        .and_then(|x| x.parse::<u64>().ok())
                        .is_none_or(|n| {
                            n <= initial.serial || n > self.serial || format!("@{n}") != *id
                        }))
            {
                return Err(format!("알 수 없는 물품 {id}"));
            }
            if !r.portable && r.owner != Owner::World
                || id.starts_with('@') && r.owner == Owner::World
            {
                return Err(format!("잘못된 물품 위치 {id}"));
            }
            if r.surface && !matches!(r.owner, Owner::Inside(_))
                || r.owner == Owner::Hands && !matches!(r.kind.as_str(), "W04" | "F05")
                || r.owner == Owner::Worn
                    && (!storage::clothes(&r.kind)
                        || self
                            .records
                            .values()
                            .filter(|other| other.kind == r.kind && other.owner == Owner::Worn)
                            .count()
                            != 1)
                || matches!(r.kind.as_str(), "W04" | "F05")
                    && matches!(r.owner, Owner::Pack | Owner::Worn)
                || r.kind == "F05" && r.owner == Owner::Hands && self.children(id).next().is_some()
                || r.kind == "I11" && r.progress > 4
                || r.kind == "I12" && r.progress > 30
                || r.kind == "E12" && r.active && self.children(id).next().is_none()
            {
                return Err(format!("물품 장착 또는 진행 오류 {id}"));
            }
            if let Some(source) = &r.origin {
                let parent = self.records.get(source).ok_or("원물 정보 누락")?;
                let same = self
                    .records
                    .values()
                    .filter(|v| v.kind == r.kind && v.origin.as_ref() == Some(source))
                    .count();
                let linked = match r.kind.as_str() {
                    "frame" | "panel" | "hinge" => {
                        parent.kind == "F15" && parent.active == (r.owner != Owner::Used)
                    }
                    "pickle" => parent.kind == "K09" && parent.owner == Owner::Used && !r.open,
                    _ => false,
                };
                if same != 1 || !linked {
                    return Err("원물 소유권 오류".into());
                }
            }
            if r.kind == "F15"
                && r.active
                && self
                    .records
                    .values()
                    .filter(|v| v.origin.as_ref() == Some(id))
                    .count()
                    != 3
            {
                return Err("조립용 부품 수 오류".into());
            }
            if let Owner::Inside(container) = &r.owner {
                if !self.fits(container, id) {
                    return Err(format!("수납 정보 오류 {id}"));
                }
            }
            if r.owner == Owner::Hands {
                hands += 1
            }
            if r.small != (id == "@personal")
                || r.liquid.total() > r.capacity()
                || matches!(r.kind.as_str(), "W02" | "W15") && !r.liquid.drinkable()
                || r.wet > 100
                || r.wear > 100
                || r.thaw > 60
                || r.kind == "E01" && r.charge > 90
                || r.kind == "I04" && r.charge > 180
            {
                return Err(format!("물품 잔량 오류 {id}"));
            }
        }
        if hands > 1
            || (hands > 0 && self.worn("I09"))
            || self.last_pen_clean.is_some_and(|t| t > self.elapsed)
            || self.plots.keys().ne(initial.plots.keys())
        {
            return Err("저장된 운반 또는 경작 상태가 잘못되었습니다".into());
        }
        Ok(())
    }
}
