use super::*;

// Pick by authored position, then stable id. The farm must not change
// ownership because the renderer culled an animal or a save reordered keys.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Links {
    houses: BTreeMap<String, String>,
    pub(super) weeds: BTreeMap<String, String>,
    poultry: BTreeMap<String, (String, String)>,
    devices: BTreeMap<String, [f32; 3]>,
}

fn kind(a: &Actor) -> &str {
    a.tags.first().map_or("", String::as_str)
}
fn distance(p: [f32; 3], q: [f32; 3]) -> f32 {
    (p[0] - q[0]).powi(2) + (p[2] - q[2]).powi(2)
}

fn nearest<'a>(
    a: &Actor,
    actors: &'a [Actor],
    range: f32,
    allowed: impl Fn(&Actor) -> bool,
) -> Option<&'a Actor> {
    actors
        .iter()
        .filter(|b| {
            allowed(b)
                && (a.zone.is_empty() || b.zone.is_empty() || a.zone == b.zone)
                && (a.pos[1] - b.pos[1]).abs() <= 2.5
                && distance(a.pos, b.pos) <= range * range
        })
        .min_by(|b, c| {
            (a.parent != b.id)
                .cmp(&(a.parent != c.id))
                .then_with(|| distance(a.pos, b.pos).total_cmp(&distance(a.pos, c.pos)))
                .then_with(|| b.id.cmp(&c.id))
        })
}

impl Links {
    pub(super) fn new(actors: &[Actor]) -> Self {
        let mut links = Self::default();
        let mut pens = BTreeMap::new();
        for a in actors {
            match kind(a) {
                "K07" | "K14" => {
                    links.devices.insert(a.id.clone(), a.pos);
                }
                "N06" | "N07" => {
                    if let Some(house) = nearest(a, actors, 9., |b| kind(b) == "C13") {
                        links.houses.insert(a.id.clone(), house.id.clone());
                    }
                }
                "N08" | "N15" => {
                    let range = if kind(a) == "N08" { 6. } else { 14. };
                    if let Some(plot) =
                        nearest(a, actors, range, |b| matches!(kind(b), "N06" | "N07"))
                    {
                        links.weeds.insert(a.id.clone(), plot.id.clone());
                    }
                }
                "N12" | "N13" | "L08" => {
                    if let Some(pen) = nearest(a, actors, 12., |b| kind(b) == "N11") {
                        pens.insert(&a.id, &pen.id);
                    }
                }
                _ => (),
            }
        }
        for animal in actors.iter().filter(|a| kind(a) == "L08") {
            let station = |k: &str| {
                nearest(animal, actors, 8., |b| {
                    kind(b) == k
                        && !b.tags.iter().any(|t| t == "item")
                        && pens.get(&animal.id) == pens.get(&b.id)
                })
            };
            if let (Some(feed), Some(nest)) = (station("N12"), station("N13")) {
                links
                    .poultry
                    .insert(animal.id.clone(), (feed.id.clone(), nest.id.clone()));
            }
        }
        links
    }
    pub(super) fn near(&self, id: &str, p: [f32; 3], radius: f32) -> bool {
        self.devices
            .get(id)
            .is_some_and(|q| (q[1] - p[1]).abs() <= 2. && distance(*q, p) <= radius * radius)
    }
}

impl Inventory {
    pub(in crate::sim::survival::items) fn grow(&mut self, daylight: bool) {
        for (_, plot) in std::mem::take(&mut self.production.pending_weeds) {
            if let Some(p) = self.plots.get_mut(&plot) {
                p.salt = p.salt.saturating_sub(20);
            }
        }
        for (id, plot) in &mut self.plots {
            let house = self
                .production
                .links
                .houses
                .get(id)
                .and_then(|h| self.records.get(h));
            let outside = house.is_none_or(|h| h.open);
            let shade = house.is_some_and(|h| h.active);
            if self.elapsed.is_multiple_of(30) {
                if self.rain && outside {
                    plot.moisture = plot.moisture.saturating_add(5).min(100);
                } else if (outside && !shade) || self.elapsed.is_multiple_of(60) {
                    plot.moisture = plot.moisture.saturating_sub(1);
                }
            }
            if daylight
                && (!shade || self.elapsed.is_multiple_of(2))
                && plot.growing
                && plot.moisture > 0
                && plot.salt < 25
            {
                plot.minutes = plot
                    .minutes
                    .saturating_add(if plot.nutrients > 0 { 2 } else { 1 });
            }
        }
    }

    pub(in crate::sim::survival::items) fn livestock(&mut self) {
        for (animal, (feed, nest)) in &self.production.links.poultry {
            if !self
                .records
                .get(animal)
                .is_some_and(|r| r.owner == Owner::World)
                || !self
                    .records
                    .get(nest)
                    .is_some_and(|r| !r.portable && r.charge < 6)
                || !self
                    .records
                    .get(feed)
                    .is_some_and(|r| r.liquid.drinkable() && r.liquid.safe >= 250 && r.charge > 0)
            {
                continue;
            }
            let trough = self.records.get_mut(feed).unwrap();
            trough.charge -= 1;
            trough.liquid.safe -= 250;
            let basket = self.records.get_mut(nest).unwrap();
            basket.charge += 1;
            basket.progress = basket.progress.saturating_add(1);
        }
    }
}
