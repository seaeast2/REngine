//! Foraging uses fixed terrain and a six-hour observation window. Only the
//! currently reachable site may disclose its find through the interaction menu.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Ground {
    #[default]
    Meadow,
    Forest,
    Wetland,
    Shore,
    Field,
}

impl Ground {
    fn name(self) -> &'static str {
        match self {
            Self::Meadow => "풀밭",
            Self::Forest => "숲",
            Self::Wetland => "습지",
            Self::Shore => "갯가",
            Self::Field => "농경지",
        }
    }

    fn tagged(a: &Actor) -> Option<Self> {
        a.tags.iter().find_map(|tag| {
            let name = tag.strip_prefix("terrain:").or_else(|| {
                (a.kind == "terrain" || a.tags.iter().any(|s| s == "terrain"))
                    .then_some(tag.as_str())
            })?;
            match name {
                "grass" | "meadow" | "plain" => Some(Self::Meadow),
                "forest" | "woods" => Some(Self::Forest),
                "wetland" | "mud" | "reeds" => Some(Self::Wetland),
                "shore" | "salt" | "sand" => Some(Self::Shore),
                "field" | "farm" => Some(Self::Field),
                _ => None,
            }
        })
    }

    fn marker(a: &Actor) -> Option<Self> {
        match a.tags.first().map(String::as_str) {
            Some("N01" | "N03") => Some(Self::Wetland),
            Some("N02") => Some(Self::Forest),
            Some("N06" | "N07") => Some(Self::Field),
            Some("W16" | "N15") => Some(Self::Shore),
            _ => None,
        }
    }

    fn at(site: &Actor, actors: &[Actor]) -> Self {
        if let Some(ground) = Self::tagged(site) {
            return ground;
        }
        // Measure from the edge of an authored patch, not just its centre.
        // A terrain surface beneath the site takes precedence over a nearby prop.
        actors
            .iter()
            .filter_map(|a| {
                // An override describes only that gathering site. It must
                // never turn the ground under a neighbouring site into forest.
                if a.tags.first().is_some_and(|kind| kind == "N04")
                    || a.tags.iter().any(|t| t == "dynamic" || t == "item")
                    || (a.pos[1] - site.pos[1]).abs() > a.size[1] * 0.5 + 1.5
                {
                    return None;
                }
                let explicit = Self::tagged(a);
                let ground = explicit.or_else(|| Self::marker(a))?;
                let delta = |axis: usize| {
                    ((site.pos[axis] - a.pos[axis]).abs() - a.size[axis] * 0.5).max(0.)
                };
                let distance = delta(0).powi(2) + delta(2).powi(2);
                (distance <= 64.).then_some((distance, explicit.is_none(), a.id.as_str(), ground))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)))
            .map(|(_, _, _, g)| g)
            .unwrap_or_default()
    }

    fn finds(self, season: usize, period: usize) -> [&'static str; 2] {
        let mut pair = match self {
            Self::Meadow => [
                ["N05", "N10"],
                ["K02", "N10"],
                ["N10", "N05"],
                ["C03", "compost"],
            ],
            Self::Forest => [
                ["C03", "N05"],
                ["C03", "K02"],
                ["K02", "compost"],
                ["C03", "N10"],
            ],
            Self::Wetland => [
                ["N10", "K02"],
                ["N10", "compost"],
                ["N05", "N10"],
                ["compost", "C03"],
            ],
            Self::Shore => [
                ["compost", "C03"],
                ["N10", "C03"],
                ["C03", "N05"],
                ["C03", "compost"],
            ],
            Self::Field => [
                ["K02", "N05"],
                ["K02", "compost"],
                ["N05", "K02"],
                ["compost", "N05"],
            ],
        }[season];
        if period == 2 {
            pair.swap(0, 1);
        }
        if period == 0 || period == 3 {
            // At night, only one of the two daylight finds can be identified.
            let identified = pair[if period == 0 { 0 } else { 1 }];
            pair = [identified, identified];
        }
        pair
    }
}

impl Inventory {
    pub fn season(&self) -> usize {
        ((self.elapsed / 10080) % 4) as usize
    }

    pub(super) fn bind_foraging(&mut self, actors: &[Actor]) {
        self.sites = actors
            .iter()
            .filter(|a| a.tags.first().is_some_and(|k| k == "N04"))
            .map(|a| (a.id.clone(), Ground::at(a, actors)))
            .collect();
    }

    fn survey_window(&self) -> u32 {
        (self.elapsed / 360)
            .saturating_add(1)
            .min(u64::from(u32::MAX)) as u32
    }

    fn find_pair(&self, id: &str) -> [&'static str; 2] {
        self.sites
            .get(id)
            .copied()
            .unwrap_or_default()
            .finds(self.season(), (self.elapsed / 360 % 4) as usize)
    }

    pub(super) fn forage_options(&self, id: &str, out: &mut Vec<Choice>) {
        let r = &self.records[id];
        let season = ["봄", "여름", "가을", "겨울"][self.season()];
        let ground = self.sites.get(id).copied().unwrap_or_default().name();
        let period = ["밤", "아침", "낮", "저녁"][(self.elapsed / 360 % 4) as usize];
        let context = format!("{season} {period} · {ground}");
        if r.progress > 0 {
            out.push(action(
                "recovery",
                format!("{context} · 회복 {}분", r.progress),
                60,
                0,
            ));
        } else if r.charge != self.survey_window() {
            out.push(action("survey", format!("{context} · 채집지 조사"), 240, 1));
        } else {
            let [first, second] = self.find_pair(id);
            for (verb, kind) in [("gather", first), ("gather_alt", second)] {
                out.push(action(
                    verb,
                    format!("{context} · {} 채집", storage::spec(kind).0),
                    240,
                    1,
                ));
                if first == second {
                    break;
                }
            }
        }
    }

    pub(super) fn survey(&mut self, id: &str, out: &mut Outcome) {
        let window = self.survey_window();
        self.record_mut(id).charge = window;
        let [first, second] = self.find_pair(id);
        let mut report = format!("발견 · {}", storage::spec(first).0);
        if first != second {
            report.push_str(&format!(" 또는 {}", storage::spec(second).0));
        }
        out.text = report;
    }

    pub(super) fn gather_site(&mut self, id: &str, verb: &str) -> Result<&'static str, String> {
        let [first, second] = self.find_pair(id);
        if self.records[id].charge != self.survey_window()
            || (verb == "gather_alt" && first == second)
        {
            return Err("시간대가 바뀌었습니다. 다시 조사하세요".into());
        }
        self.record_mut(id).charge = 0;
        Ok(if verb == "gather_alt" { second } else { first })
    }
}
