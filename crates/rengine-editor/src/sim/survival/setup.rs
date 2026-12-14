//! Editable starting rules are ordinary recorded menu inputs. They never change
//! the authored game, and replay/retry build their inventory from that game.
use super::*;

const ROLES: [&str; 4] = ["주민", "항만 인부", "시설 당직자", "급식 담당자"];
const STOCK: [u32; 3] = [8000, 7000, 6000];
const HEIGHTS: [f32; 3] = [0.65, 0.4, 0.8];

#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Setup {
    seed_delta: u8,
    job: u8,
    stock: u8,
    tide: u8,
    crowd: u8,
}

impl Setup {
    fn seed(self, settings: &Settings) -> u64 {
        settings.seed.wrapping_add(u64::from(self.seed_delta))
    }
    pub(super) fn title_job<'a>(self, settings: &'a Settings) -> &'a str {
        if self.job == 0 && !settings.profession.is_empty() {
            match settings.profession.as_str() {
                "porter" => ROLES[1],
                "engineer" => ROLES[2],
                "cook" => ROLES[3],
                other => other,
            }
        } else {
            ROLES[self.job as usize]
        }
    }
    pub(super) fn depth(self) -> f32 {
        HEIGHTS[self.tide as usize]
    }
    fn retained(self, total: usize) -> usize {
        match self.crowd {
            1 => total.div_ceil(2),
            2 => 0,
            _ => total,
        }
    }
    fn excluded(self, sim: &Simulation) -> BTreeSet<String> {
        if self.crowd == 0 {
            return BTreeSet::new();
        }
        let infected = sim
            .game
            .actors
            .iter()
            .filter(|a| matches!(kind(a), "L01" | "L02" | "L03"))
            .collect::<Vec<_>>();
        let n = self.retained(infected.len());
        infected.into_iter().skip(n).map(|a| a.id.clone()).collect()
    }
    pub(super) fn invalid(self, sim: &Simulation, s: &State) -> bool {
        if self.stock >= 3
            || self.tide >= 3
            || self.crowd >= 3
            || self.job >= 4
            || self.seed_delta >= 100
        {
            return true;
        }
        let excluded = if sim.state.phase == "title" {
            BTreeSet::new()
        } else {
            self.excluded(sim)
        };
        !excluded.iter().all(|id| sim.state.hidden.contains(id))
            || s.agents.len() + excluded.len()
                != sim.game.actors.iter().filter(|a| is_agent(a)).count()
            || s.agents.iter().any(|b| excluded.contains(&b.id))
    }
}

impl State {
    pub(super) fn world_seed(&self) -> u64 {
        self.setup.seed(&self.settings)
    }
    pub(super) fn setup_labels(&self, sim: &Simulation, mut label: impl FnMut(&str, String)) {
        let total = sim
            .game
            .actors
            .iter()
            .filter(|a| matches!(kind(a), "L01" | "L02" | "L03"))
            .count();
        label("seed", format!("시드 {}", self.world_seed()));
        label("role", self.setup.title_job(&self.settings).to_owned());
        label(
            "water",
            format!("식수 {} L", STOCK[self.setup.stock as usize] / 1000),
        );
        label("crowd", format!("감염자 {}명", self.setup.retained(total)));
        label("level", format!("수위 {:.2} m", self.setup.depth()));
    }
}

pub(in crate::sim) fn cycle(sim: &mut Simulation, button: &str) -> bool {
    let Some(s) = sim.state.survival.as_mut() else {
        return false;
    };
    let o = &mut s.setup;
    match button {
        "world.seed" => o.seed_delta = (o.seed_delta + 1) % 100,
        "world.role" => o.job = (o.job + 1) % 4,
        "world.water" => o.stock = (o.stock + 1) % 3,
        "world.level" => o.tide = (o.tide + 1) % 3,
        "world.crowd" => o.crowd = (o.crowd + 1) % 3,
        "world.default" => *o = Setup::default(),
        _ => return false,
    }
    true
}

pub(in crate::sim) fn retry(sim: &mut Simulation, reseed: bool) {
    let previous = sim
        .state
        .survival
        .as_ref()
        .map(|s| (s.setup, s.mode_choice));
    *sim = Simulation::new(&sim.game);
    if let (Some((mut o, days)), Some(s)) = (previous, sim.state.survival.as_mut()) {
        if reseed {
            o.seed_delta = (o.seed_delta + 1) % 100;
        }
        s.setup = o;
        s.settings.days = days;
        s.mode_choice = days;
    }
}

pub(in crate::sim) fn launch(sim: &mut Simulation) {
    let Some(mut s) = sim.state.survival.take() else {
        return;
    };
    if s.setup != Setup::default() {
        let excluded = s.setup.excluded(sim);
        sim.state.hidden.extend(excluded.iter().cloned());
        let seed = s.world_seed();
        s.agents = sim
            .game
            .actors
            .iter()
            .filter(|a| is_agent(a) && !excluded.contains(&a.id))
            .map(|a| agents::Brain::new(a, seed))
            .collect();
        s.inventory = Inventory::new(&sim.game.actors);
        s.inventory
            .configure(s.settings.start_minute, s.setup.title_job(&s.settings));
        s.inventory.tune_stock(STOCK[s.setup.stock as usize]);
        s.inventory.restore_cell("flashlight", s.battery);
        s.inventory.advance(0, s.powered());
        s.rebuild(sim);
        s.perceive(sim);
    }
    sim.state.survival = Some(s);
}
