//! When the devices are written to storage, so the box's flash lasts: a change of definitions to
//! `devices.json` at the saver's next write (after its definition delay when one is set, spec
//! 025), the readings to the compact `device-values.json`: the states (a data that is not a
//! number, the status) 10 minutes after the last write of the readings, the measures (numbers,
//! `lastSeen`) 60 minutes after it (spec 085), and everything on stop or a flush (spec 082). The
//! storage is an adapter; only one thread (the radio loop) writes.

use std::borrow::Cow;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::model::{Device, DeviceData, DeviceOrder, DeviceWithDetails, Id, Route, iso_option};
use super::registry::Devices;
use crate::home::{Home, ListCursor};

/// Changed states (a data that is not a number, a status) are written at most this often, in
/// milliseconds (6 writes an hour); it is also the cap of the retry backoff (D113).
pub const STATE_WRITE_INTERVAL_MS: u64 = 10 * 60 * 1000;

/// Measures (numbers) and `lastSeen` are written at most this often, in milliseconds, unless a
/// write of the states carries them earlier (D113).
pub const MEASURE_WRITE_INTERVAL_MS: u64 = 60 * 60 * 1000;

/// Where the devices are kept between runs: the host's `devices.json`, the box's flash.
pub trait DeviceStore {
    /// All the devices; an empty list when nothing was saved yet. The error says why the
    /// storage cannot be read, and the storage is then never overwritten.
    fn load(&self) -> Result<Vec<DeviceWithDetails>, String>;
    /// Replaces everything saved with this JSON (the list `Devices::to_json` gives).
    fn save(&self, json: &str) -> Result<(), String>;
}

/// Locks the devices (or the home that holds them); a lock poisoned by a thread that panicked
/// is recovered, not unwrapped (they are plain data, a half-done change cannot break them).
pub fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Decides when to write. The caller takes the JSON under the lock, releases the lock, then
/// writes it, so no I/O ever happens under the lock.
#[derive(Debug)]
pub struct WritePolicy {
    last_write: u64,
    /// `last_write` before the write in progress: a failed write gives it back, so the readings
    /// stay as due as they were (the saver's retry delay keeps it from a tight loop).
    before: u64,
    /// The (states, measures) flags the write in progress cleared: a failed write gives back
    /// exactly these.
    cleared: (bool, bool),
}

impl WritePolicy {
    /// `now` is the start time in milliseconds: the first readings write is 10 (states) or 60 (measures) minutes later.
    pub fn new(now: u64) -> Self {
        WritePolicy {
            last_write: now,
            before: now,
            cleared: (false, false),
        }
    }

    /// The readings' intervals start again from `now` (the clock was just set: the time it started
    /// from is meaningless).
    pub fn restart(&mut self, now: u64) {
        self.last_write = now;
        self.before = now;
    }

    /// `devices.json`, when a definition is unsaved (the caller delays it, D40): written chunk by
    /// chunk from a cursor (nothing is ever built whole), both flags cleared at once (the file
    /// carries the readings too, so the readings' interval starts again); a change made while it
    /// is written is due again.
    pub fn devices_due_stream(&mut self, home: &mut Home, now: u64) -> Option<ListCursor> {
        if !home.devices.changes().0 {
            return None;
        }
        self.cleared = home.devices.reading_changes();
        home.devices.clear_definitions_and_values();
        self.before = self.last_write;
        self.last_write = now;
        Some(ListCursor::saved_devices(home))
    }

    /// True when `device-values.json` is due: readings unsaved and `forced`, or states unsaved and
    /// 10 minutes since the last write of the readings, or measures unsaved and 60 minutes.
    pub fn values_due(&self, devices: &Devices, now: u64, forced: bool) -> bool {
        self.readings_due(devices.reading_changes(), now, forced)
    }

    fn readings_due(&self, (states, measures): (bool, bool), now: u64, forced: bool) -> bool {
        let since = now.saturating_sub(self.last_write);
        (states || measures) && forced
            || states && since >= STATE_WRITE_INTERVAL_MS
            || measures && since >= MEASURE_WRITE_INTERVAL_MS
    }

    /// `device-values.json`, when readings are unsaved and `forced` (a stop or a flush) or the
    /// interval since the last write of the readings has passed: the values flag is cleared at
    /// once, so a reading changed while it is written is due again.
    pub fn values_due_stream(
        &mut self,
        home: &mut Home,
        now: u64,
        forced: bool,
    ) -> Option<ListCursor> {
        if !self.values_due(&home.devices, now, forced) {
            return None;
        }
        self.cleared = home.devices.reading_changes();
        home.devices.clear_values();
        self.before = self.last_write;
        self.last_write = now;
        Some(ListCursor::saved_values(home))
    }

    /// The write of `devices.json` failed: the definitions and the readings it held are unsaved
    /// again. The saver tries again after `RETRY_MS`.
    pub fn devices_failed(&mut self, devices: &mut Devices) {
        devices.mark_definitions_changed();
        self.give_back(devices);
        self.last_write = self.before;
    }

    /// The write of `device-values.json` failed: the readings are unsaved again.
    pub fn values_failed(&mut self, devices: &mut Devices) {
        self.give_back(devices);
        self.last_write = self.before;
    }

    fn give_back(&mut self, devices: &mut Devices) {
        let (states, measures) = std::mem::take(&mut self.cleared);
        if states {
            devices.mark_states_changed();
        }
        if measures {
            devices.mark_measures_changed();
        }
    }

    /// The snapshot to write now, or `None`. A change of definitions is due at once; changed
    /// readings are due by the rule of `values_due`, or when `stopping`.
    pub fn due(&mut self, devices: &mut Devices, now: u64, stopping: bool) -> Option<String> {
        let definitions = devices.changes().0;
        let readings = devices.reading_changes();
        let values_due = self.readings_due(readings, now, stopping);
        if !definitions && !values_due {
            return None;
        }
        // No copy of the devices: serialised straight into a buffer of the exact size.
        let json = devices.to_json().ok()?;
        self.cleared = readings;
        devices.clear_changes();
        self.last_write = now;
        Some(json)
    }

    /// The write failed: what was in it is due again after the interval (never in a tight loop).
    pub fn failed(&mut self, devices: &mut Devices, now: u64) {
        self.give_back(devices);
        self.last_write = now;
    }
}

/// One device as `devices.json` keeps it (with the `lastChanged` of its data).
pub fn stored_item(item: &DeviceWithDetails) -> impl Serialize + '_ {
    StoredOut {
        device: &item.device,
        data: StoredDataList(item.device.id, &item.data),
        orders: StoredOrderList(item.device.id, &item.orders),
        route: item.route,
    }
}

/// Counts the bytes written to it and keeps none.
struct Counter(usize);

impl std::io::Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The JSON of a value in a buffer of exactly its size: counted first, so the buffer never
/// doubles (a doubling buffer would peak at three times the body on a small box).
pub fn to_json<T: serde::Serialize + ?Sized>(value: &T) -> Option<String> {
    let mut counter = Counter(0);
    serde_json::to_writer(&mut counter, value).ok()?;
    let mut bytes = Vec::with_capacity(counter.0);
    serde_json::to_writer(&mut bytes, value).ok()?;
    String::from_utf8(bytes).ok()
}

/// The devices as they are written to `devices.json`: Sowel's `DeviceWithDetails`, and for each
/// data its `lastChanged` (kept between runs, but not part of Sowel's `DeviceData`, so not in the
/// device API).
pub(crate) struct Stored<'a>(pub &'a [DeviceWithDetails]);

impl Serialize for Stored<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|item| StoredOut {
            device: &item.device,
            data: StoredDataList(item.device.id, &item.data),
            orders: StoredOrderList(item.device.id, &item.orders),
            route: item.route,
        }))
    }
}

#[derive(Serialize)]
struct StoredOut<'a> {
    #[serde(flatten)]
    device: &'a Device,
    data: StoredDataList<'a>,
    orders: StoredOrderList<'a>,
    #[serde(flatten)]
    route: Route,
}

/// The route as `devices.json` writes it: `nwk` and `endpoint`, left out while unknown.
impl Serialize for Route {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        if let Some(nwk) = self.nwk {
            map.serialize_entry("nwk", &nwk)?;
        }
        if let Some(endpoint) = self.endpoint {
            map.serialize_entry("endpoint", &endpoint)?;
        }
        map.end()
    }
}

struct StoredDataList<'a>(Id, &'a [DeviceData]);

impl Serialize for StoredDataList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.1.iter().map(|data| StoredDataOut {
            device_id: self.0,
            data: match former_name(&data.category) {
                Some(name) => Cow::Owned(DeviceData {
                    category: Cow::Borrowed(name),
                    ..data.clone()
                }),
                None => Cow::Borrowed(data),
            },
            last_changed: data.last_changed,
        }))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredDataOut<'a> {
    device_id: Id,
    #[serde(flatten)]
    data: Cow<'a, DeviceData>,
    #[serde(with = "iso_option")]
    last_changed: Option<u64>,
}

struct StoredOrderList<'a>(Id, &'a [DeviceOrder]);

impl Serialize for StoredOrderList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.1.iter().map(|order| StoredOrderOut {
            device_id: self.0,
            order: match order.category.as_deref().and_then(former_name) {
                Some(name) => Cow::Owned(DeviceOrder {
                    category: Some(Cow::Borrowed(name)),
                    ..order.clone()
                }),
                None => Cow::Borrowed(order),
            },
        }))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredOrderOut<'a> {
    device_id: Id,
    #[serde(flatten)]
    order: Cow<'a, DeviceOrder>,
}

#[derive(Deserialize)]
struct StoredIn {
    #[serde(flatten)]
    device: Device,
    data: Vec<DeviceData>,
    orders: Vec<DeviceOrder>,
    /// Missing in a file written before spec 011.
    #[serde(default)]
    nwk: Option<u16>,
    #[serde(default)]
    endpoint: Option<u8>,
}

/// The former names of the on/off reading and order, and those of the box: Sowel's since its spec
/// 264. `devices.json` alone keeps the former ones (issue #237, D158): a box that goes back to 0.14
/// knows no other. Both are read.
const FORMER_ON_OFF: [(&str, &str); 2] = [
    ("light_state", "on_off_state"),
    ("light_toggle", "toggle_power"),
];

/// The name `devices.json` keeps for this category, when it is not its own.
fn former_name(category: &str) -> Option<&'static str> {
    FORMER_ON_OFF
        .iter()
        .find(|(_, name)| *name == category)
        .map(|(former, _)| *former)
}

fn current_name(category: &mut Cow<'static, str>) {
    if let Some((_, name)) = FORMER_ON_OFF.iter().find(|(former, _)| former == category) {
        *category = Cow::Borrowed(name);
    }
}

impl From<StoredIn> for DeviceWithDetails {
    fn from(mut item: StoredIn) -> Self {
        for data in &mut item.data {
            current_name(&mut data.category);
        }
        for category in item.orders.iter_mut().filter_map(|o| o.category.as_mut()) {
            current_name(category);
        }
        DeviceWithDetails {
            device: item.device,
            data: item.data,
            orders: item.orders,
            route: Route {
                nwk: item.nwk,
                endpoint: item.endpoint,
            },
        }
    }
}

/// Reads the array one device at a time, into the final list (no list of read structures).
struct ListVisitor;

impl<'de> Visitor<'de> for ListVisitor {
    type Value = Vec<DeviceWithDetails>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of devices")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        // Bounded by the file read; `Devices::from_list` cuts it to `MAX_DEVICES`.
        let mut list = Vec::new();
        while let Some(item) = seq.next_element::<StoredIn>()? {
            list.push(DeviceWithDetails::from(item));
        }
        Ok(list)
    }
}

/// Reads the same array and keeps nothing: a restore's check.
pub(crate) fn check_list<'de, D: serde::Deserializer<'de>>(de: D) -> Result<(), D::Error> {
    de.deserialize_seq(crate::backup::Each::<StoredIn>(std::marker::PhantomData))
}

/// The devices read back from the JSON `Devices::to_json` wrote.
pub fn parse_list(json: &str) -> Result<Vec<DeviceWithDetails>, String> {
    let mut de = serde_json::Deserializer::from_str(json);
    let list = de.deserialize_seq(ListVisitor).map_err(|e| e.to_string())?;
    de.end().map_err(|e| e.to_string())?;
    Ok(list)
}

// ---- `device-values.json` (spec 082): the readings apart from the definitions ----

/// The version `device-values.json` is written in; another is ignored at load.
pub const VALUES_VERSION: u32 = 1;

/// True when a device has a reading to write: it was seen, or one of its data has a value. A
/// device that never spoke has none and is left out of `device-values.json`.
pub fn has_reading(item: &DeviceWithDetails) -> bool {
    item.device.last_seen.is_some() || item.data.iter().any(|d| !d.value.is_null())
}

/// One device as `device-values.json` keeps it: its status and times, and for each data that has
/// a value `[key, value, lastUpdated, lastChanged]` (times in epoch milliseconds).
pub fn values_item(item: &DeviceWithDetails) -> impl Serialize + '_ {
    ValuesOut {
        id: item.device.id,
        status: item.device.status,
        last_seen: item.device.last_seen,
        updated_at: item.device.updated_at,
        data: ValuesData(&item.data),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValuesOut<'a> {
    id: Id,
    status: super::model::DeviceStatus,
    last_seen: Option<u64>,
    updated_at: u64,
    data: ValuesData<'a>,
}

struct ValuesData<'a>(&'a [DeviceData]);

impl Serialize for ValuesData<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            self.0
                .iter()
                .filter(|d| !d.value.is_null())
                .map(|d| (&*d.key, &d.value, d.last_updated, d.last_changed)),
        )
    }
}

/// One device read from `device-values.json`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ValuesIn {
    pub id: Id,
    pub status: super::model::DeviceStatus,
    #[serde(default)]
    pub last_seen: Option<u64>,
    #[serde(default)]
    pub updated_at: Option<u64>,
    #[serde(default)]
    pub data: Vec<(String, serde_json::Value, Option<u64>, Option<u64>)>,
}

#[derive(Deserialize)]
struct ValuesFileIn {
    version: u32,
    devices: Vec<ValuesIn>,
}

/// The devices' readings read back from `device-values.json`; the error says why the file is not
/// usable (not JSON, another version).
pub(crate) fn parse_values(json: &str) -> Result<Vec<ValuesIn>, String> {
    let file: ValuesFileIn = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if file.version != VALUES_VERSION {
        return Err(format!("version {} is not {VALUES_VERSION}", file.version));
    }
    Ok(file.devices)
}
