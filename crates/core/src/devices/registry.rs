//! The devices of Solite, kept up to date from what the radio reports: added or completed at
//! pairing, values and `lastSeen` on each message, status from the time. No clock and no random
//! source of its own: the caller gives both. No I/O: the caller writes the snapshots.

use std::borrow::Cow;

use serde_json::{Number, Value};

use super::catalog::{self, DataSpec, OrderSpec};
use super::known::{self, Known, Reading};
use super::model::{
    Device, DeviceData, DeviceOrder, DeviceStatus, DeviceWithDetails, Id, PowerSource, Route,
    ValueType,
};
use super::radio_stats::RadioStats;
use super::time::format_iso;
use crate::home::CLOCK_SET_AFTER_MS;
use crate::live::{EngineEvent, LiveHandle, Topic};
use crate::memory::RadioResources;
use crate::orders::{DEFAULT_ENDPOINT, parse_eui64};
use crate::radio::measures::Value as MeasureValue;
use crate::radio::{
    Activity, CommandTarget, Enrollment, EnrollmentOutcome, MeasureEvent, PairingEvent,
    RouteUpdate, Sender,
};

/// Devices kept; one past it is not added.
pub const MAX_DEVICES: usize = 64;
/// Data of one device; one past it is not added.
pub const MAX_DATA: usize = 8;
/// The most Wh one counter report may credit (Sowel's `MAX_DELTA_WH`, its Zigbee2MQTT plugin's
/// `energy-counter.ts`): a bigger jump is a meter that was reset or replaced, and gives 0. Not a
/// memory bound, so not `pub` (`memory_worst_case.rs` lists the `pub` ones); `pub(crate)` for the
/// energy counters' credit (spec 096).
pub(crate) const MAX_DELTA_WH: f64 = 10_000.0;
/// The most Wh a counter may fall below the stored kWh value, at the conversion report only,
/// without a warning: the old value was rounded to 10 Wh (spec 090, R2).
const CONVERSION_GRACE_WH: f64 = 10.0;
/// Orders of one device; one past it is not added.
pub const MAX_ORDERS: usize = 4;
/// Announces remembered for devices not identified yet; the oldest is dropped past this.
const MAX_ANNOUNCES: usize = 16;
/// Devices refused for lack of room, remembered to say so once each; the oldest is dropped past
/// this.
const MAX_REFUSED: usize = 16;
/// (device, key) pairs of data refused for lack of room, remembered to say so once each; the
/// oldest is dropped past this.
const MAX_FULL_SAID: usize = 16;
/// Deleted devices remembered (see `Devices::deleted`); the oldest is dropped past it.
const MAX_DELETED: usize = 16;
/// A mains device silent this long is offline, in milliseconds (Zigbee2MQTT's availability).
const MAINS_TIMEOUT_MS: u64 = 10 * 60 * 1000;
/// A battery device, or one of unknown power, silent this long is offline.
const BATTERY_TIMEOUT_MS: u64 = 25 * 60 * 60 * 1000;
/// A mains device silent this long is pinged, a minute before `MAINS_TIMEOUT_MS`: Zigbee2MQTT's
/// availability pings a mains device before calling it offline, and a relay that keeps its state
/// reports it once an hour at most (`radio::measures::REPORTING`).
const PING_AFTER_MS: u64 = MAINS_TIMEOUT_MS - 60 * 1000;
/// A ping with no answer is sent again this long after, `PINGS_BEFORE_OFFLINE` times in all;
/// then one every `MAINS_TIMEOUT_MS` while the device stays silent, so it comes back online
/// once it answers.
const PING_RETRY_MS: u64 = 30 * 1000;
const PINGS_BEFORE_OFFLINE: u8 = 2;
/// Pings handed to the radio at once at most, and the time between two such batches: a turn
/// of the loop lasts about 50 ms, so after a restart 64 quiet devices are pinged over 16 s, not
/// in one burst the radio may refuse.
const MAX_PINGS_PER_BATCH: usize = 4;
const PING_BATCH_MS: u64 = 1000;
/// Bit 2 of the announce's capability byte: mains powered.
const CAPABILITY_MAINS: u8 = 0x04;
/// The longest device name, in characters.
pub const MAX_NAME_CHARS: usize = 64;

/// Random bytes from the caller; the error says why there are none.
pub type Random<'a> = &'a mut dyn FnMut(&mut [u8]) -> Result<(), String>;

fn eui_string(eui64: &[u8; 8]) -> String {
    let mut text = String::from("0x");
    for byte in eui64 {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// A UUID v4 from the caller's random bytes.
fn new_id(random: Random) -> Result<Id, String> {
    let mut bytes = [0u8; 16];
    random(&mut bytes)?;
    Ok(Id::from_random(bytes))
}

/// A number as JSON: a whole number without a decimal point (`100`, not `100.0`).
pub(crate) fn json_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        // Nothing is lost: the value is whole and below 1e15.
        return Value::from(value as i64);
    }
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// The devices, with what changed since the caller last wrote them.
#[derive(Debug, Default)]
pub struct Devices {
    /// At most `MAX_DEVICES`, in the order they were added.
    items: Vec<DeviceWithDetails>,
    /// A device was added, renamed, removed, or got data or orders.
    definitions: bool,
    /// A data that is not a number changed value, or a status changed (spec 085): saved 10
    /// minutes after the last readings write.
    states: bool,
    /// A numeric data was updated or a `lastSeen` moved (spec 085): saved every 60 minutes.
    measures: bool,
    /// (address, capability byte) of announces of devices not in `items`; at most
    /// `MAX_ANNOUNCES`.
    announces: Vec<([u8; 8], u8)>,
    /// At most `MAX_REFUSED`.
    refused: Vec<[u8; 8]>,
    /// (device, key) of the data refused for lack of room already logged. At most
    /// `MAX_FULL_SAID`; in RAM only.
    full_said: Vec<(Box<str>, &'static str)>,
    /// Devices deleted, so a setup still running for one does not bring it back; a new
    /// identification clears it. At most `MAX_DELETED`.
    deleted: Vec<Box<str>>,
    /// Where `device.status_changed` goes (spec 013), when the host listens.
    live: Option<LiveHandle>,
    /// The pings of the mains devices silent since `PING_AFTER_MS`: (device, last ping, pings
    /// since the device was last heard). At most one per device (`MAX_DEVICES`); in RAM only.
    pings: Vec<(Id, u64, u8)>,
    /// When the last batch of pings was handed to the radio.
    last_ping_batch: Option<u64>,
    /// The radio is stopped for the run (the safe mode): no device can be heard.
    unheard: bool,
    /// The messages of the paired devices (spec 114): fixed size, in RAM only.
    radio: RadioStats,
}

impl Devices {
    pub fn new() -> Self {
        Devices::default()
    }

    /// Where the devices tell their status changes.
    pub fn set_live(&mut self, live: LiveHandle) {
        self.live = Some(live);
    }

    /// Says whether the radio is stopped for the run (the safe mode): every device heard once then
    /// reads `offline` from the next `refresh_status` on, since its values no longer move.
    pub fn set_unheard(&mut self, unheard: bool) {
        self.unheard = unheard;
    }

    /// The devices read from storage, at most `MAX_DEVICES` (and `MAX_DATA` data and
    /// `MAX_ORDERS` orders each); nothing is marked as changed.
    pub fn from_list(mut list: Vec<DeviceWithDetails>) -> Self {
        list.truncate(MAX_DEVICES);
        for item in &mut list {
            if item.data.len() > MAX_DATA {
                log::warn!(
                    "devices: {}: {} data, {} not kept (at most {MAX_DATA})",
                    item.device.name,
                    item.data.len(),
                    item.data.len() - MAX_DATA
                );
            }
            item.data.truncate(MAX_DATA);
            item.orders.truncate(MAX_ORDERS);
            // Memory: what was read has no spare room.
            item.data.shrink_to_fit();
            item.orders.shrink_to_fit();
        }
        list.shrink_to_fit();
        // A date read in 1970 (a former boot, before its clock was set) is unknown: its boot is
        // gone, so it cannot be shifted.
        let mut forgot = false;
        for item in &mut list {
            let unset = |date: &mut Option<u64>| {
                if date.is_some_and(|d| d < CLOCK_SET_AFTER_MS) {
                    *date = None;
                    true
                } else {
                    false
                }
            };
            forgot |= unset(&mut item.device.last_seen);
            for data in &mut item.data {
                forgot |= unset(&mut data.last_updated);
                forgot |= unset(&mut data.last_changed);
            }
        }
        Devices {
            items: list,
            measures: forgot,
            ..Devices::default()
        }
    }

    /// Applies the readings of `device-values.json` over the devices read from `devices.json`
    /// (spec 082 R3): per device its status, `lastSeen` and `updatedAt` together when the file's
    /// pair (`lastSeen`, `updatedAt`, a missing time lowest) is greater or equal; per data, found by key,
    /// its value and times when the file's `lastUpdated` is greater or equal (a tie, two missing
    /// times included, applies the file: a reading taken before the clock was set survives). The newer of the two files
    /// wins, so a `devices.json` written after the readings keeps its own. A time before the
    /// clock was set is dropped (the boot that took it is gone) and the values are marked as
    /// changed. Returns the entries skipped (a device or a key not found).
    pub(crate) fn apply_values(&mut self, file: Vec<super::persist::ValuesIn>) -> usize {
        let unknown = |date: Option<u64>| date.filter(|d| *d >= CLOCK_SET_AFTER_MS);
        // A time that was there and is dropped.
        let dropped = |date: Option<u64>| date.is_some() && unknown(date).is_none();
        let (mut skipped, mut forgot) = (0, false);
        for entry in file {
            let Some(item) = self.items.iter_mut().find(|d| d.device.id == entry.id) else {
                skipped += 1;
                continue;
            };
            forgot |= dropped(entry.last_seen) || dropped(entry.updated_at);
            let (last_seen, updated_at) = (unknown(entry.last_seen), unknown(entry.updated_at));
            let device = &mut item.device;
            if (last_seen, updated_at) >= (device.last_seen, Some(device.updated_at)) {
                device.status = entry.status;
                device.last_seen = last_seen;
                if let Some(updated_at) = updated_at {
                    device.updated_at = updated_at;
                }
            }
            for (key, value, last_updated, last_changed) in entry.data {
                let Some(data) = item.data.iter_mut().find(|d| *d.key == *key) else {
                    skipped += 1;
                    continue;
                };
                forgot |= dropped(last_updated) || dropped(last_changed);
                let (last_updated, last_changed) = (unknown(last_updated), unknown(last_changed));
                if last_updated >= data.last_updated {
                    data.value = value;
                    data.last_updated = last_updated;
                    data.last_changed = last_changed;
                }
            }
        }
        if forgot {
            self.measures = true;
        }
        skipped
    }

    /// The box's clock was just set: moves every date taken before it (still in 1970) forward by
    /// the jump. Marks the measures as changed, and the definitions when a `createdAt` moved (a
    /// definition field, spec 082). True when a date moved.
    pub fn shift_before_clock(&mut self, jump: u64) -> bool {
        self.radio.shift_before_clock(jump);
        let mut moved = false;
        let shift = |date: &mut u64| {
            if *date < CLOCK_SET_AFTER_MS {
                *date = date.saturating_add(jump);
                true
            } else {
                false
            }
        };
        let shift_opt = |date: &mut Option<u64>| date.as_mut().is_some_and(shift);
        for item in &mut self.items {
            moved |= shift_opt(&mut item.device.last_seen);
            if shift(&mut item.device.created_at) {
                moved = true;
                self.definitions = true;
            }
            moved |= shift(&mut item.device.updated_at);
            for data in &mut item.data {
                moved |= shift_opt(&mut data.last_updated);
                moved |= shift_opt(&mut data.last_changed);
            }
        }
        if moved {
            self.measures = true;
        }
        moved
    }

    pub fn list(&self) -> &[DeviceWithDetails] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&DeviceWithDetails> {
        let id = Id::parse(id)?;
        self.items.iter().find(|d| d.device.id == id)
    }

    pub fn get_by_id(&self, id: &Id) -> Option<&DeviceWithDetails> {
        self.items.iter().find(|d| d.device.id == *id)
    }

    /// The device and the data with this id.
    pub fn data_of(&self, data_id: &Id) -> Option<(&Device, &DeviceData)> {
        self.items.iter().find_map(|item| {
            item.data
                .iter()
                .find(|d| d.id == *data_id)
                .map(|d| (&item.device, d))
        })
    }

    /// The device and the order with this id.
    pub fn order_of(&self, order_id: &Id) -> Option<(&Device, &DeviceOrder)> {
        self.items.iter().find_map(|item| {
            item.orders
                .iter()
                .find(|o| o.id == *order_id)
                .map(|o| (&item.device, o))
        })
    }

    /// Puts a device in a zone (`None`: in none). The caller checked that the zone exists.
    /// `None` when there is no such device.
    pub fn set_zone(&mut self, id: &str, zone: Option<Id>, now: u64) -> Option<Device> {
        let id = Id::parse(id)?;
        let index = self.items.iter().position(|d| d.device.id == id)?;
        if self.items[index].device.zone_id != zone {
            self.items[index].device.zone_id = zone;
            self.touch(index, now);
            self.emit_updated(index);
        }
        Some(self.items[index].device.clone())
    }

    /// `device.updated` with the whole device (D129): the Sowel the box is attached to mirrors
    /// the name and the zone from it, where Sowel's own bus has no event for them.
    fn emit_updated(&self, index: usize) {
        if let Some(live) = &self.live {
            let device = &self.items[index].device;
            live.emit(Topic::Devices, || EngineEvent::DeviceUpdated {
                device: device.clone(),
            });
        }
    }

    /// Every device in a zone `known` does not accept goes in none (a file edited by hand, a
    /// crash between two files). True when one changed.
    pub fn fix_zones(&mut self, known: &dyn Fn(&str) -> bool) -> bool {
        let mut changed = false;
        for item in &mut self.items {
            if item.device.zone_id.is_some_and(|z| !known(&z.to_string())) {
                item.device.zone_id = None;
                changed = true;
            }
        }
        if changed {
            self.definitions = true;
        }
        changed
    }

    /// The devices of a zone that is gone are in none.
    pub fn clear_zone(&mut self, zone: &str, now: u64) {
        for index in 0..self.items.len() {
            if self.items[index]
                .device
                .zone_id
                .is_some_and(|z| z.to_string() == zone)
            {
                self.items[index].device.zone_id = None;
                self.touch(index, now);
                self.emit_updated(index);
            }
        }
    }

    /// A copy of the devices (tests and tools; the save path does not copy).
    pub fn snapshot(&self) -> Vec<DeviceWithDetails> {
        self.items.clone()
    }

    /// The devices as the JSON list that is saved, compact, in a buffer of the exact size.
    pub fn to_json(&self) -> Result<String, String> {
        super::persist::to_json(&super::persist::Stored(&self.items))
            .ok_or_else(|| "cannot serialise the devices".into())
    }

    /// (definitions changed, readings changed: states or measures) since they were last cleared.
    pub fn changes(&self) -> (bool, bool) {
        (self.definitions, self.states || self.measures)
    }

    /// (states changed, measures changed) since the readings were last cleared (spec 085).
    pub fn reading_changes(&self) -> (bool, bool) {
        (self.states, self.measures)
    }

    pub fn clear_changes(&mut self) {
        self.definitions = false;
        self.states = false;
        self.measures = false;
    }

    /// `devices.json` is being written: it holds the definitions and the readings.
    pub fn clear_definitions_and_values(&mut self) {
        self.clear_changes();
    }

    /// `device-values.json` is being written: the readings only.
    pub fn clear_values(&mut self) {
        self.states = false;
        self.measures = false;
    }

    pub fn mark_definitions_changed(&mut self) {
        self.definitions = true;
    }

    pub fn mark_states_changed(&mut self) {
        self.states = true;
    }

    pub fn mark_measures_changed(&mut self) {
        self.measures = true;
    }

    fn index_of(&self, eui64: &[u8; 8]) -> Option<usize> {
        let text = eui_string(eui64);
        self.items
            .iter()
            .position(|d| *d.device.source_device_id == *text)
    }

    fn touch(&mut self, index: usize, now: u64) {
        self.items[index].device.updated_at = now;
        self.definitions = true;
    }

    /// The index of the device, adding it when it is new. `Ok(None)` when there is no room
    /// (`note` then gets the line to show, once per device).
    fn ensure(
        &mut self,
        eui64: [u8; 8],
        manufacturer: Option<&str>,
        model: Option<&str>,
        now: u64,
        random: Random,
        note: &mut Vec<String>,
    ) -> Result<Option<usize>, String> {
        if let Some(index) = self.index_of(&eui64) {
            return Ok(Some(index));
        }
        if self.items.len() >= MAX_DEVICES {
            if !self.refused.contains(&eui64) {
                if self.refused.len() >= MAX_REFUSED {
                    self.refused.remove(0);
                }
                self.refused.push(eui64);
                note.push(format!(
                    "pairing: device store full ({MAX_DEVICES}), {} ignored",
                    eui_string(&eui64)
                ));
            }
            return Ok(None);
        }
        let text = eui_string(&eui64);
        let last4 = &text[text.len() - 4..];
        let name = match model {
            Some(model) => format!("{model} {last4}"),
            None => format!("Zigbee {last4}"),
        };
        let power_source = match self.announces.iter().position(|(e, _)| *e == eui64) {
            Some(i) => power_of(self.announces.remove(i).1),
            None => PowerSource::Unknown,
        };
        let device = Device {
            id: new_id(random)?,
            source_device_id: text.into_boxed_str(),
            name: name.into_boxed_str(),
            manufacturer: manufacturer.map(Box::from),
            model: model.map(Box::from),
            zone_id: None,
            status: DeviceStatus::Unknown,
            power_source,
            last_seen: Some(now),
            created_at: now,
            updated_at: now,
        };
        self.items.push(DeviceWithDetails {
            device,
            data: Vec::new(),
            orders: Vec::new(),
            route: Route::default(),
        });
        self.definitions = true;
        self.refused.retain(|e| *e != eui64);
        let index = self.items.len() - 1;
        // Sowel's `device.discovered`, on first discovery only; built when a client listens.
        if let Some(live) = &self.live {
            let device = &self.items[index].device;
            live.emit(Topic::Devices, || EngineEvent::DeviceDiscovered {
                device: device.clone(),
            });
        }
        Ok(Some(index))
    }

    /// A device was identified: added if new (named `<model> <last 4 digits>`), else its
    /// manufacturer and model are brought up to date. Returns the lines to show.
    pub fn identified(
        &mut self,
        eui64: [u8; 8],
        manufacturer: Option<&str>,
        model: Option<&str>,
        now: u64,
        random: Random,
    ) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        self.deleted.retain(|d| **d != *eui_string(&eui64));
        let existed = self.index_of(&eui64).is_some();
        let Some(index) = self.ensure(eui64, manufacturer, model, now, random, &mut notes)? else {
            return Ok(notes);
        };
        if existed {
            let device = &mut self.items[index].device;
            let mut changed = false;
            if manufacturer.is_some() && device.manufacturer.as_deref() != manufacturer {
                device.manufacturer = manufacturer.map(Box::from);
                changed = true;
            }
            if model.is_some() && device.model.as_deref() != model {
                device.model = model.map(Box::from);
                changed = true;
            }
            if changed {
                self.touch(index, now);
            }
        }
        // A model of the table gets the data and orders its entry gives (spec 097, R1), as if
        // their reporting had been set up.
        let listed = self.items[index]
            .device
            .model
            .as_deref()
            .map(|m| m.trim_matches([' ', '\0']))
            .and_then(known::find)
            .and_then(known::entry);
        if let Some(entry) = listed {
            self.add_given(index, entry, now, random)?;
        }
        self.mark_seen(index, now);
        self.refresh_status(now);
        Ok(notes)
    }

    /// The entry of the table of known models the device at `index` has.
    fn known_entry(&self, index: usize) -> Option<&'static Known> {
        // Looked up per use, no index kept (memory budget): a handful of short compares.
        known::entry(known_at_load(self.items.get(index)?)?)
    }

    /// The data and orders a known model's entry gives (R1): its clusters', then its IAS zone
    /// type's.
    fn add_given(
        &mut self,
        index: usize,
        entry: &Known,
        now: u64,
        random: Random,
    ) -> Result<(), String> {
        let mut added = false;
        for cluster in entry.given {
            for spec in catalog::data_for_cluster(*cluster) {
                added |= self.add_data(index, spec, random)?;
            }
            for spec in catalog::orders_for_cluster(*cluster) {
                added |= self.add_order(index, spec, random)?;
            }
        }
        if let Some(zone_type) = entry.zone {
            for spec in catalog::data_for_zone_type(zone_type) {
                added |= self.add_data(index, spec, random)?;
            }
        }
        if added {
            crate::sort::sort_by_key(&mut self.items[index].orders, |o| {
                catalog::order_rank(&o.key)
            });
            self.items[index].orders.shrink_to_fit();
            self.sorted(index, now);
        }
        Ok(())
    }

    /// The reporting of these clusters was set up: the device gets their data and orders (the
    /// ones it has are kept, none is duplicated). Returns the lines to show.
    pub fn reporting_configured(
        &mut self,
        eui64: [u8; 8],
        clusters: &[u16],
        now: u64,
        random: Random,
    ) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        if self.was_deleted(&eui64) {
            return Ok(notes);
        }
        let Some(index) = self.ensure(eui64, None, None, now, random, &mut notes)? else {
            return Ok(notes);
        };
        let mut added = false;
        for cluster in clusters {
            for spec in catalog::data_for_cluster(*cluster) {
                added |= self.add_data(index, spec, random)?;
            }
            for spec in catalog::orders_for_cluster(*cluster) {
                added |= self.add_order(index, spec, random)?;
            }
        }
        if added {
            // The order of the table of spec 008, whatever the order the clusters came in.
            crate::sort::sort_by_key(&mut self.items[index].data, |d| catalog::data_rank(&d.key));
            crate::sort::sort_by_key(&mut self.items[index].orders, |o| {
                catalog::order_rank(&o.key)
            });
            // Memory: no spare room kept for data and orders that have a bound.
            self.items[index].data.shrink_to_fit();
            self.items[index].orders.shrink_to_fit();
            self.touch(index, now);
        }
        self.mark_seen(index, now);
        self.refresh_status(now);
        Ok(notes)
    }

    /// The outputs of a relay with two outputs or more were set up (spec 093, D119): each gets its
    /// data and its order `state_l<n>` (`n` its endpoint), added before the data of the device's
    /// other clusters so that they are kept first under `MAX_DATA`; the device's route keeps its
    /// main endpoint, whatever output speaks.
    pub fn outputs_configured(
        &mut self,
        eui64: [u8; 8],
        outputs: &[u8],
        main_endpoint: u8,
        now: u64,
        random: Random,
    ) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        if self.was_deleted(&eui64) {
            return Ok(notes);
        }
        let Some(index) = self.ensure(eui64, None, None, now, random, &mut notes)? else {
            return Ok(notes);
        };
        let mut added = false;
        let mut endpoints = outputs.to_vec();
        crate::sort::sort(&mut endpoints);
        for endpoint in endpoints {
            if let Some(spec) = catalog::output_data(endpoint) {
                added |= self.add_data(index, spec, random)?;
            }
            if let Some(spec) = catalog::output_order(endpoint) {
                added |= self.add_order(index, spec, random)?;
            }
        }
        let route = &mut self.items[index].route;
        if route.endpoint != Some(main_endpoint) {
            route.endpoint = Some(main_endpoint);
            self.definitions = true;
        }
        if added {
            self.sorted(index, now);
            crate::sort::sort_by_key(&mut self.items[index].orders, |o| {
                catalog::order_rank(&o.key)
            });
            self.items[index].orders.shrink_to_fit();
            self.touch(index, now);
        }
        self.mark_seen(index, now);
        self.refresh_status(now);
        Ok(notes)
    }

    /// The enrollment of an IAS zone device ended: unless it failed, the device gets the data of
    /// its zone type (the ones it has are kept). Returns the lines to show.
    pub fn zone_enrolled(
        &mut self,
        eui64: [u8; 8],
        enrollment: &Enrollment,
        now: u64,
        random: Random,
    ) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        let Some(zone_type) = enrollment
            .zone_type
            .filter(|_| enrollment.outcome != EnrollmentOutcome::Failed)
        else {
            return Ok(notes);
        };
        if self.was_deleted(&eui64) {
            return Ok(notes);
        }
        let Some(index) = self.ensure(eui64, None, None, now, random, &mut notes)? else {
            return Ok(notes);
        };
        let mut added = false;
        for spec in catalog::data_for_zone_type(zone_type) {
            added |= self.add_data(index, spec, random)?;
        }
        if added {
            self.sorted(index, now);
        }
        Ok(notes)
    }

    /// Puts the data of a device in the order of the table of spec 008, with no spare room.
    fn sorted(&mut self, index: usize, now: u64) {
        crate::sort::sort_by_key(&mut self.items[index].data, |d| catalog::data_rank(&d.key));
        self.items[index].data.shrink_to_fit();
        self.touch(index, now);
    }

    fn add_data(&mut self, index: usize, spec: &DataSpec, random: Random) -> Result<bool, String> {
        let item = &self.items[index];
        if item.data.iter().any(|d| d.key == spec.key) {
            return Ok(false);
        }
        if item.data.len() >= MAX_DATA {
            let id = &item.device.source_device_id;
            if !self
                .full_said
                .iter()
                .any(|(d, k)| **d == **id && *k == spec.key)
            {
                log::warn!("{id}: more than {MAX_DATA} data, {} not added", spec.key);
                if self.full_said.len() >= MAX_FULL_SAID {
                    self.full_said.remove(0);
                }
                self.full_said.push((id.clone(), spec.key));
            }
            return Ok(false);
        }
        let data = DeviceData {
            id: new_id(random)?,
            key: Cow::Borrowed(spec.key),
            value_type: spec.value_type,
            category: Cow::Borrowed(spec.category),
            value: Value::Null,
            unit: spec.unit.map(Cow::Borrowed),
            last_updated: None,
            last_changed: None,
        };
        self.items[index].data.push(data);
        Ok(true)
    }

    fn add_order(
        &mut self,
        index: usize,
        spec: &OrderSpec,
        random: Random,
    ) -> Result<bool, String> {
        let item = &self.items[index];
        if item.orders.iter().any(|o| o.key == spec.key) {
            return Ok(false);
        }
        if item.orders.len() >= MAX_ORDERS {
            log::warn!(
                "{}: more than {MAX_ORDERS} orders, {} not added",
                item.device.source_device_id,
                spec.key
            );
            return Ok(false);
        }
        let order = DeviceOrder {
            id: new_id(random)?,
            key: Cow::Borrowed(spec.key),
            value_type: spec.value_type,
            category: Some(Cow::Borrowed(spec.category)),
            min: spec.min,
            max: spec.max,
            value_on: spec.value_on.map(Cow::Borrowed),
            value_off: spec.value_off.map(Cow::Borrowed),
        };
        self.items[index].orders.push(order);
        Ok(true)
    }

    fn mark_seen(&mut self, index: usize, now: u64) {
        self.items[index].device.last_seen = Some(now);
        self.radio.record(now);
        self.measures = true;
        let id = self.items[index].device.id;
        self.pings.retain(|(p, _, _)| *p != id);
    }

    /// The mains devices to ping now (Zigbee2MQTT's availability): silent for `PING_AFTER_MS`,
    /// never pinged since, or last pinged `PING_RETRY_MS` ago (the first `PINGS_BEFORE_OFFLINE`
    /// pings) or `MAINS_TIMEOUT_MS` ago (the next ones). At most `MAX_PINGS_PER_BATCH`, one
    /// batch every `PING_BATCH_MS`. A device that answers is heard, which clears its pings; one
    /// never heard (`lastSeen` null) is not pinged.
    pub fn due_pings(&mut self, now: u64) -> Vec<CommandTarget> {
        if self
            .last_ping_batch
            .is_some_and(|at| now.saturating_sub(at) < PING_BATCH_MS && now >= at)
        {
            return Vec::new();
        }
        let ids: Vec<Id> = self.items.iter().map(|d| d.device.id).collect();
        self.pings.retain(|(id, _, _)| ids.contains(id));
        let mut due = Vec::new();
        for item in &self.items {
            if due.len() >= MAX_PINGS_PER_BATCH {
                break;
            }
            let device = &item.device;
            let Some(seen) = device.last_seen else {
                continue;
            };
            if device.power_source != PowerSource::Mains || now.saturating_sub(seen) < PING_AFTER_MS
            {
                continue;
            }
            let Some(eui64) = parse_eui64(&device.source_device_id) else {
                continue;
            };
            match self.pings.iter_mut().find(|(id, _, _)| *id == device.id) {
                None => self.pings.push((device.id, now, 1)),
                Some((_, at, count)) => {
                    let wait = if *count < PINGS_BEFORE_OFFLINE {
                        PING_RETRY_MS
                    } else {
                        MAINS_TIMEOUT_MS
                    };
                    if now.saturating_sub(*at) < wait {
                        continue;
                    }
                    *at = now;
                    *count = count.saturating_add(1);
                }
            }
            due.push(CommandTarget {
                eui64,
                nwk: item.route.nwk,
                endpoint: item.route.endpoint.unwrap_or(DEFAULT_ENDPOINT),
            });
        }
        if !due.is_empty() {
            self.last_ping_batch = Some(now);
        }
        due
    }

    /// The device announced itself: its power source, from the capability byte. Remembered for
    /// a device not added yet.
    pub fn announced(&mut self, eui64: [u8; 8], capability: u8, now: u64) {
        let Some(index) = self.index_of(&eui64) else {
            self.announces.retain(|(e, _)| *e != eui64);
            if self.announces.len() >= MAX_ANNOUNCES {
                self.announces.remove(0);
            }
            self.announces.push((eui64, capability));
            return;
        };
        let power = power_of(capability);
        if self.items[index].device.power_source != power {
            self.items[index].device.power_source = power;
            self.touch(index, now);
        }
        self.mark_seen(index, now);
        self.refresh_status(now);
    }

    /// The engine's first turn: the radio's silence is counted from it before any message
    /// (spec 114).
    pub fn start_radio(&mut self, now: u64) {
        self.radio.start(now);
    }

    /// What the radio heard from the paired devices (spec 114, `GET /system/resources`). The
    /// silence limit is 10 minutes when a paired device is on mains (its pings make it answer),
    /// else 25 hours (battery devices and those of unknown power); none with no device.
    pub fn radio_resources(&self, now: u64) -> RadioResources {
        let limit_min = if self.items.is_empty() {
            None
        } else if self
            .items
            .iter()
            .any(|d| d.device.power_source == PowerSource::Mains)
        {
            Some((MAINS_TIMEOUT_MS / 60_000) as u32)
        } else {
            Some((BATTERY_TIMEOUT_MS / 60_000) as u32)
        };
        RadioResources {
            last_message_at: self.radio.last_message().map(format_iso),
            per_hour: self.radio.per_hour(now),
            devices: self.items.len(),
            silent_after_min: limit_min,
            silent: limit_min.is_some_and(|min| self.radio.silent(now, u64::from(min) * 60_000)),
        }
    }

    /// The device sent a message: `lastSeen`. A sender known by its network address only, or
    /// not in the store, is ignored.
    pub fn seen(&mut self, sender: Sender, now: u64) {
        let Sender::Eui64(eui64) = sender else {
            return;
        };
        if let Some(index) = self.index_of(&eui64) {
            self.mark_seen(index, now);
            self.refresh_status(now);
        }
    }

    /// How a device is reached, as its messages told: a change is a change of definitions (written
    /// by the saver's next write; it is rare). A device not in the store is ignored. A multi-output
    /// relay's endpoint is kept (spec 093): its address still follows the frames.
    pub fn set_route(&mut self, update: &RouteUpdate) {
        let Some(index) = self.index_of(&update.eui64) else {
            return;
        };
        // A multi-output relay keeps its main endpoint (spec 093): its outputs' reports come from
        // several endpoints and would move it, and rewrite `devices.json`, at every frame.
        let multi_output = self.items[index]
            .data
            .iter()
            .any(|d| catalog::output_endpoint(&d.key).is_some());
        // A model that pins its main endpoint (spec 097, R8) keeps it once the pairing set it
        // there (`pin_endpoint`: only when the device lists it); any other device is as before.
        let pinned = self.known_entry(index).and_then(|k| k.endpoint);
        let route = &mut self.items[index].route;
        let pinned = pinned.filter(|e| route.endpoint == Some(*e));
        let new = Route {
            nwk: Some(update.nwk),
            endpoint: if let Some(endpoint) = pinned {
                Some(endpoint)
            } else if multi_output {
                route.endpoint
            } else {
                update.endpoint.or(route.endpoint)
            },
        };
        if *route != new {
            // The endpoint of a device with no order (a remote, whose buttons have their own) is
            // followed in RAM only: nothing is sent to it, and it would rewrite `devices.json` at
            // each change of button. It is written with the next change of definitions.
            let moved = route.nwk != new.nwk;
            *route = new;
            self.definitions |= moved || !self.items[index].orders.is_empty();
        }
    }

    /// A model that pins its main endpoint (spec 097, R8) has its route there as soon as it is
    /// set up, so that an order sent before any frame goes to the right endpoint.
    fn pin_endpoint(&mut self, eui64: [u8; 8], main_endpoint: u8) {
        let Some(index) = self.index_of(&eui64) else {
            return;
        };
        if self.known_entry(index).and_then(|k| k.endpoint) == Some(main_endpoint)
            && self.items[index].route.endpoint != Some(main_endpoint)
        {
            self.items[index].route.endpoint = Some(main_endpoint);
            self.definitions = true;
        }
    }

    /// The device with this address, for sending it an order.
    pub fn by_eui64(&self, eui64: &[u8; 8]) -> Option<&DeviceWithDetails> {
        self.index_of(eui64).map(|i| &self.items[i])
    }

    /// The measures of a message: the matching data get their value. A measure the device has
    /// no data for, and a device not in the store, are ignored. The `alarm` of a zone sets the
    /// zone's data the device has. The first time a zone status bit is set, `tamper` or
    /// `battery_low` is added (spec 009, R4.5): every path goes through here, so none can miss it.
    pub fn measures(
        &mut self,
        event: &MeasureEvent,
        now: u64,
        random: Random,
    ) -> Result<(), String> {
        self.measures_with(event, now, random, &mut |_, _, _| {})
    }

    /// `measures`, telling `updated` each data that got a value (changed or not): its device,
    /// the data as it is now, and the value it had. The home turns these into the events
    /// recipes and clients listen to.
    pub fn measures_with(
        &mut self,
        event: &MeasureEvent,
        now: u64,
        random: Random,
        updated: &mut dyn FnMut(&Device, &DeviceData, &Value),
    ) -> Result<(), String> {
        let Sender::Eui64(eui64) = event.sender else {
            return Ok(());
        };
        let Some(index) = self.index_of(&eui64) else {
            return Ok(());
        };
        // A known model's own reading of the frame comes before the generic application (R3,
        // R5 to R7).
        let read;
        let event = match self.known_entry(index) {
            Some(entry) => {
                let data = &self.items[index].data;
                let has_contact = data.iter().any(|d| d.key == "contact");
                let mut measures = known::read(entry, &event.measures, has_contact);
                // A door sensor paired again over its old light keeps both: its `state` follows
                // the On/Off reports next to its `contact` (R5).
                if entry.reading == Reading::LumiContact
                    && has_contact
                    && data.iter().any(|d| d.key == "state")
                {
                    measures.extend(event.measures.iter().filter(|m| m.kind == "on_off_state"));
                }
                read = MeasureEvent {
                    sender: event.sender,
                    endpoint: event.endpoint,
                    measures,
                };
                &read
            }
            None => event,
        };
        let mut added = false;
        for measure in &event.measures {
            if let (Some(spec), MeasureValue::Bool(true)) =
                (catalog::data_for_zone_flag(measure.kind), measure.value)
            {
                added |= self.add_data(index, &spec, random)?;
            }
        }
        if added {
            self.sorted(index, now);
        }
        let converted = self.prepare_electrical(index, event, now, random)?;
        for measure in &event.measures {
            let DeviceWithDetails { device, data, .. } = &mut self.items[index];
            if measure.kind == "energy_total" {
                // The counter and the Wh since the previous one (spec 090); both are numbers.
                if let MeasureValue::Number(counter) = measure.value {
                    apply_counter(device, data, counter, converted, now, updated);
                }
                continue;
            }
            if measure.kind == "alarm" {
                // The zone's data: `contact` is true when closed, the alarm bit clear.
                let data = data
                    .iter_mut()
                    .find(|d| catalog::ZONE_KEYS.contains(&&*d.key));
                if let (Some(data), MeasureValue::Bool(alarm)) = (data, measure.value) {
                    let on = if data.key == "contact" { !alarm } else { alarm };
                    let previous = set_value(data, Value::Bool(on), now);
                    self.states |= state_changed(data, &previous);
                    updated(device, data, &previous);
                }
                continue;
            }
            if colour_field(measure.kind).is_some() {
                // Merged into the `color` object once the frame is read, below.
                continue;
            }
            let Some(key) = catalog::key_for_measure(measure.kind) else {
                continue;
            };
            // An On/Off report goes to its output's data when the device has outputs (spec 093).
            let key = if measure.kind == "on_off_state" {
                match on_off_key(data, event.endpoint, key) {
                    Some(key) => key,
                    None => continue,
                }
            } else {
                key
            };
            let Some(data) = data.iter_mut().find(|d| d.key == key) else {
                continue;
            };
            // One `voltage` per device: the mains' (V) wins over a battery's (mV).
            let mains = data.unit.as_deref() == Some("V");
            if mains != (measure.kind == "mains_voltage") && key == "voltage" {
                continue;
            }
            let value = match (measure.value, data.value_type) {
                (MeasureValue::Number(n), ValueType::Number) => {
                    json_number(measure.device_value.unwrap_or(n))
                }
                (MeasureValue::Bool(on), ValueType::Boolean) => Value::Bool(on),
                (MeasureValue::Action(action), ValueType::Text) => Value::String(action.name()),
                _ => continue,
            };
            let previous = set_value(data, value, now);
            self.states |= state_changed(data, &previous);
            updated(device, data, &previous);
        }
        self.merge_colour(index, event, now, updated);
        self.mark_seen(index, now);
        self.refresh_status(now);
        Ok(())
    }

    /// What the measures of one frame need before their values are set (spec 090): a stored
    /// kWh `energy` is converted at the first counter report, and the mains voltage and the
    /// power factor are added at their first valid reading. True when a stored device was
    /// converted by this frame.
    fn prepare_electrical(
        &mut self,
        index: usize,
        event: &MeasureEvent,
        now: u64,
        random: Random,
    ) -> Result<bool, String> {
        let mut changed = false;
        let mut converted = false;
        for measure in &event.measures {
            match measure.kind {
                "energy_total" => {
                    let done = self.convert_energy(index, random)?;
                    converted |= done;
                    changed |= done;
                }
                "mains_voltage" => changed |= self.add_mains_voltage(index, random)?,
                "power_factor" => {
                    if let Some(spec) = catalog::data_for_reading(measure.kind) {
                        changed |= self.add_data(index, &spec, random)?;
                    }
                }
                _ => {}
            }
        }
        if changed {
            self.sorted(index, now);
        }
        Ok(converted)
    }

    /// The first mains voltage of a device: its `voltage` data is added, or, when it has a
    /// battery's (mV), turned into the mains' (V) with its value reset. True when the data
    /// changed.
    fn add_mains_voltage(&mut self, index: usize, random: Random) -> Result<bool, String> {
        let existing = self.items[index]
            .data
            .iter()
            .position(|d| d.key == "voltage");
        let Some(at) = existing else {
            let Some(spec) = catalog::data_for_reading("mains_voltage") else {
                return Ok(false);
            };
            return self.add_data(index, &spec, random);
        };
        let data = &mut self.items[index].data[at];
        if data.unit.as_deref() == Some("V") {
            return Ok(false);
        }
        data.unit = Some(Cow::Borrowed("V"));
        data.value = Value::Null;
        data.last_updated = None;
        data.last_changed = None;
        Ok(true)
    }

    /// A stored device with a kWh `energy` (paired before spec 090): at its first counter report
    /// the data becomes the Wh `energy` (same id, value 0) and `energy_total` is added with the
    /// old value. A device with no room for the second data has its `energy` turned into
    /// `energy_total` in place (same id), and no Wh `energy`. True when it converted something.
    fn convert_energy(&mut self, index: usize, random: Random) -> Result<bool, String> {
        let item = &self.items[index];
        let Some(at) = item
            .data
            .iter()
            .position(|d| d.key == "energy" && d.unit.as_deref() == Some("kWh"))
        else {
            return Ok(false);
        };
        let has_total = item.data.iter().any(|d| d.key == "energy_total");
        let room = item.data.len() < MAX_DATA;
        let total_id = if !has_total && room {
            Some(new_id(random)?)
        } else {
            None
        };
        if !has_total && !room {
            log::warn!(
                "{}: {MAX_DATA} data, no room for energy_total: energy is the counter, in kWh",
                item.device.source_device_id
            );
        }
        let data = &mut self.items[index].data[at];
        if let Some(id) = total_id {
            let total = DeviceData {
                id,
                key: Cow::Borrowed("energy_total"),
                value_type: ValueType::Number,
                category: Cow::Borrowed("generic"),
                value: data.value.clone(),
                unit: Some(Cow::Borrowed("kWh")),
                last_updated: data.last_updated,
                last_changed: data.last_changed,
            };
            data.category = Cow::Borrowed("energy");
            data.unit = Some(Cow::Borrowed("Wh"));
            data.value = Value::from(0);
            data.last_updated = None;
            data.last_changed = None;
            self.items[index].data.push(total);
        } else if has_total {
            data.unit = Some(Cow::Borrowed("Wh"));
            data.value = Value::from(0);
            data.last_updated = None;
            data.last_changed = None;
        } else {
            data.key = Cow::Borrowed("energy_total");
            data.category = Cow::Borrowed("generic");
        }
        Ok(true)
    }

    /// The colour measures of one frame, merged into the `color` object (Zigbee2MQTT's, spec 031)
    /// with one update. The fields received replace theirs; a frame that carries a field of one
    /// group (`x`, `y` or `hue`, `saturation`) and none of the other drops the other group, whose
    /// values would contradict the new colour. Of the previous value only the numeric `x`, `y`,
    /// `hue`, `saturation` are kept: the object never holds more than these four fields.
    fn merge_colour(
        &mut self,
        index: usize,
        event: &MeasureEvent,
        now: u64,
        updated: &mut dyn FnMut(&Device, &DeviceData, &Value),
    ) {
        let received: Vec<(&'static str, f64)> = event
            .measures
            .iter()
            .filter_map(|m| match (colour_field(m.kind), m.value) {
                (Some(field), MeasureValue::Number(n)) => Some((field, n)),
                _ => None,
            })
            .take(COLOUR_FIELDS.len())
            .collect();
        if received.is_empty() {
            return;
        }
        let DeviceWithDetails { device, data, .. } = &mut self.items[index];
        let Some(data) = data
            .iter_mut()
            .find(|d| d.key == "color" && d.value_type == ValueType::Json)
        else {
            return;
        };
        let has_xy = received.iter().any(|(f, _)| *f == "x" || *f == "y");
        let has_hs = received
            .iter()
            .any(|(f, _)| *f == "hue" || *f == "saturation");
        let mut object = serde_json::Map::new();
        if let Value::Object(previous) = &data.value {
            for field in COLOUR_FIELDS {
                let in_xy = field == "x" || field == "y";
                if (in_xy && has_hs && !has_xy) || (!in_xy && has_xy && !has_hs) {
                    continue;
                }
                if let Some(number @ Value::Number(_)) = previous.get(field) {
                    object.insert(field.to_string(), number.clone());
                }
            }
        }
        for (field, value) in received {
            object.insert(field.to_string(), json_number(value));
        }
        let previous = set_value(data, Value::Object(object), now);
        self.states |= state_changed(data, &previous);
        updated(device, data, &previous);
    }

    /// Applies one event of the radio. Returns the lines to show.
    pub fn apply(
        &mut self,
        event: &PairingEvent,
        now: u64,
        random: Random,
    ) -> Result<Vec<String>, String> {
        match event {
            PairingEvent::Identified {
                eui64,
                manufacturer,
                model,
            } => self.identified(
                *eui64,
                manufacturer.as_deref(),
                model.as_deref(),
                now,
                random,
            ),
            PairingEvent::ReportingConfigured {
                eui64,
                ok,
                enrollment,
                outputs,
                main_endpoint,
                ..
            } => {
                // The outputs first, so that their data are kept first under `MAX_DATA`.
                let mut notes = Vec::new();
                if !outputs.is_empty() {
                    notes.extend(self.outputs_configured(
                        *eui64,
                        outputs,
                        *main_endpoint,
                        now,
                        random,
                    )?);
                }
                notes.extend(self.reporting_configured(*eui64, ok, now, random)?);
                if let Some(enrollment) = enrollment {
                    notes.extend(self.zone_enrolled(*eui64, enrollment, now, random)?);
                }
                self.pin_endpoint(*eui64, *main_endpoint);
                Ok(notes)
            }
            PairingEvent::ReportsByItself { eui64, enrollment } => {
                let mut notes = Vec::new();
                if let Some(enrollment) = enrollment {
                    notes.extend(self.zone_enrolled(*eui64, enrollment, now, random)?);
                }
                Ok(notes)
            }
            PairingEvent::Measures(event) => {
                self.measures(event, now, random)?;
                Ok(Vec::new())
            }
            _ => Ok(Vec::new()),
        }
    }

    /// The motion sensors of the table that report only "motion" (spec 097, R7) have their
    /// `occupancy` turned false `MOTION_TIMEOUT_MS` after the last report that set it true (or
    /// at once when its `lastUpdated` is unknown); a `lastUpdated` after `now` counts as now.
    /// `updated` is told as for a measure. True when something changed.
    pub fn expire_motion(
        &mut self,
        now: u64,
        updated: &mut dyn FnMut(&Device, &DeviceData, &Value),
    ) -> bool {
        let mut changed = false;
        for index in 0..self.items.len() {
            if self.known_entry(index).map(|k| k.reading) != Some(Reading::LumiMotion) {
                continue;
            }
            let DeviceWithDetails { device, data, .. } = &mut self.items[index];
            let Some(data) = data.iter_mut().find(|d| d.key == "occupancy") else {
                continue;
            };
            // A `lastUpdated` after now (the clock was set back) counts as now: the 90 s start
            // again from now.
            if data.last_updated.is_some_and(|at| at > now) {
                data.last_updated = Some(now);
            }
            let expired = data.value == Value::Bool(true)
                && data
                    .last_updated
                    .is_none_or(|at| now.saturating_sub(at) > known::MOTION_TIMEOUT_MS);
            if expired {
                let previous = set_value(data, Value::Bool(false), now);
                self.states |= state_changed(data, &previous);
                updated(device, data, &previous);
                changed = true;
            }
        }
        changed
    }

    /// Applies what a device did (see `Radio::take_activity`).
    pub fn apply_activity(&mut self, activity: &Activity, now: u64) {
        match activity {
            Activity::Announced { eui64, capability } => self.announced(*eui64, *capability, now),
            Activity::Message { sender } => self.seen(*sender, now),
        }
    }

    /// Brings each status up to date with the time: online within 10 minutes of the last
    /// message for a mains device, 25 hours for a battery device or one of unknown power,
    /// offline past it, unknown before any message; offline whatever the time while the radio is
    /// stopped (`set_unheard`). A change of status changes `updatedAt`. True when a status changed.
    /// A status the stopped radio gives is not marked for the files: the next normal boot reads the
    /// one of the last message.
    pub fn refresh_status(&mut self, now: u64) -> bool {
        let mut changed = false;
        for index in 0..self.items.len() {
            let device = &self.items[index].device;
            let status = match device.last_seen {
                None => DeviceStatus::Unknown,
                Some(_) if self.unheard => DeviceStatus::Offline,
                Some(seen) => {
                    let limit = match device.power_source {
                        PowerSource::Mains => MAINS_TIMEOUT_MS,
                        _ => BATTERY_TIMEOUT_MS,
                    };
                    if now.saturating_sub(seen) <= limit {
                        DeviceStatus::Online
                    } else {
                        DeviceStatus::Offline
                    }
                }
            };
            if status != device.status {
                self.items[index].device.status = status;
                self.items[index].device.updated_at = now;
                self.states |= !self.unheard;
                changed = true;
                if let Some(live) = &self.live {
                    let device = &self.items[index].device;
                    live.emit(Topic::Devices, || EngineEvent::DeviceStatusChanged {
                        device_id: device.id,
                        device_name: device.name.to_string(),
                        status,
                    });
                }
            }
        }
        changed
    }

    /// Renames a device. `None` when there is no such device.
    pub fn rename(&mut self, id: &str, name: &str, now: u64) -> Option<Device> {
        let id = Id::parse(id)?;
        let index = self.items.iter().position(|d| d.device.id == id)?;
        if *self.items[index].device.name != *name {
            self.items[index].device.name = name.into();
            self.touch(index, now);
            self.emit_updated(index);
        }
        Some(self.items[index].device.clone())
    }

    /// Forgets a device. False when there is no such device.
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(index) =
            Id::parse(id).and_then(|id| self.items.iter().position(|d| d.device.id == id))
        else {
            return false;
        };
        let removed = self.items.remove(index);
        // A device paired again over the bound is said again.
        self.full_said
            .retain(|(d, _)| **d != *removed.device.source_device_id);
        if self.deleted.len() >= MAX_DELETED {
            self.deleted.remove(0);
        }
        self.deleted.push(removed.device.source_device_id);
        self.definitions = true;
        true
    }

    /// True for a device deleted and not identified again since.
    fn was_deleted(&self, eui64: &[u8; 8]) -> bool {
        let text = eui_string(eui64);
        self.deleted.iter().any(|d| **d == *text)
    }
}

/// A counter report (spec 090): sets `energy_total`, then `energy`, the Wh since the previous
/// counter (Sowel's `energy-counter.ts`). The baseline is the stored `energy_total`: none yet,
/// a counter that went back, or a jump above `MAX_DELTA_WH` give 0 (the last two with a warning)
/// and the counter becomes the baseline. `converted`: the device was converted by this report,
/// whose stored value was rounded to 10 Wh.
fn apply_counter(
    device: &Device,
    data: &mut [DeviceData],
    counter: f64,
    converted: bool,
    now: u64,
    updated: &mut dyn FnMut(&Device, &DeviceData, &Value),
) {
    let Some(total) = data.iter().position(|d| d.key == "energy_total") else {
        return;
    };
    let baseline = data[total].value.as_f64();
    let previous = set_value(&mut data[total], json_number(counter), now);
    updated(device, &data[total], &previous);
    let Some(energy) = data.iter().position(|d| d.key == "energy") else {
        return;
    };
    let delta = baseline.map_or(0.0, |baseline| {
        let wh = ((counter - baseline) * 1000.0).round();
        if wh < 0.0 {
            if !(converted && -wh <= CONVERSION_GRACE_WH) {
                log::warn!(
                    "{}: the energy counter went back ({baseline} to {counter} kWh): 0 Wh",
                    device.source_device_id
                );
            }
            0.0
        } else if wh > MAX_DELTA_WH {
            log::warn!(
                "{}: the energy counter jumped by {wh} Wh (above {MAX_DELTA_WH}): 0 Wh",
                device.source_device_id
            );
            0.0
        } else {
            wh
        }
    });
    let previous = set_value(&mut data[energy], json_number(delta), now);
    updated(device, &data[energy], &previous);
}

/// The fields of the `color` object, the most it holds (R2 of spec 031).
const COLOUR_FIELDS: [&str; 4] = ["x", "y", "hue", "saturation"];

/// The field of the `color` object a colour measure gives.
fn colour_field(kind: &str) -> Option<&'static str> {
    match kind {
        "color_x" => Some("x"),
        "color_y" => Some("y"),
        "color_hue" => Some("hue"),
        "color_saturation" => Some("saturation"),
        _ => None,
    }
}

/// The data an On/Off report sets (spec 093, R3.1): a device with no output data sets its
/// `state` (`plain`), as before; a device with outputs sets the one of the report's endpoint, and
/// a report from an endpoint that is none of them sets nothing.
fn on_off_key(data: &[DeviceData], endpoint: u8, plain: &'static str) -> Option<&'static str> {
    if !data
        .iter()
        .any(|d| catalog::output_endpoint(&d.key).is_some())
    {
        return Some(plain);
    }
    let key = catalog::output_key(endpoint)?;
    data.iter().any(|d| d.key == key).then_some(key)
}

/// A value was received: `lastUpdated` is now, `lastChanged` only when the value differs from
/// the previous one.
fn set_value(data: &mut DeviceData, value: Value, now: u64) -> Value {
    let previous = data.value.clone();
    if data.value != value {
        data.last_changed = Some(now);
        data.value = value;
    }
    data.last_updated = Some(now);
    previous
}

/// True when a data that is not a number took a new value (a state, spec 085); a measure is
/// marked by the `lastSeen` that moves with every message.
fn state_changed(data: &DeviceData, previous: &Value) -> bool {
    data.value_type != ValueType::Number && data.value != *previous
}

/// The table entry a stored device has at load (spec 097): its model is looked up on the cleaned
/// text, and a device that lacks the data the entry gives was paired before the table: it is not
/// known, so it is read as before until it is paired again.
fn known_at_load(item: &DeviceWithDetails) -> Option<u8> {
    let model = item.device.model.as_deref()?.trim_matches([' ', '\0']);
    let index = known::find(model)?;
    let entry = known::entry(index)?;
    let has = |key: &str| item.data.iter().any(|d| d.key == key);
    let clusters = entry
        .given
        .iter()
        .flat_map(|c| catalog::data_for_cluster(*c));
    let zone = entry.zone.into_iter().flat_map(catalog::data_for_zone_type);
    clusters
        .chain(zone)
        .all(|spec| has(spec.key))
        .then_some(index)
}

fn power_of(capability: u8) -> PowerSource {
    if capability & CAPABILITY_MAINS != 0 {
        PowerSource::Mains
    } else {
        PowerSource::Battery
    }
}
