//! Each appliance tracks its own power and broadcast state. Clock deadlines
//! use elapsed town minutes so loading a save never replays an alarm.
use super::*;
use super::{actions::action, hud::clock};

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Devices {
    radios: BTreeMap<String, Receiver>,
    clocks: BTreeMap<String, Alarm>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receiver {
    on: bool,
    channel: u8,
    volume: u8,
}

impl Default for Receiver {
    fn default() -> Self {
        Self {
            on: false,
            channel: 0,
            volume: 2,
        }
    }
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Alarm {
    // Zero means not armed. The last chosen time stays on the dial.
    dial: u32,
    due: u32,
    fired: bool,
}

const STATIONS: [&str; 3] = ["물때", "급수", "기상"];
const VOLUMES: [&str; 3] = ["작게", "보통", "크게"];
const DAY: u32 = 1440;

impl Alarm {
    fn in_two_hours(now: u32) -> Self {
        Self {
            dial: (now + 120) % DAY,
            ..Self::default()
        }
    }
    fn arm(&mut self, now: u32) {
        self.fired = false;
        let delta = (self.dial + DAY - now % DAY) % DAY;
        self.due = now + if delta == 0 { DAY } else { delta };
    }
    fn step(&mut self, step: u32) {
        self.dial = (self.dial + step) % DAY;
        self.due = 0;
        self.fired = false;
    }
}

impl State {
    pub(super) fn device_choices(&self, out: &mut Vec<Choice>, id: &str, k: &str) {
        if k == "E07" {
            let alarm = self
                .devices
                .clocks
                .get(id)
                .copied()
                .unwrap_or_else(|| Alarm::in_two_hours(self.minute()));
            let time = clock(alarm.dial);
            let mut add = |code, label: String| out.push(action(code, &label, HZ, 0, false));
            if alarm.fired {
                add("device.snooze", "알람 5분 미루기".into());
            }
            if alarm.due > 0 || alarm.fired {
                add("device.off", format!("{time} 알람 해제"));
            }
            // Keep the arm action even while armed, so re-arming a saved
            // in-flight job does not depend on the clock firing mid-action.
            add("alarm", format!("{time} 기상 알람 설정"));
            add("device.hour", format!("{time}   한 시간 뒤로 맞추기"));
            add("device.earlier", format!("{time}   한 시간 앞으로 맞추기"));
            add("device.minute", format!("{time}   10분 더하기"));
            return;
        }
        let slot = if k == "E05" {
            let r = self.devices.radios.get(id).copied().unwrap_or_default();
            let station = STATIONS[r.channel as usize];
            let vol = VOLUMES[r.volume as usize - 1];
            let verb = if r.on { "끄기" } else { "켜기" };
            out.push(action(
                "radio",
                &format!("라디오 {verb}   ·   {station} / {vol}"),
                HZ,
                1,
                false,
            ));
            out.push(action(
                "device.channel",
                &format!(
                    "채널   {station} → {}",
                    STATIONS[(r.channel as usize + 1) % 3]
                ),
                HZ,
                1,
                false,
            ));
            out.push(action(
                "device.volume",
                &format!("음량   {vol} → {}", VOLUMES[r.volume as usize % 3]),
                HZ,
                1,
                false,
            ));
            out.push(action("device.guide", "방송 시각 확인", HZ, 0, false));
            format!("radio:{id}")
        } else {
            "flashlight".to_owned()
        };
        let name = if id.is_empty() {
            "손전등"
        } else {
            "라디오"
        };
        if let Some(ticks) = self.inventory.cell_ticks(&slot) {
            out.push(action(
                "device.eject",
                &format!("{name} 전지 빼기   ·   {}분", ticks.div_ceil(HZ)),
                HZ,
                1,
                false,
            ));
        } else {
            out.push(action(
                "device.insert",
                &format!("{name}에 소형 전지 넣기"),
                HZ,
                1,
                false,
            ));
        }
    }

    pub(super) fn device_commit(&mut self, j: &Job) -> Result<String, String> {
        let code = j.code.as_str();
        let id = j.id.as_str();
        let now = self.minute();
        if j.kind == "E07" {
            let started = self.settings.start_minute + self.ticks.saturating_sub(j.ticks) / HZ;
            let alarm = self
                .devices
                .clocks
                .entry(id.into())
                .or_insert_with(|| Alarm::in_two_hours(started));
            match code {
                "alarm" => alarm.arm(now),
                "device.off" => {
                    alarm.fired = false;
                    alarm.due = 0;
                    return Ok("기상 알람 해제".into());
                }
                "device.snooze" if alarm.fired => {
                    alarm.dial = (now + 5) % DAY;
                    alarm.arm(now);
                }
                "device.hour" => alarm.step(60),
                "device.earlier" => alarm.step(DAY - 60),
                "device.minute" => alarm.step(10),
                _ => return Err("먼저 알람을 맞추세요".into()),
            }
            return Ok(if alarm.due > 0 {
                format!("{} 기상 알람", clock(alarm.due))
            } else {
                format!("{}   ·   알람 설정을 눌러 켜세요", clock(alarm.dial))
            });
        }
        let hand = id.is_empty();
        let slot = if hand {
            "flashlight".to_owned()
        } else {
            format!("radio:{id}")
        };
        let external = !hand && self.inventory.supplied();
        match code {
            "device.insert" => {
                let ticks = self.inventory.insert_cell(&slot)?;
                if hand {
                    self.battery = ticks;
                }
                return Ok(format!("소형 전지 장착   ·   {}분", ticks.div_ceil(HZ)));
            }
            "device.eject" => {
                let ticks = self
                    .inventory
                    .cell_ticks(&slot)
                    .ok_or("장착한 전지가 없습니다")?;
                self.inventory.eject_cell(&slot, ticks)?;
                if hand {
                    self.flash = false;
                    self.battery = 0;
                } else if !external && let Some(r) = self.devices.radios.get_mut(id) {
                    r.on = false;
                }
                return Ok(format!("전지를 꺼냈습니다   ·   {}분", ticks.div_ceil(HZ)));
            }
            "device.guide" => {
                let text = format!(
                    "정각·30분 채널 방송   ·   마을 방송 {}",
                    hud::clock(self.high_tide() - 30)
                );
                self.notes.insert(text.clone());
                return Ok(text);
            }
            _ => {}
        }
        let r = self.devices.radios.entry(id.into()).or_default();
        match code {
            "radio" => {
                if !r.on && !external && self.inventory.cell_ticks(&slot).unwrap_or(0) == 0 {
                    return Err("전력이 없습니다   ·   소형 전지를 넣으세요".into());
                }
                r.on = !r.on;
            }
            "device.channel" => r.channel = (r.channel + 1) % 3,
            "device.volume" => r.volume = r.volume % 3 + 1,
            _ => return Err("지원하지 않는 기기입니다".into()),
        }
        let status = if r.on { "켜짐" } else { "꺼짐" };
        Ok(format!(
            "{} 방송   ·   {}   ·   {status}",
            STATIONS[r.channel as usize],
            VOLUMES[r.volume as usize - 1]
        ))
    }

    pub(super) fn restore_devices(&mut self, sim: &Simulation) -> Result<(), String> {
        let now = self.minute();
        let valid = |id: &str, k: &str| sim.game.actor(id).is_some_and(|a| kind(a) == k);
        if self.battery > 180 * HZ || self.flash && self.battery == 0 {
            return Err("invalid flashlight charge".into());
        }
        self.inventory.restore_cell("flashlight", self.battery);
        if self.battery != self.inventory.cell_ticks("flashlight").unwrap_or(0) {
            return Err("flashlight and cell charge mismatch".into());
        }
        // Before individual radios and clocks, a single flag applied to all receivers.
        if std::mem::take(&mut self.radio) {
            for a in sim.game.actors.iter().filter(|a| kind(a) == "E05") {
                self.devices.radios.entry(a.id.clone()).or_default().on = true;
            }
        }
        let legacy_alarm = std::mem::take(&mut self.alarm);
        if legacy_alarm > now
            && let Some(a) = sim.game.actors.iter().find(|a| kind(a) == "E07")
        {
            self.devices.clocks.entry(a.id.clone()).or_insert(Alarm {
                dial: legacy_alarm % DAY,
                due: legacy_alarm,
                fired: false,
            });
        }
        if self
            .devices
            .radios
            .iter()
            .any(|(id, r)| !valid(id, "E05") || r.channel > 2 || !(1..=3).contains(&r.volume))
            || self.devices.clocks.iter().any(|(id, a)| {
                !valid(id, "E07")
                    || a.dial >= DAY
                    || (a.due > 0
                        && (a.due <= now || a.due > now + DAY || a.fired || a.due % DAY != a.dial))
            })
        {
            return Err("invalid radio or clock in save".into());
        }
        Ok(())
    }

    pub(super) fn advance_devices(&mut self, sim: &mut Simulation) {
        if self.devices.radios.is_empty() && self.devices.clocks.is_empty() {
            return;
        }
        let now = self.minute();
        let boundary = self.ticks.is_multiple_of(HZ);
        if boundary {
            let mut sources = Vec::new();
            for (id, a) in &mut self.devices.clocks {
                if a.due != 0 && now >= a.due {
                    a.due = 0;
                    a.fired = true;
                    sources.push(pos(sim.actor(id)));
                }
            }
            for p in sources {
                self.sound(sim, p, 2, "alarm");
                if self.hears_stationary(sim, p, 2) {
                    self.asleep = 0;
                    self.bed = None;
                    self.tip("기상 알람   ·   시계에서 5분 미루기");
                }
            }
        }
        if self.devices.radios.is_empty() {
            return;
        }
        let mut active = Vec::new();
        // Each powered receiver spends precisely one tick after the power
        // network for this minute has settled.
        let mut mains = None;
        for (id, radio) in &mut self.devices.radios {
            if !radio.on {
                continue;
            }
            if !*mains.get_or_insert_with(|| self.inventory.supplied()) {
                let slot = format!("radio:{id}");
                let ticks = self.inventory.cell_ticks(&slot).unwrap_or(0);
                if ticks == 0 {
                    radio.on = false;
                    continue;
                }
                self.inventory.set_cell_ticks(&slot, ticks - 1);
                if ticks == 1 {
                    radio.on = false;
                }
            }
            if boundary {
                active.push((pos(sim.actor(id)), *radio));
            }
        }
        for (at, r) in active {
            self.sound(sim, at, r.volume, "receiver");
            if !now.is_multiple_of(30)
                || self.asleep > 0
                || !self.hears_stationary(sim, at, r.volume)
            {
                continue;
            }
            let bulletin = match r.channel {
                0 => {
                    self.schedule = true;
                    format!("물때 방송   ·   {}", self.tide_table())
                }
                1 => format!(
                    "급수 방송   ·   {}까지 식수 {} mL",
                    clock(self.settings.end_minute),
                    self.settings.objective_ml
                ),
                _ => format!("기상 방송   ·   {}", self.forecast()),
            };
            let station = STATIONS[r.channel as usize];
            self.notes
                .retain(|v| !v.starts_with(&format!("{station} 방송")));
            self.notes.insert(bulletin.clone());
            self.tip(bulletin);
        }
    }
}
