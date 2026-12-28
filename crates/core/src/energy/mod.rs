//! The counters of an energy meter (spec 096, increment 086b of spec 086): for each tracked meter,
//! the Wh used this local hour, day, month and year, Sowel's `energy_hour`, `energy_day`,
//! `energy_month` and `energy_year` (`EnergyAggregator`), credited from the device's own counter
//! (`energy_total`) so that they stay exact across a restart and a power cut. No I/O and no clock
//! of its own: the home gives the time, the time zone and the devices; the saver writes
//! `energy.json`.
//!
//! Memory: at most `MAX_ENERGY_METERS` meters of about 120 bytes, and at most `MAX_EQUIPMENTS`
//! ids of equipments that qualify and are not counted (to log each once).

pub(crate) mod periods;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::devices::{Devices, Id, MAX_DELTA_WH, format_iso, parse_iso};
use crate::equipments::{ComputedDataEntry, EquipmentType, Equipments};
use crate::home::CLOCK_SET_AFTER_MS;
use crate::settings::tz::TimeZone;
use periods::{
    Periods, day_text, month_text, pack_day, pack_month, pack_year, parse_day, parse_month,
    periods_at, unpack_day, unpack_month,
};

/// The most meters tracked: one main meter and four others (the user, 2026-12-01).
pub const MAX_ENERGY_METERS: usize = 5;
/// The most `energy.json` holds, in bytes: two sectors less the 64-byte header of a slot (5 meters
/// take under 2 KB). A longer file is not one this build wrote and is ignored.
pub const MAX_ENERGY_FILE_BYTES: usize = 8_128;
/// A meter's counters are sent to the clients at most this often after a credit, in milliseconds.
pub const ENERGY_EVENT_GAP_MS: u64 = 60_000;
/// The version of `energy.json`.
const FILE_VERSION: u32 = 1;
/// Sowel's aliases of the four counters, in its order.
const ALIASES: [&str; 4] = ["energy_hour", "energy_day", "energy_month", "energy_year"];

/// The Wh of a counter in kWh (`round(kWh x 1000)`); none for a value that is not a counter.
fn wh_of(kwh: f64) -> Option<u64> {
    (kwh.is_finite() && kwh >= 0.0).then(|| (kwh * 1000.0).round() as u64)
}

/// One tracked meter: an equipment, the device whose counter it reads, the counter value it has
/// accounted for, and its four counters with the period each counts. Packed on purpose (the
/// engine's worst case has 5 of them in 1 MiB, with about 500 bytes to spare): a period is a
/// number, 0 for none, and the flags share a byte; 104 bytes.
#[derive(Debug, Clone)]
pub struct Meter {
    equipment: Id,
    device: Id,
    /// The device's `energy_total` in Wh at the last credit; valid when `ACCOUNTED` is set.
    accounted_wh: u64,
    hour_wh: u64,
    day_wh: u64,
    month_wh: u64,
    year_wh: u64,
    /// When the four counters were last sent to the clients (0: never).
    emitted_at: u64,
    /// UTC milliseconds of the local hour's start; 0: none.
    hour: u64,
    /// `periods::pack_day`, `pack_month`, `pack_year`; 0: none.
    day: u32,
    month: u32,
    year: u16,
    flags: u8,
}

/// `Meter::flags`: the accounted value is set.
const ACCOUNTED: u8 = 1;
/// `Meter::flags`: a credit not sent yet (within a minute of the last send).
const PENDING: u8 = 2;

impl Meter {
    fn new(equipment: Id, device: Id, accounted_wh: Option<u64>) -> Meter {
        let mut meter = Meter {
            equipment,
            device,
            accounted_wh: 0,
            hour_wh: 0,
            day_wh: 0,
            month_wh: 0,
            year_wh: 0,
            emitted_at: 0,
            hour: 0,
            day: 0,
            month: 0,
            year: 0,
            flags: 0,
        };
        meter.set_accounted(accounted_wh);
        meter
    }

    pub fn equipment(&self) -> Id {
        self.equipment
    }

    pub fn device(&self) -> Id {
        self.device
    }

    /// The Wh accounted for from the device's counter.
    pub fn accounted_wh(&self) -> Option<u64> {
        (self.flags & ACCOUNTED != 0).then_some(self.accounted_wh)
    }

    fn set_accounted(&mut self, wh: Option<u64>) {
        match wh {
            Some(wh) => (self.accounted_wh, self.flags) = (wh, self.flags | ACCOUNTED),
            None => (self.accounted_wh, self.flags) = (0, self.flags & !ACCOUNTED),
        }
    }

    fn pending(&self) -> bool {
        self.flags & PENDING != 0
    }

    fn set_pending(&mut self, pending: bool) {
        if pending {
            self.flags |= PENDING;
        } else {
            self.flags &= !PENDING;
        }
    }

    /// Hour, day, month and year, in Wh, in Sowel's order.
    pub fn values(&self) -> [u64; 4] {
        [self.hour_wh, self.day_wh, self.month_wh, self.year_wh]
    }

    /// Sets to 0 each counter whose period is not the current one (R2.4); true when one was.
    fn roll(&mut self, now: &Periods) -> bool {
        let mut changed = false;
        if self.hour != now.hour {
            (self.hour, self.hour_wh, changed) = (now.hour, 0, true);
        }
        let day = pack_day(now.day);
        if self.day != day {
            (self.day, self.day_wh, changed) = (day, 0, true);
        }
        let month = pack_month(now.month);
        if self.month != month {
            (self.month, self.month_wh, changed) = (month, 0, true);
        }
        let year = pack_year(now.year);
        if self.year != year {
            (self.year, self.year_wh, changed) = (year, 0, true);
        }
        changed
    }

    fn add(&mut self, wh: u64) {
        self.hour_wh = self.hour_wh.saturating_add(wh);
        self.day_wh = self.day_wh.saturating_add(wh);
        self.month_wh = self.month_wh.saturating_add(wh);
        self.year_wh = self.year_wh.saturating_add(wh);
    }

    /// Takes a counter value: 0 credited when there is no accounted value yet, or when the counter
    /// went back or jumped by more than `MAX_DELTA_WH` (a warning); otherwise the difference is
    /// credited. The accounted value moves to the counter. Returns (changed, credited, accounted
    /// for the first time).
    fn take_counter(&mut self, counter: u64, name: &str) -> (bool, bool, bool) {
        let max = MAX_DELTA_WH as u64;
        match self.accounted_wh() {
            None => {
                self.set_accounted(Some(counter));
                (true, false, true)
            }
            Some(accounted) if counter < accounted => {
                log::warn!("energy: {name}: counter went back, nothing credited");
                self.set_accounted(Some(counter));
                (true, false, false)
            }
            Some(accounted) if counter - accounted > max => {
                log::warn!(
                    "energy: {name}: counter jumped by {} Wh, nothing credited",
                    counter - accounted
                );
                self.set_accounted(Some(counter));
                (true, false, false)
            }
            Some(accounted) if counter > accounted => {
                self.add(counter - accounted);
                self.set_accounted(Some(counter));
                (true, true, false)
            }
            Some(_) => (false, false, false),
        }
    }
}

/// An equipment that qualifies as a meter: its `energy` binding's device and that device's counter.
struct Candidate {
    equipment: Id,
    device: Id,
    counter: Option<u64>,
}

/// The equipments that qualify, in the equipments' order (R1.1): a data binding of alias `energy`
/// and category `energy`, on a device that has an `energy_total` data. At most `MAX_EQUIPMENTS`.
fn candidates(equipments: &Equipments, devices: &Devices) -> Vec<Candidate> {
    let mut found = Vec::new();
    for item in equipments.list() {
        let bound = item
            .data_bindings
            .iter()
            .filter(|b| b.alias == "energy")
            .find_map(|b| devices.data_of(&b.device_data_id))
            .filter(|(_, data)| data.category == "energy");
        let Some((device, _)) = bound else { continue };
        let Some(total) = devices
            .get_by_id(&device.id)
            .and_then(|d| d.data.iter().find(|d| d.key == "energy_total"))
        else {
            continue;
        };
        found.push(Candidate {
            equipment: item.equipment.id,
            device: device.id,
            counter: total.value.as_f64().and_then(wh_of),
        });
    }
    found
}

fn name_of(equipments: &Equipments, id: &Id) -> String {
    equipments
        .get_by_id(id)
        .map_or_else(|| id.to_string(), |e| e.equipment.name.to_string())
}

/// A main or a production meter: never displaced by a main meter (R1.2).
fn is_main_or_production(equipments: &Equipments, id: &Id) -> bool {
    matches!(
        kind_of(equipments, id),
        Some(EquipmentType::MainEnergyMeter | EquipmentType::EnergyProductionMeter)
    )
}

fn kind_of(equipments: &Equipments, id: &Id) -> Option<EquipmentType> {
    equipments.get_by_id(id).map(|e| e.equipment.kind)
}

/// Whether an equipment gives its place to a meter that finds none: what comes with an `energy`
/// because its device measures it, not because its owner made a meter (spec 127, D161).
fn gives_way(kind: Option<EquipmentType>) -> bool {
    use EquipmentType::*;
    matches!(
        kind,
        Some(
            LightOnoff
                | LightDimmable
                | LightColor
                | Switch
                | Heater
                | WaterValve
                | PoolPump
                | Vmc
                | Thermostat
        )
    )
}

/// The tracked meters and what is known about the writing and the sending of their counters.
#[derive(Debug)]
pub struct Meters {
    /// At most `MAX_ENERGY_METERS` (its room taken whole with the first), in the order they took
    /// their place.
    list: Vec<Meter>,
    /// Equipments that qualify and are not counted, already logged: at most `MAX_EQUIPMENTS`.
    refused: Vec<Id>,
    /// Something changed since `energy.json` was last taken.
    unsaved: bool,
    /// A meter took its place or got its first accounted value: the content is due at the next turn.
    urgent: bool,
    /// The hour of the last turn with the clock set, for the hourly events.
    last_hour: Option<u64>,
    /// The clock was set at the last turn.
    clock_was_set: bool,
    /// The counters the devices hold may be taken as a meter's starting point. False while the
    /// start's places are checked: they are the stored readings, perhaps days old, so a meter
    /// with no entry in `energy.json` starts from its first report instead.
    trust_counters: bool,
}

impl Default for Meters {
    fn default() -> Self {
        Meters::new()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileMeter {
    equipment_id: Id,
    device_id: Id,
    accounted_wh: Option<u64>,
    hour: Option<String>,
    hour_wh: u64,
    day: Option<String>,
    day_wh: u64,
    month: Option<String>,
    month_wh: u64,
    year: Option<i32>,
    year_wh: u64,
}

#[derive(Deserialize)]
struct File {
    version: u32,
    meters: Vec<FileMeter>,
}

impl Meters {
    pub fn new() -> Meters {
        Meters {
            list: Vec::new(),
            refused: Vec::new(),
            unsaved: false,
            urgent: false,
            last_hour: None,
            clock_was_set: false,
            trust_counters: true,
        }
    }

    pub fn list(&self) -> &[Meter] {
        &self.list
    }

    pub fn get(&self, equipment: &Id) -> Option<&Meter> {
        self.list.iter().find(|m| m.equipment == *equipment)
    }

    /// The places are checked (R1.3): meters that no longer qualify lose their place and counters,
    /// a meter whose device changed takes the new device's counter, and the equipments that
    /// qualify and have no place take a free one (the main meter's precedence, R1.2). A meter that
    /// takes a place is told to `emit` (its zeros) and makes the content due at the next turn.
    pub fn reconcile(
        &mut self,
        equipments: &Equipments,
        devices: &Devices,
        now: u64,
        emit: &mut dyn FnMut(&Meter),
    ) {
        let mut found = candidates(equipments, devices);
        if !self.trust_counters {
            for c in &mut found {
                c.counter = None;
            }
        }
        let before = self.list.len();
        self.list
            .retain(|m| found.iter().any(|c| c.equipment == m.equipment));
        let mut changed = before != self.list.len();
        let mut urgent = false;
        for meter in &mut self.list {
            let Some(c) = found.iter().find(|c| c.equipment == meter.equipment) else {
                continue;
            };
            if meter.device != c.device {
                meter.device = c.device;
                meter.set_accounted(c.counter);
                (changed, urgent) = (true, true);
            } else if meter.accounted_wh().is_none() && c.counter.is_some() {
                meter.set_accounted(c.counter);
                (changed, urgent) = (true, true);
            }
        }
        for c in &found {
            if self.list.iter().any(|m| m.equipment == c.equipment) {
                continue;
            }
            let name = name_of(equipments, &c.equipment);
            if self.list.len() >= MAX_ENERGY_METERS {
                let last = |gives: &dyn Fn(&Meter) -> bool| self.list.iter().rposition(gives);
                let plain = |m: &Meter| gives_way(kind_of(equipments, &m.equipment));
                let victim = match kind_of(equipments, &c.equipment) {
                    Some(EquipmentType::EnergyMeter | EquipmentType::EnergyProductionMeter) => {
                        last(&plain)
                    }
                    Some(EquipmentType::MainEnergyMeter) => last(&plain)
                        .or_else(|| last(&|m| !is_main_or_production(equipments, &m.equipment))),
                    _ => None,
                };
                let Some(victim) = victim else {
                    if !self.refused.contains(&c.equipment) {
                        log::info!(
                            "energy: {name}: not counted, {MAX_ENERGY_METERS} meters already counted"
                        );
                        self.refused.push(c.equipment);
                    }
                    continue;
                };
                let other = self.list.remove(victim);
                log::info!(
                    "energy: {name} counted in place of {}",
                    name_of(equipments, &other.equipment)
                );
                // The meter displaced is an equipment that qualifies like any other: it waits.
                if !self.refused.contains(&other.equipment) {
                    self.refused.push(other.equipment);
                }
            }
            let mut meter = Meter::new(c.equipment, c.device, c.counter);
            meter.emitted_at = now;
            emit(&meter);
            self.place(meter);
            (changed, urgent) = (true, true);
        }
        let list = &self.list;
        self.refused.retain(|id| {
            found.iter().any(|c| c.equipment == *id) && !list.iter().any(|m| m.equipment == *id)
        });
        self.unsaved |= changed;
        self.urgent |= urgent;
    }

    /// Adds a meter; the room for all `MAX_ENERGY_METERS` is taken with the first, never before
    /// (a home with no meter holds none), and never grown by doubling.
    fn place(&mut self, meter: Meter) {
        if self.list.capacity() == 0 {
            self.list.reserve_exact(MAX_ENERGY_METERS);
        }
        self.list.push(meter);
    }

    /// A counter report of `device`, `kwh` its `energy_total` (R2.2). Nothing happens before the
    /// clock is set (R2.6). A meter whose counters are due to be sent now is told to `emit`; the
    /// others wait for the minute's end (`tick`).
    pub fn credit(
        &mut self,
        device: &Id,
        kwh: f64,
        now: u64,
        zone: &TimeZone,
        equipments: &Equipments,
        emit: &mut dyn FnMut(&Meter),
    ) {
        if now < CLOCK_SET_AFTER_MS {
            return;
        }
        let Some(counter) = wh_of(kwh) else { return };
        let periods = periods_at(now, zone);
        let (mut unsaved, mut urgent) = (false, false);
        for meter in self.list.iter_mut().filter(|m| m.device == *device) {
            let mut changed = meter.roll(&periods);
            let name = name_of(equipments, &meter.equipment);
            let (moved, credited, first) = meter.take_counter(counter, &name);
            changed |= moved;
            unsaved |= changed;
            urgent |= first;
            if credited {
                if now < meter.emitted_at || now - meter.emitted_at >= ENERGY_EVENT_GAP_MS {
                    meter.emitted_at = now;
                    meter.set_pending(false);
                    emit(meter);
                } else {
                    meter.set_pending(true);
                }
            }
        }
        self.unsaved |= unsaved;
        self.urgent |= urgent;
    }

    /// One turn of the engine (R2.4, R2.6, R3.2): the ended periods are closed; at the first turn
    /// with the clock set what the devices' counters hold above the accounted values is credited
    /// at once and every meter is sent; then each change of hour sends every meter, and a credit
    /// held for the minute is sent when it is over. `counter_of` gives a device's `energy_total`
    /// in kWh.
    pub fn tick(
        &mut self,
        now: u64,
        zone: &TimeZone,
        equipments: &Equipments,
        counter_of: &dyn Fn(&Id) -> Option<f64>,
        emit: &mut dyn FnMut(&Meter),
    ) {
        if now < CLOCK_SET_AFTER_MS {
            self.clock_was_set = false;
            return;
        }
        let periods = periods_at(now, zone);
        let mut changed = false;
        let mut urgent = false;
        for meter in &mut self.list {
            changed |= meter.roll(&periods);
        }
        let hour_turned = self.last_hour != Some(periods.hour);
        if !self.clock_was_set {
            for meter in &mut self.list {
                let Some(counter) = counter_of(&meter.device).and_then(wh_of) else {
                    continue;
                };
                // Only what is above the accounted value: a counter read from an older file of
                // the readings never moves it back, and a meter with no accounted value waits
                // for its first report (the stored counter may be days old).
                if meter.accounted_wh().is_none_or(|a| counter <= a) {
                    continue;
                }
                let name = name_of(equipments, &meter.equipment);
                let (moved, _, first) = meter.take_counter(counter, &name);
                changed |= moved;
                urgent |= first;
            }
        }
        if !self.clock_was_set || hour_turned {
            for meter in &mut self.list {
                meter.emitted_at = now;
                meter.set_pending(false);
                emit(meter);
            }
            self.last_hour = Some(periods.hour);
            self.clock_was_set = true;
        } else {
            for meter in &mut self.list {
                if meter.pending()
                    && (now < meter.emitted_at || now - meter.emitted_at >= ENERGY_EVENT_GAP_MS)
                {
                    meter.emitted_at = now;
                    meter.set_pending(false);
                    emit(meter);
                }
            }
        }
        self.unsaved |= changed;
        self.urgent |= urgent;
    }

    /// The devices' counters are the stored readings (`false`, at the start) or live ones.
    pub fn trust_counters(&mut self, trust: bool) {
        self.trust_counters = trust;
    }

    /// Something to write.
    pub fn unsaved(&self) -> bool {
        self.unsaved
    }

    /// The content is due at the next turn, not at the next interval (R4.2).
    pub fn urgent(&self) -> bool {
        self.unsaved && self.urgent
    }

    /// The content is taken to be written: what is unsaved is cleared.
    pub fn take(&mut self) -> bool {
        self.urgent = false;
        std::mem::replace(&mut self.unsaved, false)
    }

    /// A write failed: the content is unsaved again (and waits for the next interval).
    pub fn mark_unsaved(&mut self) {
        self.unsaved = true;
    }

    /// The factory reset (R5.1): no meter, nothing to write.
    pub fn clear(&mut self) {
        self.list.clear();
        self.refused.clear();
        self.unsaved = false;
        self.urgent = false;
    }

    /// Sowel's `computedData` of an equipment (R3.1): none when it is not tracked. `lastUpdated`
    /// is `now`, and null while the clock is not set.
    pub fn computed(&self, equipment: &Id, now: u64) -> Option<Vec<ComputedDataEntry>> {
        let meter = self.get(equipment)?;
        let last_updated = (now >= CLOCK_SET_AFTER_MS).then(|| format_iso(now));
        Some(
            ALIASES
                .iter()
                .zip(meter.values())
                .map(|(alias, value)| ComputedDataEntry {
                    alias,
                    value,
                    unit: "Wh",
                    category: "energy",
                    last_updated: last_updated.clone(),
                })
                .collect(),
        )
    }

    /// The start of `energy.json`, up to the first meter (R4.1); the meters follow one by one
    /// (`meter_json`), then `FILE_END`: the file is written a meter at a time, so a chunk is about
    /// 330 bytes whatever the number of meters.
    pub const FILE_START: &'static str = "{\"version\":1,\"meters\":[";
    pub const FILE_END: &'static str = "]}";

    /// One meter of `energy.json`.
    pub fn meter_json(&self, equipment: &Id) -> Option<String> {
        let m = self.get(equipment)?;
        serde_json::to_string(&FileMeter {
            equipment_id: m.equipment,
            device_id: m.device,
            accounted_wh: m.accounted_wh(),
            hour: (m.hour != 0).then(|| format_iso(m.hour)),
            hour_wh: m.hour_wh,
            day: unpack_day(m.day).map(day_text),
            day_wh: m.day_wh,
            month: unpack_month(m.month).map(month_text),
            month_wh: m.month_wh,
            year: (m.year != 0).then_some(i32::from(m.year)),
            year_wh: m.year_wh,
        })
        .ok()
    }

    /// `energy.json` whole (R4.1), as the writer's chunks make it.
    pub fn to_json(&self) -> String {
        let meters: Vec<String> = self
            .list
            .iter()
            .filter_map(|m| self.meter_json(&m.equipment))
            .collect();
        format!("{}{}{}", Self::FILE_START, meters.join(","), Self::FILE_END)
    }

    /// Takes the meters of `energy.json` (R4.4), before the places are checked. Never fails the
    /// start: the error is a reason for the caller to log, and no meter is taken. An entry whose
    /// equipment does not exist or no longer qualifies, past the fifth, or a second entry of one
    /// equipment, is skipped (one line with the count).
    pub fn load(
        &mut self,
        text: &str,
        equipments: &Equipments,
        devices: &Devices,
    ) -> Result<(), String> {
        if text.len() > MAX_ENERGY_FILE_BYTES {
            return Err(format!(
                "{} bytes, over {MAX_ENERGY_FILE_BYTES}",
                text.len()
            ));
        }
        let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.version != FILE_VERSION {
            return Err(format!("version {} is not {FILE_VERSION}", file.version));
        }
        let found = candidates(equipments, devices);
        let mut skipped = 0;
        let mut list: Vec<Meter> = Vec::new();
        for entry in file.meters {
            let known = found.iter().any(|c| c.equipment == entry.equipment_id);
            if !known
                || list.len() >= MAX_ENERGY_METERS
                || list.iter().any(|m| m.equipment == entry.equipment_id)
            {
                skipped += 1;
                continue;
            }
            let mut meter = Meter::new(entry.equipment_id, entry.device_id, entry.accounted_wh);
            meter.hour = entry.hour.as_deref().and_then(parse_iso).unwrap_or(0);
            meter.day = entry.day.as_deref().and_then(parse_day).map_or(0, pack_day);
            meter.month = entry
                .month
                .as_deref()
                .and_then(parse_month)
                .map_or(0, pack_month);
            meter.year = entry.year.map_or(0, pack_year);
            (meter.hour_wh, meter.day_wh) = (entry.hour_wh, entry.day_wh);
            (meter.month_wh, meter.year_wh) = (entry.month_wh, entry.year_wh);
            if list.is_empty() {
                list.reserve_exact(MAX_ENERGY_METERS);
            }
            list.push(meter);
        }
        if skipped > 0 {
            log::warn!(
                "energy: file: {skipped} entries skipped (no such meter, a duplicate, or past {MAX_ENERGY_METERS})"
            );
        }
        self.list = list;
        Ok(())
    }
}

/// Sowel's four `equipment.data.changed` events of a meter, in order (R3.2), `previous` null.
pub fn emit_group(live: &crate::live::LiveHandle, meter: &Meter) {
    for (alias, value) in ALIASES.iter().zip(meter.values()) {
        live.emit(crate::live::Topic::Equipments, || {
            crate::live::EngineEvent::EquipmentDataChanged {
                equipment_id: meter.equipment,
                alias: (*alias).to_string(),
                value: Value::from(value),
                previous: Some(Value::Null),
            }
        });
    }
}
