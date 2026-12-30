//! The device registry: data and orders per cluster, pairing, measures, status, bounds, and
//! when the devices are written.

mod support;

use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::thread;

use solite_core::devices::{
    DeviceStatus, DeviceStore, DeviceWithDetails, Devices, MAX_DATA, MAX_DEVICES, MAX_ORDERS,
    MEASURE_WRITE_INTERVAL_MS, PowerSource, STATE_WRITE_INTERVAL_MS, ValueType, WritePolicy,
    data_for_cluster, lock, orders_for_cluster, parse_list,
};
use solite_core::radio::measures::{Measure, Value, decode};
use solite_core::radio::{Activity, MeasureEvent, PairingEvent, Sender};

const T0: u64 = 1_795_252_323_120; // 2026-11-21T09:12:03.120Z
const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const EUI: [u8; 8] = [0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, 0x78];

fn eui(last: u8) -> [u8; 8] {
    [0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, last]
}

/// Random bytes that differ from call to call.
fn counter() -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut n = 0u8;
    move |buffer: &mut [u8]| {
        n = n.wrapping_add(1);
        buffer.fill(n);
        Ok(())
    }
}

fn snzb02(devices: &mut Devices, random: &mut impl FnMut(&mut [u8]) -> Result<(), String>) {
    devices
        .identified(EUI, Some("eWeLink"), Some("TH01"), T0, random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[0x0001, 0x0402, 0x0405], T0, random)
        .unwrap();
}

fn temperature(value: f64) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint: 1,
        measures: vec![Measure {
            kind: "temperature",
            value: Value::Number(value),
            unit: "°C",
            device_value: None,
        }],
    }
}

fn keys(device: &DeviceWithDetails) -> Vec<&str> {
    device.data.iter().map(|d| &*d.key).collect()
}

#[test]
fn every_row_of_the_cluster_table_gives_its_data() {
    // (cluster, key, type, category, unit)
    let table = [
        (
            0x0402,
            "temperature",
            ValueType::Number,
            "temperature",
            Some("°C"),
        ),
        (0x0405, "humidity", ValueType::Number, "humidity", Some("%")),
        (
            0x0403,
            "pressure",
            ValueType::Number,
            "pressure",
            Some("hPa"),
        ),
        (
            0x0400,
            "illuminance",
            ValueType::Number,
            "luminosity",
            Some("lx"),
        ),
        (0x0406, "occupancy", ValueType::Boolean, "motion", None),
        (0x0006, "state", ValueType::Boolean, "on_off_state", None),
        (
            0x0008,
            "brightness",
            ValueType::Number,
            "light_brightness",
            None,
        ),
    ];
    for (cluster, key, value_type, category, unit) in table {
        let data = data_for_cluster(cluster);
        assert_eq!(data.len(), 1, "cluster {cluster:#06X}");
        assert_eq!(
            (
                data[0].key,
                data[0].value_type,
                data[0].category,
                data[0].unit
            ),
            (key, value_type, category, unit),
            "cluster {cluster:#06X}"
        );
    }
    let power = data_for_cluster(0x0001);
    assert_eq!(
        power
            .iter()
            .map(|d| (d.key, d.category, d.unit))
            .collect::<Vec<_>>(),
        vec![
            ("battery", "battery", Some("%")),
            ("voltage", "voltage", Some("mV"))
        ]
    );
    assert!(data_for_cluster(0x0500).is_empty());
    // Spec 048: Electrical Measurement and Metering.
    let electrical = |cluster| {
        data_for_cluster(cluster)
            .iter()
            .map(|d| (d.key, d.category, d.unit))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        electrical(0x0B04),
        vec![
            ("power", "power", Some("W")),
            ("current", "current", Some("A"))
        ]
    );
    assert_eq!(
        electrical(0x0702),
        vec![
            ("power", "power", Some("W")),
            ("energy_total", "generic", Some("kWh")),
            ("energy", "energy", Some("Wh"))
        ]
    );
    // The orders: on/off, level and colour.
    assert_eq!(orders_for_cluster(0x0006)[0].category, "toggle_power");
    assert_eq!(orders_for_cluster(0x0008)[0].category, "set_brightness");
    assert!(orders_for_cluster(0x0402).is_empty());
    // A shutter (spec 050): its position, and its move and position orders.
    assert_eq!(
        data_for_cluster(0x0102)
            .iter()
            .map(|d| (d.key, d.category, d.unit))
            .collect::<Vec<_>>(),
        vec![("position", "shutter_position", Some("%"))]
    );
    assert_eq!(
        orders_for_cluster(0x0102)
            .iter()
            .map(|o| (o.key, o.value_type, o.category, o.min, o.max))
            .collect::<Vec<_>>(),
        vec![
            ("state", ValueType::Text, "shutter_move", None, None),
            (
                "position",
                ValueType::Number,
                "set_shutter_position",
                Some(0),
                Some(100)
            )
        ]
    );
    // A thermostat (spec 051): its temperature, setpoint and the setpoint order.
    assert_eq!(
        data_for_cluster(0x0201)
            .iter()
            .map(|d| (d.key, d.category, d.unit))
            .collect::<Vec<_>>(),
        vec![
            ("local_temperature", "temperature", Some("\u{b0}C")),
            ("setpoint", "setpoint", Some("\u{b0}C"))
        ]
    );
    assert_eq!(
        orders_for_cluster(0x0201)
            .iter()
            .map(|o| (o.key, o.value_type, o.category, o.min, o.max))
            .collect::<Vec<_>>(),
        vec![(
            "setpoint",
            ValueType::Number,
            "set_setpoint",
            Some(5),
            Some(30)
        )]
    );
}

#[test]
fn a_device_with_a_thermostat_and_a_temperature_cluster_has_both_temperatures() {
    let mut devices = Devices::new();
    let mut random = counter();
    devices
        .identified(EUI, Some("TEST"), Some("THM01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[0x0402, 0x0201], T0, &mut random)
        .unwrap();
    assert_eq!(
        keys(&devices.list()[0]),
        ["temperature", "local_temperature", "setpoint"]
    );
}

#[test]
fn a_plug_with_both_electrical_clusters_has_one_power_one_energy_its_total_one_current() {
    let mut devices = Devices::new();
    let mut random = counter();
    devices
        .identified(EUI, Some("TEST"), Some("PLG01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[0x0006, 0x0702, 0x0B04], T0, &mut random)
        .unwrap();
    assert_eq!(
        keys(&devices.list()[0]),
        ["state", "power", "energy", "energy_total", "current"]
    );
}

#[test]
fn voltage_is_in_millivolts_and_brightness_keeps_the_device_scale() {
    let mut devices = Devices::new();
    let mut random = counter();
    devices
        .reporting_configured(EUI, &[0x0001, 0x0008], T0, &mut random)
        .unwrap();
    let battery = decode(0x0001, 0x0020, 0x20, &[30]).unwrap(); // 3.0 V
    let level = decode(0x0008, 0x0000, 0x20, &[128]).unwrap(); // 50 % shown
    devices
        .measures(
            &MeasureEvent {
                sender: Sender::Eui64(EUI),
                endpoint: 1,
                measures: vec![battery, level],
            },
            T0,
            &mut counter(),
        )
        .unwrap();
    let item = &devices.list()[0];
    let value = |key: &str| {
        item.data
            .iter()
            .find(|d| d.key == key)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(value("voltage"), serde_json::json!(3000));
    assert_eq!(value("brightness"), serde_json::json!(128));
}

#[test]
fn pairing_a_snzb02_gives_temperature_humidity_battery_and_voltage() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let item = &devices.list()[0];
    assert_eq!(&*item.device.name, "TH01 5678");
    assert_eq!(
        keys(item),
        ["temperature", "humidity", "battery", "voltage"]
    );
    assert!(item.orders.is_empty());
    assert_eq!(&*item.device.source_device_id, "0x00124b0012345678");
    // `ieeeAddress`, `integrationId` and `source` are not stored but written.
    let json = serde_json::to_value(item).unwrap();
    assert_eq!(json["ieeeAddress"], "0x00124b0012345678");
    assert_eq!(json["integrationId"], "solite");
    assert_eq!(json["source"], "solite");
}

#[test]
fn pairing_the_same_address_again_keeps_the_ids_and_completes_the_data() {
    let mut devices = Devices::new();
    let mut random = counter();
    devices
        .identified(EUI, Some("eWeLink"), Some("TH01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[0x0402], T0, &mut random)
        .unwrap();
    let before = devices.list()[0].clone();
    devices
        .rename(&before.device.id.to_string(), "Garage", T0)
        .unwrap();
    devices
        .identified(EUI, Some("eWeLink"), Some("TH01"), T0 + 5000, &mut random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[0x0402, 0x0405], T0 + 5000, &mut random)
        .unwrap();
    assert_eq!(devices.list().len(), 1);
    let after = &devices.list()[0];
    assert_eq!(after.device.id, before.device.id);
    assert_eq!(&*after.device.name, "Garage");
    assert_eq!(after.data[0].id, before.data[0].id);
    assert_eq!(keys(after), ["temperature", "humidity"]);
    assert_eq!(after.device.updated_at, T0 + 5000);
}

#[test]
fn a_measure_sets_the_value_and_last_seen_but_not_updated_at() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let updated = devices.list()[0].device.updated_at;
    devices
        .measures(&temperature(19.52), T0 + 3000, &mut counter())
        .unwrap();
    let item = &devices.list()[0];
    assert_eq!(item.data[0].value, serde_json::json!(19.52));
    assert_eq!(item.data[0].last_updated, Some(T0 + 3000));
    assert_eq!(item.device.last_seen, Some(T0 + 3000));
    assert_eq!(item.device.updated_at, updated);
}

#[test]
fn a_measure_from_a_device_not_in_the_store_is_ignored() {
    let mut devices = Devices::new();
    devices
        .measures(&temperature(19.52), T0, &mut counter())
        .unwrap();
    assert!(devices.list().is_empty());
    assert_eq!(devices.changes(), (false, false));
}

#[test]
fn a_measure_for_a_data_the_device_lacks_is_ignored() {
    let mut devices = Devices::new();
    devices
        .reporting_configured(EUI, &[0x0405], T0, &mut counter())
        .unwrap();
    devices
        .measures(&temperature(19.52), T0 + 1000, &mut counter())
        .unwrap();
    let item = &devices.list()[0];
    assert_eq!(keys(item), ["humidity"]);
    assert!(item.data[0].value.is_null());
}

fn status_after(power: Option<u8>, silence: Option<u64>) -> DeviceStatus {
    let mut devices = Devices::new();
    if let Some(capability) = power {
        devices.announced(EUI, capability, T0);
    }
    devices
        .identified(EUI, None, Some("TH01"), T0, &mut counter())
        .unwrap();
    match silence {
        None => {
            // Never a message: a device read from storage without `lastSeen`.
            let mut list = devices.snapshot();
            list[0].device.last_seen = None;
            let mut devices = Devices::from_list(list);
            devices.refresh_status(T0);
            devices.list()[0].device.status
        }
        Some(ms) => {
            devices.refresh_status(T0 + ms);
            devices.list()[0].device.status
        }
    }
}

#[test]
fn status_follows_the_silence_by_power_source() {
    let mains = Some(0x8C);
    let battery = Some(0x80);
    assert_eq!(status_after(battery, Some(24 * HOUR)), DeviceStatus::Online);
    assert_eq!(
        status_after(battery, Some(26 * HOUR)),
        DeviceStatus::Offline
    );
    assert_eq!(status_after(mains, Some(9 * MINUTE)), DeviceStatus::Online);
    assert_eq!(
        status_after(mains, Some(11 * MINUTE)),
        DeviceStatus::Offline
    );
    assert_eq!(status_after(None, Some(26 * HOUR)), DeviceStatus::Offline);
    assert_eq!(status_after(None, None), DeviceStatus::Unknown);
    // A message brings the device back online, and changes `updatedAt`.
    let mut devices = Devices::new();
    devices.announced(EUI, 0x80, T0);
    devices
        .identified(EUI, None, Some("TH01"), T0, &mut counter())
        .unwrap();
    devices.refresh_status(T0 + 26 * HOUR);
    assert_eq!(devices.list()[0].device.status, DeviceStatus::Offline);
    devices
        .measures(&temperature(20.0), T0 + 26 * HOUR + 1000, &mut counter())
        .unwrap();
    let device = &devices.list()[0].device;
    assert_eq!(device.status, DeviceStatus::Online);
    assert_eq!(device.updated_at, T0 + 26 * HOUR + 1000);
}

#[test]
fn the_65th_device_the_17th_data_and_the_5th_order_are_not_added() {
    let mut devices = Devices::new();
    let mut random = counter();
    for i in 0..MAX_DEVICES {
        let notes = devices
            .identified(eui(u8::try_from(i).unwrap()), None, None, T0, &mut random)
            .unwrap();
        assert!(notes.is_empty());
    }
    let notes = devices
        .identified(eui(0xF0), None, Some("TH01"), T0, &mut random)
        .unwrap();
    assert_eq!(
        notes,
        ["pairing: device store full (64), 0x00124b00123456f0 ignored"]
    );
    assert_eq!(devices.list().len(), MAX_DEVICES);
    // Said once per device.
    let again = devices
        .identified(eui(0xF0), None, Some("TH01"), T0, &mut random)
        .unwrap();
    assert!(again.is_empty());

    // One device holding 8 data and 4 orders: a 9th data and a 5th order are not added.
    let mut one = Devices::new();
    one.reporting_configured(EUI, &[0x0402, 0x0006], T0, &mut random)
        .unwrap();
    let mut list = one.snapshot();
    let (data, order) = (list[0].data[0].clone(), list[0].orders[0].clone());
    // The data is full of other keys (not `temperature`), the orders too.
    list[0].data.clear();
    while list[0].data.len() < MAX_DATA {
        let mut more = data.clone();
        more.key = format!("extra{}", list[0].data.len()).into();
        list[0].data.push(more);
    }
    while list[0].orders.len() < MAX_ORDERS {
        let mut more = order.clone();
        more.key = format!("extra{}", list[0].orders.len()).into();
        list[0].orders.push(more);
    }
    let mut full = Devices::from_list(list);
    full.reporting_configured(EUI, &[0x0402, 0x0006, 0x0008], T0, &mut random)
        .unwrap();
    let item = &full.list()[0];
    assert_eq!(item.data.len(), MAX_DATA);
    assert_eq!(item.orders.len(), MAX_ORDERS);
    assert!(!item.data.iter().any(|d| d.key == "temperature"));
    assert!(!item.orders.iter().any(|o| o.key == "brightness"));
}

#[test]
fn relay_announce_gives_capability_0x8c_and_a_mains_power_source() {
    use solite_sim::{Kind, Ncp, SimDevice, harness};
    let mut device = SimDevice::of_kind(
        Kind::Relay,
        [0x7A, 0x56, 0x34, 0x12, 0x00, 0x4B, 0x12, 0x00],
        None,
        None,
    );
    device.auto_join = true;
    device.nwk = 0x1111;
    let mut ncp = Ncp::recording();
    ncp.devices = vec![device];
    let mut h = harness(ncp);
    h.radio.identify().unwrap();
    h.radio
        .start_network(
            &solite_core::radio::NetworkSettings::default(),
            None,
            false,
            &mut |b: &mut [u8]| {
                b.fill(7);
                Ok(())
            },
            &mut |_| Ok(()),
        )
        .unwrap();
    h.radio.permit_join(60).unwrap();
    let mut events = Vec::new();
    let mut activity = Vec::new();
    let end = h.clock.get() + 60_000;
    loop {
        events.extend(h.radio.poll_pairing().unwrap());
        activity.extend(h.radio.take_activity());
        if !h.radio.pairing_busy() || h.clock.get() >= end {
            break;
        }
    }
    let wire = [0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, 0x7A];
    assert!(activity.contains(&Activity::Announced {
        eui64: wire,
        capability: 0x8C
    }));
    let mut devices = Devices::new();
    let mut random = counter();
    for a in &activity {
        devices.apply_activity(a, T0);
    }
    for event in &events {
        devices.apply(event, T0, &mut random).unwrap();
    }
    let item = &devices.list()[0];
    assert_eq!(item.device.power_source, PowerSource::Mains);
    assert_eq!(keys(item), ["state"]);
    assert_eq!(item.orders[0].key, "state");
    assert!(
        events
            .iter()
            .any(|e| matches!(e, PairingEvent::Identified { .. }))
    );
}

/// A store that keeps what it is given and counts the writes, with the thread that wrote.
#[derive(Default)]
struct MemoryStore {
    saved: RefCell<Vec<Vec<DeviceWithDetails>>>,
}

impl DeviceStore for MemoryStore {
    fn load(&self) -> Result<Vec<DeviceWithDetails>, String> {
        Ok(self.saved.borrow().last().cloned().unwrap_or_default())
    }
    fn save(&self, json: &str) -> Result<(), String> {
        self.saved.borrow_mut().push(parse_list(json)?);
        Ok(())
    }
}

/// One turn of the writer: the snapshot if one is due, written.
fn turn(
    policy: &mut WritePolicy,
    devices: &mut Devices,
    store: &MemoryStore,
    now: u64,
    stopping: bool,
) {
    if let Some(snapshot) = policy.due(devices, now, stopping) {
        store.save(&snapshot).unwrap();
    }
}

#[test]
fn a_store_gives_back_what_it_was_given() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let store = MemoryStore::default();
    store.save(&devices.to_json().unwrap()).unwrap();
    assert_eq!(
        Devices::from_list(store.load().unwrap()).list(),
        devices.list()
    );
}

#[test]
fn numeric_readings_for_59_minutes_are_not_written_and_at_60_minutes_one_write_is() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let store = MemoryStore::default();
    let mut policy = WritePolicy::new(T0);
    turn(&mut policy, &mut devices, &store, T0, false); // the pairing: definitions
    assert_eq!(store.saved.borrow().len(), 1);
    for minute in 1..MEASURE_WRITE_INTERVAL_MS / 60_000 {
        let at = T0 + minute * 60_000;
        devices
            .measures(
                &temperature(20.0 + (minute as f64) / 100.0),
                at,
                &mut counter(),
            )
            .unwrap();
        turn(&mut policy, &mut devices, &store, at, false);
    }
    assert_eq!(
        store.saved.borrow().len(),
        1,
        "no value write before 60 minutes"
    );
    devices
        .measures(
            &temperature(30.0),
            T0 + MEASURE_WRITE_INTERVAL_MS,
            &mut counter(),
        )
        .unwrap();
    turn(
        &mut policy,
        &mut devices,
        &store,
        T0 + MEASURE_WRITE_INTERVAL_MS,
        false,
    );
    assert_eq!(store.saved.borrow().len(), 2);
    assert_eq!(
        store.saved.borrow()[1][0].data[0].value,
        serde_json::json!(30)
    );
    // Nothing changed since: nothing written.
    turn(
        &mut policy,
        &mut devices,
        &store,
        T0 + 2 * MEASURE_WRITE_INTERVAL_MS,
        false,
    );
    assert_eq!(store.saved.borrow().len(), 2);
}

#[test]
fn the_single_file_path_writes_measures_at_60_minutes_and_a_state_at_10() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let mut policy = WritePolicy::new(T0);
    assert!(policy.due(&mut devices, T0, false).is_some());
    devices.mark_measures_changed();
    assert!(
        policy
            .due(&mut devices, T0 + STATE_WRITE_INTERVAL_MS, false)
            .is_none(),
        "measures wait 60 minutes"
    );
    assert!(
        policy
            .due(&mut devices, T0 + MEASURE_WRITE_INTERVAL_MS, false)
            .is_some()
    );
    devices.mark_states_changed();
    assert!(
        policy
            .due(&mut devices, T0 + MEASURE_WRITE_INTERVAL_MS + 1000, false)
            .is_none()
    );
    assert!(
        policy
            .due(
                &mut devices,
                T0 + MEASURE_WRITE_INTERVAL_MS + STATE_WRITE_INTERVAL_MS,
                false
            )
            .is_some()
    );
}

#[test]
fn a_rename_is_written_at_once() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let store = MemoryStore::default();
    let mut policy = WritePolicy::new(T0);
    turn(&mut policy, &mut devices, &store, T0, false);
    let id = devices.list()[0].device.id.to_string();
    devices.rename(&id, "Garage", T0 + 1000).unwrap();
    turn(&mut policy, &mut devices, &store, T0 + 1000, false);
    assert_eq!(store.saved.borrow().len(), 2);
    assert_eq!(store.saved.borrow()[1][0].device.name.as_ref(), "Garage");
}

#[test]
fn stopping_writes_the_changed_values() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let store = MemoryStore::default();
    let mut policy = WritePolicy::new(T0);
    turn(&mut policy, &mut devices, &store, T0, false);
    devices
        .measures(&temperature(21.5), T0 + 2000, &mut counter())
        .unwrap();
    turn(&mut policy, &mut devices, &store, T0 + 2000, false);
    assert_eq!(store.saved.borrow().len(), 1);
    turn(&mut policy, &mut devices, &store, T0 + 3000, true);
    assert_eq!(store.saved.borrow().len(), 2);
    assert_eq!(
        store.saved.borrow()[1][0].data[0].value,
        serde_json::json!(21.5)
    );
}

#[test]
fn a_failed_write_is_tried_again_after_the_interval_not_in_a_loop() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let mut policy = WritePolicy::new(T0);
    assert!(policy.due(&mut devices, T0, false).is_some());
    policy.failed(&mut devices, T0);
    assert!(policy.due(&mut devices, T0 + 1000, false).is_none());
    assert!(
        policy
            .due(&mut devices, T0 + STATE_WRITE_INTERVAL_MS, false)
            .is_some()
    );
}

/// A store that remembers the threads that wrote.
struct ThreadStore {
    writers: Mutex<Vec<thread::ThreadId>>,
    last: Mutex<Vec<DeviceWithDetails>>,
}

impl DeviceStore for ThreadStore {
    fn load(&self) -> Result<Vec<DeviceWithDetails>, String> {
        Ok(Vec::new())
    }
    fn save(&self, json: &str) -> Result<(), String> {
        self.writers.lock().unwrap().push(thread::current().id());
        *self.last.lock().unwrap() = parse_list(json)?;
        Ok(())
    }
}

#[test]
fn a_rename_from_another_thread_is_written_by_the_one_writer_and_not_lost() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let id = devices.list()[0].device.id.to_string();
    let shared = Arc::new(Mutex::new(devices));
    let store = Arc::new(ThreadStore {
        writers: Mutex::new(Vec::new()),
        last: Mutex::new(Vec::new()),
    });
    let writer = {
        let (shared, store) = (Arc::clone(&shared), Arc::clone(&store));
        thread::spawn(move || {
            let mut policy = WritePolicy::new(T0);
            let mut now = T0;
            let mut renamed = false;
            while !renamed {
                now += 1;
                let snapshot = policy.due(&mut lock(&shared), now, false);
                if let Some(snapshot) = snapshot {
                    store.save(&snapshot).unwrap();
                    renamed = snapshot.contains(r#""name":"Garage""#);
                }
                // A measure now and then, as the radio loop does.
                lock(&shared)
                    .measures(&temperature(20.0), now, &mut counter())
                    .unwrap();
                thread::yield_now();
            }
            thread::current().id()
        })
    };
    // The HTTP thread: renames under the lock, never writes.
    lock(&shared).rename(&id, "Garage", T0 + 5).unwrap();
    let writer_id = writer.join().unwrap();
    let writers = store.writers.lock().unwrap();
    assert!(!writers.is_empty());
    assert!(writers.iter().all(|w| *w == writer_id));
    assert_eq!(store.last.lock().unwrap()[0].device.name.as_ref(), "Garage");
}

// ---- Spec 009: the data of IAS zone devices ----

use serde_json::Value as Json;
use solite_core::radio::measures::{self, from_zone_status};
use solite_core::radio::zcl::parse_attribute_report;
use solite_core::radio::{Enrollment, EnrollmentOutcome};

type Random<'a> = &'a mut dyn FnMut(&mut [u8]) -> Result<(), String>;

/// A sensor with an IAS zone of this type, enrolled, paired through the radio's events.
fn zone_sensor(devices: &mut Devices, zone_type: Option<u16>, random: Random) {
    for event in [
        PairingEvent::Identified {
            eui64: EUI,
            manufacturer: Some("eWeLink".into()),
            model: Some("MS01".into()),
        },
        PairingEvent::ReportingConfigured {
            eui64: EUI,
            ok: vec![0x0001],
            failed: vec![],
            no_descriptor: false,
            enrollment: Some(Enrollment {
                zone_type,
                outcome: EnrollmentOutcome::Enrolled,
            }),
            outputs: vec![],
            failed_outputs: vec![],
            main_endpoint: 1,
        },
    ] {
        devices.apply(&event, T0, random).unwrap();
    }
}

fn zone_event(status: u16) -> PairingEvent {
    PairingEvent::Measures(MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint: 1,
        measures: from_zone_status(status),
    })
}

/// The value of one data of the only device.
fn value_of(devices: &Devices, key: &str) -> Option<Json> {
    devices.list()[0]
        .data
        .iter()
        .find(|d| d.key == key)
        .map(|d| d.value.clone())
}

#[test]
fn every_zone_type_gives_its_data_and_an_unknown_one_gives_none() {
    let table = [
        (0x000D, Some(("occupancy", "motion"))),
        (0x0015, Some(("contact", "contact_door"))),
        (0x002A, Some(("water_leak", "water_leak"))),
        (0x0028, Some(("smoke", "smoke"))),
        (0x002D, None),
    ];
    for (zone_type, expected) in table {
        let mut random = counter();
        let mut devices = Devices::new();
        zone_sensor(&mut devices, Some(zone_type), &mut random);
        let device = &devices.list()[0];
        match expected {
            Some((key, category)) => {
                assert_eq!(
                    keys(device),
                    vec![key, "battery", "voltage"],
                    "{zone_type:#06X}"
                );
                let data = &device.data[0];
                assert_eq!(data.value_type, ValueType::Boolean);
                assert_eq!(&*data.category, category);
            }
            None => assert_eq!(keys(device), vec!["battery", "voltage"], "{zone_type:#06X}"),
        }
        // The tamper data come with the first notification that sets the bit, not with the zone.
        assert!(!keys(device).contains(&"tamper"));
    }
}

#[test]
fn an_alarm_then_its_clearing_on_a_motion_zone_is_occupancy_true_then_false() {
    let mut random = counter();
    let mut devices = Devices::new();
    zone_sensor(&mut devices, Some(0x000D), &mut random);
    assert_eq!(value_of(&devices, "occupancy"), Some(Json::Null));
    devices
        .apply(&zone_event(0x0001), T0 + 1, &mut random)
        .unwrap();
    assert_eq!(value_of(&devices, "occupancy"), Some(Json::Bool(true)));
    devices
        .apply(&zone_event(0x0000), T0 + 2, &mut random)
        .unwrap();
    assert_eq!(value_of(&devices, "occupancy"), Some(Json::Bool(false)));
}

#[test]
fn an_alarm_on_a_contact_zone_is_contact_false_open_and_closed_again_is_true() {
    let mut random = counter();
    let mut devices = Devices::new();
    zone_sensor(&mut devices, Some(0x0015), &mut random);
    devices
        .apply(&zone_event(0x0001), T0 + 1, &mut random)
        .unwrap();
    assert_eq!(value_of(&devices, "contact"), Some(Json::Bool(false)));
    devices
        .apply(&zone_event(0x0000), T0 + 2, &mut random)
        .unwrap();
    assert_eq!(value_of(&devices, "contact"), Some(Json::Bool(true)));
}

#[test]
fn the_tamper_and_battery_low_bits_add_their_data_the_first_time_they_are_set() {
    let mut random = counter();
    let mut devices = Devices::new();
    zone_sensor(&mut devices, Some(0x000D), &mut random);
    // Bits clear: nothing added.
    devices
        .apply(&zone_event(0x0000), T0 + 1, &mut random)
        .unwrap();
    assert_eq!(value_of(&devices, "tamper"), None);
    assert_eq!(value_of(&devices, "battery_low"), None);
    // Tamper set: added, true, boolean, generic; then cleared: false.
    devices
        .apply(&zone_event(0x0004), T0 + 2, &mut random)
        .unwrap();
    let tamper = devices.list()[0]
        .data
        .iter()
        .find(|d| d.key == "tamper")
        .unwrap();
    assert_eq!(tamper.value, Json::Bool(true));
    assert_eq!(tamper.value_type, ValueType::Boolean);
    assert_eq!(&*tamper.category, "generic");
    devices
        .apply(&zone_event(0x0000), T0 + 3, &mut random)
        .unwrap();
    assert_eq!(value_of(&devices, "tamper"), Some(Json::Bool(false)));
    // Battery low set: added, true.
    devices
        .apply(&zone_event(0x0008), T0 + 4, &mut random)
        .unwrap();
    assert_eq!(value_of(&devices, "battery_low"), Some(Json::Bool(true)));
    // Each is added once.
    assert_eq!(
        keys(&devices.list()[0])
            .iter()
            .filter(|k| **k == "tamper")
            .count(),
        1
    );
}

#[test]
fn a_motion_sensor_that_never_sends_the_tamper_bit_has_no_tamper_data() {
    let mut random = counter();
    let mut devices = Devices::new();
    zone_sensor(&mut devices, Some(0x000D), &mut random);
    for (i, status) in [0x0001u16, 0x0000, 0x0001, 0x0000].into_iter().enumerate() {
        devices
            .apply(&zone_event(status), T0 + i as u64, &mut random)
            .unwrap();
    }
    assert_eq!(
        keys(&devices.list()[0]),
        vec!["occupancy", "battery", "voltage"]
    );
}

#[test]
fn the_zone_status_attribute_in_a_report_is_read_like_a_notification() {
    let mut random = counter();
    let mut devices = Devices::new();
    zone_sensor(&mut devices, Some(0x000D), &mut random);
    // Report Attributes of 0x0002 (bitmap16): alarm and tamper bits set.
    let report = parse_attribute_report(&[0x18, 0x01, 0x0A, 0x02, 0x00, 0x19, 0x05, 0x00]).unwrap();
    let event = PairingEvent::Measures(MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint: 1,
        measures: measures::from_records(0x0500, &report.records),
    });
    devices.apply(&event, T0 + 1, &mut random).unwrap();
    assert_eq!(value_of(&devices, "occupancy"), Some(Json::Bool(true)));
    assert_eq!(value_of(&devices, "tamper"), Some(Json::Bool(true)));
}

#[test]
fn the_zone_data_are_kept_in_devices_json_and_known_by_a_later_process() {
    let mut random = counter();
    let mut devices = Devices::new();
    zone_sensor(&mut devices, Some(0x0015), &mut random);
    devices
        .apply(&zone_event(0x0005), T0 + 1, &mut random)
        .unwrap();
    let json = devices.to_json().unwrap();

    // Another process: it reads the file, and the next notification finds the data.
    let mut later = Devices::from_list(parse_list(&json).unwrap());
    assert_eq!(
        keys(&later.list()[0]),
        vec!["contact", "battery", "voltage", "tamper"]
    );
    assert_eq!(value_of(&later, "contact"), Some(Json::Bool(false)));
    later
        .apply(&zone_event(0x0000), T0 + 2, &mut random)
        .unwrap();
    assert_eq!(value_of(&later, "contact"), Some(Json::Bool(true)));
    assert_eq!(value_of(&later, "tamper"), Some(Json::Bool(false)));
}

// ---- Spec 010: lastChanged ----

fn data_of<'a>(devices: &'a Devices, key: &str) -> &'a solite_core::devices::DeviceData {
    devices.list()[0]
        .data
        .iter()
        .find(|d| d.key == key)
        .unwrap()
}

#[test]
fn last_changed_is_set_only_when_the_value_differs_from_the_previous_one() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let data = data_of(&devices, "temperature");
    assert_eq!((data.last_updated, data.last_changed), (None, None));
    let apply = |devices: &mut Devices, value: f64, at: u64| {
        devices
            .measures(&temperature(value), at, &mut counter())
            .unwrap();
        let data = data_of(devices, "temperature");
        (data.last_updated, data.last_changed)
    };
    // The first value is a change (from nothing).
    assert_eq!(
        apply(&mut devices, 20.0, T0 + 1000),
        (Some(T0 + 1000), Some(T0 + 1000))
    );
    // The same value again: received (lastUpdated moves), not changed.
    assert_eq!(
        apply(&mut devices, 20.0, T0 + 2000),
        (Some(T0 + 2000), Some(T0 + 1000))
    );
    assert_eq!(
        apply(&mut devices, 20.0, T0 + 3000),
        (Some(T0 + 3000), Some(T0 + 1000))
    );
    // A different value.
    assert_eq!(
        apply(&mut devices, 20.5, T0 + 4000),
        (Some(T0 + 4000), Some(T0 + 4000))
    );
    // Back to the first one: it differs from the previous one.
    assert_eq!(
        apply(&mut devices, 20.0, T0 + 5000),
        (Some(T0 + 5000), Some(T0 + 5000))
    );
    // Other data of the device are untouched.
    assert_eq!(data_of(&devices, "humidity").last_changed, None);
}

#[test]
fn last_changed_follows_the_zone_alarm_data_too() {
    let mut random = counter();
    let mut devices = Devices::new();
    zone_sensor(&mut devices, Some(0x0015), &mut random);
    // The contact is closed (alarm clear), then the same, then open.
    devices
        .apply(&zone_event(0x0000), T0 + 1000, &mut random)
        .unwrap();
    let changed = |devices: &Devices| data_of(devices, "contact").last_changed;
    assert_eq!(changed(&devices), Some(T0 + 1000));
    devices
        .apply(&zone_event(0x0000), T0 + 2000, &mut random)
        .unwrap();
    assert_eq!(changed(&devices), Some(T0 + 1000), "same state");
    devices
        .apply(&zone_event(0x0001), T0 + 3000, &mut random)
        .unwrap();
    assert_eq!(changed(&devices), Some(T0 + 3000));
}

#[test]
fn last_changed_is_kept_in_devices_json_and_read_back() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    devices
        .measures(&temperature(20.0), T0 + 1000, &mut counter())
        .unwrap();
    devices
        .measures(&temperature(20.0), T0 + 2000, &mut counter())
        .unwrap();
    let json = devices.to_json().unwrap();
    let file: serde_json::Value = serde_json::from_str(&json).unwrap();
    let temperature_data = &file[0]["data"][0];
    assert_eq!(temperature_data["lastUpdated"], "2026-11-21T09:12:05.120Z");
    assert_eq!(temperature_data["lastChanged"], "2026-11-21T09:12:04.120Z");
    assert_eq!(file[0]["data"][1]["lastChanged"], serde_json::Value::Null);
    // Read back: equal, lastChanged included.
    let later = Devices::from_list(parse_list(&json).unwrap());
    assert_eq!(later.list(), devices.list());
    assert_eq!(data_of(&later, "temperature").last_changed, Some(T0 + 1000));
    // The same value after a restart is not a change; a different one is.
    let mut later = later;
    later
        .measures(&temperature(20.0), T0 + 9000, &mut counter())
        .unwrap();
    assert_eq!(data_of(&later, "temperature").last_changed, Some(T0 + 1000));
    later
        .measures(&temperature(21.0), T0 + 10_000, &mut counter())
        .unwrap();
    assert_eq!(
        data_of(&later, "temperature").last_changed,
        Some(T0 + 10_000)
    );
}

#[test]
fn a_devices_file_written_before_spec_010_loads_with_a_null_last_changed() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    devices
        .measures(&temperature(20.0), T0 + 1000, &mut counter())
        .unwrap();
    let mut file: serde_json::Value = serde_json::from_str(&devices.to_json().unwrap()).unwrap();
    for item in file.as_array_mut().unwrap() {
        for data in item["data"].as_array_mut().unwrap() {
            data.as_object_mut().unwrap().remove("lastChanged");
        }
    }
    let loaded = Devices::from_list(parse_list(&file.to_string()).unwrap());
    assert!(
        loaded.list()[0]
            .data
            .iter()
            .all(|d| d.last_changed.is_none())
    );
    assert_eq!(data_of(&loaded, "temperature").value, serde_json::json!(20));
}

#[test]
fn last_changed_is_not_in_the_device_api_json() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    devices
        .measures(&temperature(20.0), T0 + 1000, &mut counter())
        .unwrap();
    // Neither the serialisation of the list (the API's) ...
    let api = serde_json::to_string(devices.list()).unwrap();
    assert!(!api.contains("lastChanged"), "{api}");
    // ... nor the answer of GET /devices and GET /devices/:id.
    let mut rig = support::Rig::with(devices);
    let list = rig.raw("GET", "/api/v1/devices", "").body.unwrap();
    assert!(!list.contains("lastChanged"), "{list}");
    let id = rig.home.devices.list()[0].device.id.to_string();
    let one = rig
        .raw("GET", &format!("/api/v1/devices/{id}"), "")
        .body
        .unwrap();
    assert!(!one.contains("lastChanged"), "{one}");
    // The file has it.
    assert!(rig.home.devices.to_json().unwrap().contains("lastChanged"));
}

#[test]
fn a_deleted_device_does_not_come_back_from_a_late_setup_but_a_new_identification_adds_it() {
    let mut devices = Devices::new();
    let mut random = counter();
    snzb02(&mut devices, &mut random);
    let id = devices.list()[0].device.id.to_string();
    assert!(devices.remove(&id));
    devices
        .reporting_configured(EUI, &[0x0402], T0 + 1, &mut random)
        .unwrap();
    assert!(devices.list().is_empty());
    devices
        .identified(EUI, Some("eWeLink"), Some("TH01"), T0 + 2, &mut random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[0x0402], T0 + 2, &mut random)
        .unwrap();
    assert_eq!(devices.list().len(), 1);
    assert_ne!(devices.list()[0].device.id.to_string(), id);
}

// ---- Spec 028, R1: the dates taken before the clock is set ----

/// The home's first wall time seen is in 1970.
const BOOT: u64 = 4_600;

/// A device paired and heard at `at` (a measure of `last_updated` too), in a home.
fn heard_at(last: u8, at: u64) -> Devices {
    let mut devices = Devices::new();
    hear(&mut devices, last, at);
    devices
}

fn hear(devices: &mut Devices, last: u8, at: u64) {
    let e = eui(last);
    let mut random = counter();
    devices.announced(e, 0x80, at);
    devices
        .identified(e, Some("eWeLink"), Some("TH01"), at, &mut random)
        .unwrap();
    devices
        .reporting_configured(e, &[0x0001, 0x0402, 0x0405], at, &mut random)
        .unwrap();
    let event = MeasureEvent {
        sender: Sender::Eui64(e),
        endpoint: 1,
        measures: vec![Measure {
            kind: "temperature",
            value: Value::Number(20.0),
            unit: "°C",
            device_value: None,
        }],
    };
    devices.measures(&event, at, &mut random).unwrap();
}

fn dates(devices: &Devices, index: usize) -> Vec<Option<u64>> {
    let item = &devices.list()[index];
    let mut all = vec![
        item.device.last_seen,
        Some(item.device.created_at),
        Some(item.device.updated_at),
    ];
    for data in &item.data {
        all.push(data.last_updated);
        all.push(data.last_changed);
    }
    all
}

#[test]
fn the_clock_set_moves_every_date_taken_before_it_by_the_jump_and_flags_definitions_and_values() {
    use solite_core::home::Home;
    let mut home = Home::from_devices(heard_at(1, BOOT), BOOT);
    home.observe_wall(5_000);
    home.devices.clear_changes();
    let temperature = home.devices.list()[0]
        .data
        .iter()
        .position(|d| &*d.key == "temperature")
        .unwrap();
    // A data that never had a value stays `None`.
    assert!(
        home.devices.list()[0]
            .data
            .iter()
            .any(|d| d.last_updated.is_none())
    );
    home.observe_wall(T0);
    let jump = T0 - 5_000;
    let item = &home.devices.list()[0];
    assert_eq!(item.device.last_seen, Some(BOOT + jump));
    assert_eq!(item.device.created_at, BOOT + jump);
    assert_eq!(item.device.updated_at, BOOT + jump);
    assert_eq!(item.data[temperature].last_updated, Some(BOOT + jump));
    assert_eq!(item.data[temperature].last_changed, Some(BOOT + jump));
    assert!(
        item.data
            .iter()
            .any(|d| d.last_updated.is_none() && d.last_changed.is_none())
    );
    // `createdAt` is a definition field (spec 082): `devices.json` is written once with it.
    assert_eq!(home.devices.changes(), (true, true));
    // The shifted times are measures (spec 085): the 60-minute rule.
    assert_eq!(home.devices.reading_changes(), (false, true));
}

#[test]
fn a_date_already_after_2020_is_not_moved_and_a_1970_one_is() {
    use solite_core::home::Home;
    let mut devices = heard_at(1, BOOT);
    // A second device, heard after the clock was set.
    hear(&mut devices, 2, T0 - 1_000);
    let mut home = Home::from_devices(devices, BOOT);
    let late_before = dates(&home.devices, 1);
    home.observe_wall(5_000);
    home.observe_wall(T0);
    assert_eq!(dates(&home.devices, 1), late_before);
    assert_eq!(
        home.devices.list()[0].device.last_seen,
        Some(BOOT + T0 - 5_000)
    );
}

#[test]
fn a_clock_that_crosses_with_no_device_changes_nothing_and_flags_nothing() {
    use solite_core::home::Home;
    let mut home = Home::new(BOOT);
    home.observe_wall(5_000);
    home.observe_wall(T0);
    assert_eq!(home.devices.changes(), (false, false));
}

#[test]
fn the_first_wall_time_only_records_it() {
    use solite_core::home::Home;
    let mut home = Home::from_devices(heard_at(1, BOOT), BOOT);
    let before = dates(&home.devices, 0);
    home.devices.clear_changes();
    home.observe_wall(T0);
    assert_eq!(dates(&home.devices, 0), before);
    assert_eq!(home.devices.changes(), (false, false));
}

#[test]
fn a_clock_back_below_2020_then_set_again_shifts_the_dates_taken_since_with_its_own_jump() {
    use solite_core::home::Home;
    let mut home = Home::from_devices(heard_at(1, BOOT), BOOT);
    home.observe_wall(5_000);
    home.observe_wall(T0);
    let first = home.devices.list()[0].device.last_seen.unwrap();
    assert_eq!(first, BOOT + T0 - 5_000);
    // The clock falls back to 1970; a device is heard then.
    home.observe_wall(8_000);
    home.devices.seen(Sender::Eui64(eui(1)), 9_000);
    assert_eq!(home.devices.list()[0].device.last_seen, Some(9_000));
    home.observe_wall(T0 + 100_000);
    let device = &home.devices.list()[0].device;
    assert_eq!(device.last_seen, Some(9_000 + T0 + 100_000 - 8_000));
    assert_eq!(
        device.created_at, first,
        "the dates already after 2020 stay"
    );
}

#[test]
fn dates_read_in_1970_are_forgotten_at_load_and_the_values_are_flagged() {
    let mut list = heard_at(1, BOOT).snapshot();
    assert!(list[0].data.iter().any(|d| d.last_updated.is_some()));
    let created = list[0].device.created_at;
    let devices = Devices::from_list(list.clone());
    let item = &devices.list()[0];
    assert_eq!(item.device.last_seen, None);
    assert!(
        item.data
            .iter()
            .all(|d| d.last_updated.is_none() && d.last_changed.is_none())
    );
    assert_eq!(item.device.created_at, created);
    assert_eq!(devices.changes(), (false, true));
    // Nothing in 1970: no flag.
    list = heard_at(1, T0).snapshot();
    let devices = Devices::from_list(list);
    assert_eq!(devices.list()[0].device.last_seen, Some(T0));
    assert_eq!(devices.changes(), (false, false));
}

/// A request that reaches the API after the clock is set, before the radio loop's next turn,
/// moves the dates first: the device heard during the wait is not seen offline.
#[test]
fn an_api_request_after_the_clock_set_moves_the_dates_before_the_statuses() {
    use solite_core::api::{Reach, Request, handle};
    use solite_core::home::Home;
    let mut home = Home::from_devices(heard_at(1, BOOT), BOOT);
    home.observe_wall(5_000);
    home.devices.refresh_status(5_000);
    assert_eq!(home.devices.list()[0].device.status, DeviceStatus::Online);
    let id = home.devices.list()[0].device.id.to_string();
    let path = format!("/api/v1/devices/{id}");
    let mut random = counter();
    let response = handle(
        &mut home,
        &Request {
            method: "GET",
            path: &path,
            host: Some("127.0.0.1:8080"),
            port: 8080,
            reach: Reach::Loopback,
            content_type: None,
            authorization: None,
            content_length: None,
            body: b"",
        },
        T0,
        &mut random,
    );
    assert_eq!(response.status, 200, "{response:?}");
    let device = &home.devices.list()[0].device;
    assert_eq!(device.last_seen, Some(BOOT + T0 - 5_000));
    assert_eq!(device.status, DeviceStatus::Online);
}

// ---- Spec 031: the colour cluster ----

fn colour_bulb() -> Devices {
    let mut devices = Devices::new();
    let mut random = counter();
    devices
        .identified(EUI, Some("TEST"), Some("CLR01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[0x0006, 0x0008, 0x0300], T0, &mut random)
        .unwrap();
    devices
}

fn colour_measure(kind: &'static str, value: f64) -> Measure {
    Measure {
        kind,
        value: Value::Number(value),
        unit: "",
        device_value: None,
    }
}

/// One frame with these colour measures `(kind, value)`; returns the updates of `color`
/// (previous value, new value) the registry told.
fn colour_frame(
    devices: &mut Devices,
    parts: &[(&'static str, f64)],
    at: u64,
) -> Vec<(serde_json::Value, serde_json::Value)> {
    let event = MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint: 1,
        measures: parts.iter().map(|(k, v)| colour_measure(k, *v)).collect(),
    };
    let mut updates = Vec::new();
    devices
        .measures_with(&event, at, &mut counter(), &mut |_, data, previous| {
            if data.key == "color" {
                updates.push((previous.clone(), data.value.clone()));
            }
        })
        .unwrap();
    updates
}

fn colour_of(devices: &Devices) -> serde_json::Value {
    data_of(devices, "color").value.clone()
}

#[test]
fn a_colour_device_gets_the_colour_data_and_orders_in_the_table_order() {
    let devices = colour_bulb();
    let item = &devices.list()[0];
    let data: Vec<_> = item
        .data
        .iter()
        .map(|d| (&*d.key, d.value_type, &*d.category, d.unit.as_deref()))
        .collect();
    assert_eq!(
        data,
        vec![
            ("state", ValueType::Boolean, "on_off_state", None),
            ("brightness", ValueType::Number, "light_brightness", None),
            (
                "color_temp",
                ValueType::Number,
                "light_color_temp",
                Some("mired")
            ),
            ("color", ValueType::Json, "light_color", None),
        ]
    );
    let orders: Vec<_> = item
        .orders
        .iter()
        .map(|o| (&*o.key, o.value_type, o.category.as_deref(), o.min, o.max))
        .collect();
    assert_eq!(
        orders,
        vec![
            (
                "state",
                ValueType::Boolean,
                Some("toggle_power"),
                None,
                None
            ),
            (
                "brightness",
                ValueType::Number,
                Some("set_brightness"),
                Some(0),
                Some(254)
            ),
            (
                "color_temp",
                ValueType::Number,
                Some("set_color_temp"),
                Some(150),
                Some(500)
            ),
            ("color", ValueType::Json, Some("set_color"), None, None),
        ]
    );
}

#[test]
fn a_colour_bulb_has_exactly_max_orders_and_no_cluster_could_add_one_that_does_not_fit() {
    assert_eq!(colour_bulb().list()[0].orders.len(), MAX_ORDERS);
    // The orders of the light clusters together stay within the bound; the shutter's (spec 050)
    // are its own, a device with both keeps the first four of the table (`order_rank`); so are
    // the thermostat's (spec 051).
    let lights: usize = [0x0006, 0x0008, 0x0300]
        .iter()
        .map(|c| orders_for_cluster(*c).len())
        .sum();
    assert!(lights <= MAX_ORDERS, "{lights} orders of the lights");
    assert!(orders_for_cluster(0x0102).len() <= MAX_ORDERS);
    assert!(orders_for_cluster(0x0201).len() <= MAX_ORDERS);
    let others: usize = (0..=u16::MAX)
        .filter(|c| ![0x0006, 0x0008, 0x0300, 0x0102, 0x0201].contains(c))
        .map(|c| orders_for_cluster(c).len())
        .sum();
    assert_eq!(others, 0, "a cluster whose orders no test bounds");
}

#[test]
fn x_and_y_in_one_frame_give_one_colour_update_from_null() {
    let mut devices = colour_bulb();
    let updates = colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 1000,
    );
    assert_eq!(
        updates,
        vec![(
            serde_json::Value::Null,
            serde_json::json!({"x": 0.2, "y": 0.6})
        )]
    );
    assert_eq!(data_of(&devices, "color").last_changed, Some(T0 + 1000));
}

#[test]
fn x_alone_replaces_x_keeps_y_and_moves_last_changed() {
    let mut devices = colour_bulb();
    colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 1000,
    );
    colour_frame(&mut devices, &[("color_x", 0.3)], T0 + 2000);
    assert_eq!(colour_of(&devices), serde_json::json!({"x": 0.3, "y": 0.6}));
    assert_eq!(data_of(&devices, "color").last_changed, Some(T0 + 2000));
}

#[test]
fn the_same_colour_again_moves_last_updated_not_last_changed() {
    let mut devices = colour_bulb();
    colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 1000,
    );
    colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 2000,
    );
    let data = data_of(&devices, "color");
    assert_eq!(
        (data.last_updated, data.last_changed),
        (Some(T0 + 2000), Some(T0 + 1000))
    );
}

#[test]
fn hue_saturation_x_and_y_in_one_frame_give_four_fields() {
    let mut devices = colour_bulb();
    colour_frame(
        &mut devices,
        &[
            ("color_hue", 120.0),
            ("color_saturation", 100.0),
            ("color_x", 0.2),
            ("color_y", 0.6),
        ],
        T0 + 1000,
    );
    assert_eq!(
        colour_of(&devices),
        serde_json::json!({"x": 0.2, "y": 0.6, "hue": 120, "saturation": 100})
    );
}

#[test]
fn hue_and_saturation_after_x_and_y_drop_the_xy_group_and_back() {
    let mut devices = colour_bulb();
    colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 1000,
    );
    colour_frame(
        &mut devices,
        &[("color_hue", 120.0), ("color_saturation", 100.0)],
        T0 + 2000,
    );
    assert_eq!(
        colour_of(&devices),
        serde_json::json!({"hue": 120, "saturation": 100})
    );
    colour_frame(
        &mut devices,
        &[("color_x", 0.3), ("color_y", 0.3)],
        T0 + 3000,
    );
    assert_eq!(colour_of(&devices), serde_json::json!({"x": 0.3, "y": 0.3}));
}

/// A device list whose `color` data holds this value, as read from storage.
fn colour_stored(value: serde_json::Value) -> Devices {
    let mut list = colour_bulb().snapshot();
    for data in &mut list[0].data {
        if data.key == "color" {
            data.value = value.clone();
        }
    }
    Devices::from_list(list)
}

#[test]
fn a_colour_stored_as_a_number_is_replaced_by_the_next_fields_alone() {
    let mut devices = colour_stored(serde_json::json!(5));
    colour_frame(&mut devices, &[("color_y", 0.4)], T0 + 1000);
    assert_eq!(colour_of(&devices), serde_json::json!({"y": 0.4}));
}

#[test]
fn a_stored_colour_with_extra_or_non_numeric_fields_keeps_only_the_numeric_four() {
    let mut devices = colour_stored(serde_json::json!({"x": 0.1, "y": 0.1, "z": 1, "hue": "a"}));
    colour_frame(&mut devices, &[("color_y", 0.4)], T0 + 1000);
    assert_eq!(colour_of(&devices), serde_json::json!({"x": 0.1, "y": 0.4}));
}

#[test]
fn the_colour_object_is_kept_in_devices_json_with_type_json_and_read_back() {
    let mut devices = colour_bulb();
    colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 1000,
    );
    let json = devices.to_json().unwrap();
    let file: serde_json::Value = serde_json::from_str(&json).unwrap();
    let color = file[0]["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["key"] == "color")
        .unwrap();
    assert_eq!(color["type"], "json");
    assert_eq!(color["value"], serde_json::json!({"x": 0.2, "y": 0.6}));
    let later = Devices::from_list(parse_list(&json).unwrap());
    assert_eq!(later.list(), devices.list());
    assert_eq!(colour_of(&later), serde_json::json!({"x": 0.2, "y": 0.6}));
}

#[test]
fn a_colour_temperature_measure_sets_the_color_temp_number() {
    let mut devices = colour_bulb();
    let event = MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint: 1,
        measures: vec![decode(0x0300, 0x0007, 0x21, &370u16.to_le_bytes()).unwrap()],
    };
    devices.measures(&event, T0 + 1000, &mut counter()).unwrap();
    assert_eq!(
        data_of(&devices, "color_temp").value,
        serde_json::json!(370)
    );
}

#[test]
fn a_colour_measure_from_a_device_without_colour_data_is_ignored() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let updates = colour_frame(&mut devices, &[("color_x", 0.2)], T0 + 1000);
    assert!(updates.is_empty());
    assert!(!keys(&devices.list()[0]).contains(&"color"));
}

// Spec 034: the texts of a device read back are the catalog's constants, and the read is one pass.

/// One device with the given data and orders, in the JSON `devices.json` holds.
fn stored_device(data: &str, orders: &str) -> String {
    format!(
        r#"[{{"id":"00000001-5a5a-4a5a-9a5a-5a5a5a5a5a5a","integrationId":"solite","sourceDeviceId":"0x00124b0012345600","name":"N","manufacturer":null,"model":null,"ieeeAddress":"0x00124b0012345600","zoneId":null,"source":"solite","status":"online","powerSource":"unknown","lastSeen":null,"createdAt":"2026-11-21T09:12:03.120Z","updatedAt":"2026-11-21T09:12:03.120Z","data":[{data}],"orders":[{orders}]}}]"#
    )
}

fn one_data(key: &str, category: &str, unit: &str) -> String {
    format!(
        r#"{{"id":"00000002-5a5a-4a5a-9a5a-5a5a5a5a5a5a","key":"{key}","type":"number","category":"{category}","value":null,{unit}"lastUpdated":null,"lastChanged":null}}"#
    )
}

#[test]
fn a_data_read_back_borrows_its_known_key_category_and_unit() {
    let json = stored_device(
        &one_data("temperature", "temperature", r#""unit":"°C","#),
        "",
    );
    let list = parse_list(&json).unwrap();
    let data = &list[0].data[0];
    assert!(matches!(data.key, Cow::Borrowed("temperature")));
    assert!(matches!(data.category, Cow::Borrowed("temperature")));
    assert!(matches!(data.unit, Some(Cow::Borrowed("°C"))));
}

#[test]
fn an_escaped_unit_is_read_and_borrowed() {
    let json = stored_device(
        &one_data("temperature", "temperature", r#""unit":"\u00b0C","#),
        "",
    );
    let list = parse_list(&json).unwrap();
    assert!(matches!(list[0].data[0].unit, Some(Cow::Borrowed("°C"))));
}

#[test]
fn an_unknown_category_and_unit_are_kept_owned_and_written_back() {
    let json = stored_device(&one_data("co2", "air_quality", r#""unit":"ppm","#), "");
    let devices = Devices::from_list(parse_list(&json).unwrap());
    let data = &devices.list()[0].data[0];
    assert!(matches!(&data.key, Cow::Owned(k) if k == "co2"));
    assert!(matches!(&data.category, Cow::Owned(c) if c == "air_quality"));
    assert!(matches!(&data.unit, Some(Cow::Owned(u)) if u == "ppm"));
    let written = devices.to_json().unwrap();
    assert!(written.contains(r#""key":"co2""#) && written.contains(r#""unit":"ppm""#));
    assert!(written.contains(r#""category":"air_quality""#));
}

#[test]
fn an_absent_or_null_optional_text_reads_none() {
    let absent = stored_device(&one_data("battery", "battery", ""), "");
    assert_eq!(parse_list(&absent).unwrap()[0].data[0].unit, None);
    let null = stored_device(&one_data("battery", "battery", r#""unit":null,"#), "");
    assert_eq!(parse_list(&null).unwrap()[0].data[0].unit, None);
    let order = r#"{"id":"00000003-5a5a-4a5a-9a5a-5a5a5a5a5a5a","key":"brightness","type":"number","category":null,"valueOn":null}"#;
    let list = parse_list(&stored_device("", order)).unwrap();
    let order = &list[0].orders[0];
    assert!(order.category.is_none() && order.value_on.is_none() && order.value_off.is_none());
}

#[test]
fn an_order_read_back_borrows_its_texts() {
    let order = r#"{"id":"00000003-5a5a-4a5a-9a5a-5a5a5a5a5a5a","key":"state","type":"boolean","category":"toggle_power","valueOn":"ON","valueOff":"OFF"}"#;
    let list = parse_list(&stored_device("", order)).unwrap();
    let order = &list[0].orders[0];
    assert!(matches!(order.key, Cow::Borrowed("state")));
    assert!(matches!(
        order.category,
        Some(Cow::Borrowed("toggle_power"))
    ));
    assert!(matches!(order.value_on, Some(Cow::Borrowed("ON"))));
    assert!(matches!(order.value_off, Some(Cow::Borrowed("OFF"))));
}

#[test]
fn the_realistic_devices_file_read_then_written_is_the_same_file() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../firmware/fixtures/devices.json"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let devices = Devices::from_list(parse_list(&text).unwrap());
    assert_eq!(devices.to_json().unwrap(), text.trim_end());
}

#[test]
fn a_file_from_before_specs_010_and_011_reads_no_last_changed_and_no_route() {
    let data = r#"{"id":"00000002-5a5a-4a5a-9a5a-5a5a5a5a5a5a","key":"temperature","type":"number","category":"temperature","value":null,"unit":"°C","lastUpdated":null}"#;
    let list = parse_list(&stored_device(data, "")).unwrap();
    assert_eq!(list[0].data[0].last_changed, None);
    assert_eq!(list[0].route, solite_core::devices::Route::default());
}

#[test]
fn a_last_changed_in_the_file_is_read_into_the_data() {
    let data = r#"{"id":"00000002-5a5a-4a5a-9a5a-5a5a5a5a5a5a","key":"temperature","type":"number","category":"temperature","value":null,"lastUpdated":null,"lastChanged":"2026-11-21T09:12:03.120Z"}"#;
    let list = parse_list(&stored_device(data, "")).unwrap();
    assert_eq!(list[0].data[0].last_changed, Some(T0));
}

#[test]
fn an_empty_file_list_is_an_empty_list_and_a_truncated_one_is_an_error() {
    assert!(parse_list("[]").unwrap().is_empty());
    let json = stored_device(&one_data("battery", "battery", ""), "");
    assert!(parse_list(&json[..json.len() - 5]).is_err());
    assert!(parse_list(&format!("{json} x")).is_err());
}

#[test]
fn seventy_devices_in_the_file_are_cut_to_64_by_from_list() {
    let one = stored_device("", "");
    let item = &one[1..one.len() - 1];
    let json = format!("[{}]", vec![item; 70].join(","));
    let list = parse_list(&json).unwrap();
    assert_eq!(list.len(), 70);
    assert_eq!(Devices::from_list(list).list().len(), MAX_DEVICES);
}

// ---- Pings of the quiet mains devices (fix 2026-11-27) ----

/// Devices paired at `T0`: one per (last byte of the address, capability byte).
fn paired(list: &[(u8, u8)]) -> Devices {
    let mut devices = Devices::new();
    // One random source for all: each device gets its own id.
    let mut random = counter();
    for (last, capability) in list {
        let mut address = EUI;
        address[7] = *last;
        devices.announced(address, *capability, T0);
        devices
            .identified(address, None, Some("ZBMINIR2"), T0, &mut random)
            .unwrap();
    }
    devices
}

#[test]
fn a_mains_device_is_pinged_after_nine_minutes_of_silence_then_again_at_its_times() {
    let mut devices = paired(&[(0x01, 0x8E)]);
    assert!(devices.due_pings(T0 + 8 * MINUTE).is_empty());
    let first = devices.due_pings(T0 + 9 * MINUTE);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].eui64[7], 0x01);
    assert_eq!(first[0].endpoint, 1, "endpoint 1 until a frame tells it");
    // Not twice in the same turn, nor before the retry.
    assert!(devices.due_pings(T0 + 9 * MINUTE + 29_000).is_empty());
    assert_eq!(devices.due_pings(T0 + 9 * MINUTE + 30_000).len(), 1);
    // After two pings with no answer, one every 10 minutes.
    assert!(devices.due_pings(T0 + 15 * MINUTE).is_empty());
    assert_eq!(devices.due_pings(T0 + 19 * MINUTE + 30_000).len(), 1);
    assert!(devices.due_pings(T0 + 20 * MINUTE).is_empty());
}

#[test]
fn a_device_heard_is_pinged_again_only_after_a_new_silence() {
    let mut address = EUI;
    address[7] = 0x01;
    let mut devices = paired(&[(0x01, 0x8E)]);
    assert_eq!(devices.due_pings(T0 + 9 * MINUTE).len(), 1);
    devices.seen(Sender::Eui64(address), T0 + 9 * MINUTE + 100);
    assert_eq!(devices.list()[0].device.status, DeviceStatus::Online);
    assert!(devices.due_pings(T0 + 17 * MINUTE).is_empty());
    assert_eq!(devices.due_pings(T0 + 18 * MINUTE + 100).len(), 1);
}

#[test]
fn battery_unknown_and_never_heard_devices_are_not_pinged() {
    // 0x80: battery; no announce: unknown power.
    let mut devices = paired(&[(0x01, 0x80)]);
    let mut address = EUI;
    address[7] = 0x02;
    devices
        .identified(address, None, Some("TH01"), T0, &mut counter())
        .unwrap();
    assert!(devices.due_pings(T0 + 2 * HOUR).is_empty());
    let mut list = paired(&[(0x03, 0x8E)]).snapshot();
    list[0].device.last_seen = None;
    let mut never = Devices::from_list(list);
    assert!(never.due_pings(T0 + 2 * HOUR).is_empty());
}

#[test]
fn at_most_four_pings_a_second_the_others_a_second_later() {
    let list: Vec<(u8, u8)> = (1..=6).map(|last| (last, 0x8E)).collect();
    let mut devices = paired(&list);
    let at = T0 + 9 * MINUTE;
    let first = devices.due_pings(at);
    assert_eq!(first.len(), 4);
    assert!(
        devices.due_pings(at + 50).is_empty(),
        "not in the same second"
    );
    let next = devices.due_pings(at + 1000);
    assert_eq!(next.len(), 2);
    let mut lasts: Vec<u8> = first.iter().chain(&next).map(|t| t.eui64[7]).collect();
    lasts.sort_unstable();
    assert_eq!(lasts, [1, 2, 3, 4, 5, 6]);
}

// ---- Spec 044: 8 data a device ----

// The log lines of the tests of this file, to see a warning (the device's name or address is
// unique to its test).
struct Capture;
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if let Ok(mut lines) = LINES.lock() {
            lines.push(format!("{}: {}", record.level(), record.args()));
        }
    }
    fn flush(&self) {}
}

fn capture_warnings() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = log::set_logger(&Capture);
        log::set_max_level(log::LevelFilter::Warn);
    });
}

/// The warnings that name this text.
fn warnings_about(text: &str) -> Vec<String> {
    LINES
        .lock()
        .unwrap()
        .iter()
        .filter(|line| line.starts_with("WARN") && line.contains(text))
        .cloned()
        .collect()
}

/// A device of `count` data of its own keys (`extra0`...), as a file can hold it.
fn device_of_data(count: usize, name: &str) -> Vec<DeviceWithDetails> {
    let mut random = counter();
    let mut one = Devices::new();
    one.reporting_configured(eui(0xC9), &[0x0402], T0, &mut random)
        .unwrap();
    let mut list = one.snapshot();
    let data = list[0].data[0].clone();
    list[0].device.name = name.into();
    list[0].data.clear();
    for i in 0..count {
        let mut more = data.clone();
        more.key = format!("extra{i}").into();
        list[0].data.push(more);
    }
    list
}

#[test]
fn a_ninth_data_is_not_added_and_said_once_per_device_and_key() {
    capture_warnings();
    let mut random = counter();
    let address = eui(0xC8);
    let mut list = device_of_data(MAX_DATA, "Full device");
    list[0].device.source_device_id = "0x00124b00123456c8".into();
    let mut full = Devices::from_list(list);
    // Two frames that each carry the same two keys.
    for _ in 0..2 {
        full.reporting_configured(address, &[0x0402, 0x0405], T0, &mut random)
            .unwrap();
    }
    let item = &full.list()[0];
    assert_eq!(item.data.len(), MAX_DATA);
    assert!(!item.data.iter().any(|d| d.key == "temperature"));
    let said = warnings_about("0x00124b00123456c8: more than 8 data");
    assert_eq!(said.len(), 2, "once per key, not per frame: {said:?}");
    assert!(said.iter().any(|l| l.ends_with("temperature not added")));
    assert!(said.iter().any(|l| l.ends_with("humidity not added")));
}

#[test]
fn the_ias_motion_multi_sensor_has_exactly_its_eight_data() {
    let mut random = counter();
    let mut devices = Devices::new();
    for event in [
        PairingEvent::Identified {
            eui64: EUI,
            manufacturer: Some("eWeLink".into()),
            model: Some("MS01".into()),
        },
        PairingEvent::ReportingConfigured {
            eui64: EUI,
            ok: vec![0x0001, 0x0402, 0x0405, 0x0400],
            failed: vec![],
            no_descriptor: false,
            enrollment: Some(Enrollment {
                zone_type: Some(0x000D),
                outcome: EnrollmentOutcome::Enrolled,
            }),
            outputs: vec![],
            failed_outputs: vec![],
            main_endpoint: 1,
        },
        // The tamper and the low battery bits, set for the first time.
        PairingEvent::Measures(MeasureEvent {
            sender: Sender::Eui64(EUI),
            endpoint: 1,
            measures: from_zone_status(0x000D),
        }),
    ] {
        devices.apply(&event, T0, &mut random).unwrap();
    }
    let mut found = keys(&devices.list()[0]);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            "battery",
            "battery_low",
            "humidity",
            "illuminance",
            "occupancy",
            "tamper",
            "temperature",
            "voltage"
        ]
    );
    assert_eq!(devices.list()[0].data.len(), MAX_DATA);
}

#[test]
fn a_stored_device_with_twelve_data_keeps_its_first_eight_and_says_so_once() {
    capture_warnings();
    let mut list = device_of_data(12, "Twelve data device");
    let first_eight: Vec<String> = list[0].data[..8]
        .iter()
        .map(|d| d.key.to_string())
        .collect();
    let other = device_of_data(3, "Three data device");
    list.push({
        let mut d = other[0].clone();
        d.device.id = solite_core::devices::Id::from_random([0x77; 16]);
        d
    });
    let devices = Devices::from_list(list);
    let kept: Vec<String> = devices.list()[0]
        .data
        .iter()
        .map(|d| d.key.to_string())
        .collect();
    assert_eq!(kept, first_eight, "the file's order");
    assert_eq!(
        devices.list()[1].data.len(),
        3,
        "the other device is unchanged"
    );
    assert_eq!(
        warnings_about("Twelve data device"),
        ["WARN: devices: Twelve data device: 12 data, 4 not kept (at most 8)"]
    );
    assert!(warnings_about("Three data device").is_empty());
}

// ---- A remote's `action` (spec 049) ----

#[test]
fn a_remote_gets_the_action_data_and_each_press_is_an_update_even_when_equal() {
    use solite_core::radio::measures::REMOTE_ACTION;
    use solite_core::radio::zcl::Action;
    let mut devices = Devices::new();
    let mut random = counter();
    devices
        .identified(EUI, Some("TEST"), Some("BTN01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(EUI, &[REMOTE_ACTION], T0, &mut random)
        .unwrap();
    let data = &devices.list()[0].data;
    assert_eq!(data.len(), 1);
    assert_eq!(
        (&*data[0].key, data[0].value_type, &*data[0].category),
        ("action", ValueType::Text, "action")
    );
    assert_eq!(data[0].unit, None);
    let press = |command| MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint: 1,
        measures: vec![Measure {
            kind: "action",
            value: Value::Action(command),
            unit: "",
            device_value: None,
        }],
    };
    let mut told = Vec::new();
    for (i, command) in [Action::Toggle, Action::Toggle, Action::Recall(7)]
        .into_iter()
        .enumerate()
    {
        devices
            .measures_with(
                &press(command),
                T0 + i as u64,
                &mut counter(),
                &mut |_, data, previous| {
                    told.push((previous.clone(), data.value.clone()));
                },
            )
            .unwrap();
    }
    let value = |text: &str| serde_json::Value::String(text.into());
    assert_eq!(
        told,
        vec![
            (serde_json::Value::Null, value("toggle")),
            (value("toggle"), value("toggle")),
            (value("toggle"), value("recall_7")),
        ]
    );
}

fn event_of(kind: &'static str, value: Value) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint: 1,
        measures: vec![Measure {
            kind,
            value,
            unit: "",
            device_value: None,
        }],
    }
}

#[test]
fn a_boolean_changing_is_a_state_and_the_same_boolean_again_only_a_measure() {
    let mut devices = colour_bulb();
    devices.clear_changes();
    let at = |devices: &mut Devices, on: bool, now: u64| {
        devices
            .measures(
                &event_of("on_off_state", Value::Bool(on)),
                now,
                &mut counter(),
            )
            .unwrap();
    };
    at(&mut devices, true, T0 + 1000);
    assert_eq!(
        devices.reading_changes(),
        (true, true),
        "a state, and lastSeen"
    );
    devices.clear_changes();
    at(&mut devices, true, T0 + 2000);
    assert_eq!(
        devices.reading_changes(),
        (false, true),
        "no state, only lastSeen"
    );
}

#[test]
fn a_colour_changing_is_a_state() {
    let mut devices = colour_bulb();
    colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 1000,
    );
    devices.clear_changes();
    colour_frame(
        &mut devices,
        &[("color_x", 0.2), ("color_y", 0.6)],
        T0 + 2000,
    );
    assert_eq!(devices.reading_changes(), (false, true), "same colour");
    colour_frame(&mut devices, &[("color_x", 0.3)], T0 + 3000);
    assert_eq!(devices.reading_changes(), (true, true), "a new colour");
}

#[test]
fn a_brightness_changing_is_a_measure_and_never_a_state() {
    let mut devices = colour_bulb();
    devices.clear_changes();
    devices
        .measures(
            &event_of("light_brightness", Value::Number(120.0)),
            T0 + 1000,
            &mut counter(),
        )
        .unwrap();
    assert!(!devices.reading_changes().0);
    assert!(devices.reading_changes().1);
}

// ---- Two-output relays (spec 093) ----

fn duo_event(outputs: &[u8], ok: &[u16]) -> PairingEvent {
    PairingEvent::ReportingConfigured {
        eui64: EUI,
        ok: ok.to_vec(),
        failed: vec![],
        no_descriptor: false,
        enrollment: None,
        outputs: outputs.to_vec(),
        failed_outputs: vec![],
        main_endpoint: 1,
    }
}

fn identified_event() -> PairingEvent {
    PairingEvent::Identified {
        eui64: EUI,
        manufacturer: Some("SONOFF".into()),
        model: Some("MINI-ZB2GS".into()),
    }
}

/// A MINI DUO paired the way the radio's events say.
fn duo(random: &mut impl FnMut(&mut [u8]) -> Result<(), String>) -> Devices {
    let mut devices = Devices::new();
    for event in [identified_event(), duo_event(&[1, 2], &[])] {
        devices.apply(&event, T0, random).unwrap();
    }
    devices
}

fn light_state_from(endpoint: u8, on: bool) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64(EUI),
        endpoint,
        measures: vec![Measure {
            kind: "on_off_state",
            value: Value::Bool(on),
            unit: "",
            device_value: None,
        }],
    }
}

fn output_value<'a>(device: &'a DeviceWithDetails, key: &str) -> &'a serde_json::Value {
    &device.data.iter().find(|d| &*d.key == key).unwrap().value
}

#[test]
fn two_outputs_give_state_l1_and_state_l2_data_and_orders_and_no_state() {
    let mut random = counter();
    let devices = duo(&mut random);
    let device = devices.by_eui64(&EUI).unwrap();
    assert_eq!(keys(device), vec!["state_l1", "state_l2"]);
    for data in &device.data {
        assert_eq!(data.value_type, ValueType::Boolean);
        assert_eq!(&*data.category, "on_off_state");
    }
    let orders: Vec<&str> = device.orders.iter().map(|o| &*o.key).collect();
    assert_eq!(orders, vec!["state_l1", "state_l2"]);
    for order in &device.orders {
        assert_eq!(order.value_type, ValueType::Boolean);
        assert_eq!(order.category.as_deref(), Some("toggle_power"));
        assert_eq!(order.value_on.as_deref(), Some("ON"));
        assert_eq!(order.value_off.as_deref(), Some("OFF"));
    }
    assert_eq!(device.route.endpoint, Some(1));
}

#[test]
fn the_outputs_stand_where_state_stands_in_the_table_of_the_data() {
    let mut random = counter();
    let mut devices = Devices::new();
    devices.apply(&identified_event(), T0, &mut random).unwrap();
    // The metering and the battery come with the outputs: `state_l<n>` first of the three groups.
    devices
        .apply(&duo_event(&[1, 2], &[0x0001, 0x0008]), T0, &mut random)
        .unwrap();
    assert_eq!(
        keys(devices.by_eui64(&EUI).unwrap()),
        vec!["state_l1", "state_l2", "brightness", "battery", "voltage"]
    );
}

#[test]
fn a_single_output_device_has_state_and_the_outputs_function_is_not_called() {
    let mut random = counter();
    let mut devices = Devices::new();
    for event in [identified_event(), duo_event(&[], &[0x0006])] {
        devices.apply(&event, T0, &mut random).unwrap();
    }
    let device = devices.by_eui64(&EUI).unwrap();
    assert_eq!(keys(device), vec!["state"]);
    assert_eq!(device.orders.len(), 1);
    assert_eq!(&*device.orders[0].key, "state");
    // The route is left to the frames.
    assert_eq!(device.route.endpoint, None);
}

#[test]
fn the_outputs_data_are_kept_first_under_the_bound_of_8_data() {
    let mut random = counter();
    let mut devices = Devices::new();
    devices.apply(&identified_event(), T0, &mut random).unwrap();
    // 4 outputs and clusters that give 6 more data: the 4 states, then the first 4 others.
    devices
        .apply(
            &duo_event(&[1, 2, 3, 4], &[0x0001, 0x0B04, 0x0702]),
            T0,
            &mut random,
        )
        .unwrap();
    let device = devices.by_eui64(&EUI).unwrap();
    assert_eq!(device.data.len(), MAX_DATA);
    assert_eq!(
        keys(device),
        vec![
            "state_l1", "state_l2", "state_l3", "state_l4", "battery", "voltage", "power",
            "current"
        ]
    );
    assert_eq!(device.orders.len(), MAX_ORDERS);
}

#[test]
fn a_stored_device_with_outputs_keeps_its_keys_borrowed_and_is_written_back_identical() {
    let mut random = counter();
    let devices = duo(&mut random);
    let json = devices.to_json().unwrap();
    let list = parse_list(&json).unwrap();
    for data in &list[0].data {
        assert!(matches!(data.key, Cow::Borrowed(_)), "{}", data.key);
    }
    for order in &list[0].orders {
        assert!(matches!(order.key, Cow::Borrowed(_)), "{}", order.key);
    }
    assert_eq!(Devices::from_list(list).to_json().unwrap(), json);
}

#[test]
fn a_duo_paired_again_without_being_deleted_keeps_state_beside_the_outputs_and_never_sets_it() {
    let mut random = counter();
    let mut devices = Devices::new();
    // Paired before this version: `state`, one order.
    for event in [identified_event(), duo_event(&[], &[0x0006])] {
        devices.apply(&event, T0, &mut random).unwrap();
    }
    let state_id = devices.by_eui64(&EUI).unwrap().data[0].id;
    devices
        .apply(&duo_event(&[1, 2], &[]), T0, &mut random)
        .unwrap();
    let device = devices.by_eui64(&EUI).unwrap();
    assert_eq!(keys(device), vec!["state", "state_l1", "state_l2"]);
    assert_eq!(device.data[0].id, state_id, "kept with its id");
    assert_eq!(device.orders.len(), 3);
    devices
        .measures(&light_state_from(1, true), T0 + 1, &mut random)
        .unwrap();
    let device = devices.by_eui64(&EUI).unwrap();
    assert_eq!(output_value(device, "state_l1"), &serde_json::json!(true));
    assert_eq!(output_value(device, "state"), &serde_json::Value::Null);
}

#[test]
fn an_on_off_report_from_endpoint_2_sets_state_l2_only_with_one_event_of_that_key() {
    let mut random = counter();
    let mut devices = duo(&mut random);
    let mut updated = Vec::new();
    devices
        .measures_with(
            &light_state_from(2, true),
            T0 + 1,
            &mut random,
            &mut |_, data, _| updated.push(data.key.to_string()),
        )
        .unwrap();
    let device = devices.by_eui64(&EUI).unwrap();
    assert_eq!(output_value(device, "state_l2"), &serde_json::json!(true));
    assert_eq!(output_value(device, "state_l1"), &serde_json::Value::Null);
    assert_eq!(updated, vec!["state_l2"]);
}

#[test]
fn an_on_off_report_from_an_endpoint_that_is_no_output_is_ignored() {
    let mut random = counter();
    let mut devices = duo(&mut random);
    let mut updated = 0;
    devices
        .measures_with(
            &light_state_from(3, true),
            T0 + 1,
            &mut random,
            &mut |_, _, _| updated += 1,
        )
        .unwrap();
    let device = devices.by_eui64(&EUI).unwrap();
    assert_eq!(updated, 0);
    assert!(device.data.iter().all(|d| d.value.is_null()));
}

#[test]
fn a_single_output_device_sets_its_state_whatever_the_endpoint() {
    let mut random = counter();
    let mut devices = Devices::new();
    for event in [identified_event(), duo_event(&[], &[0x0006])] {
        devices.apply(&event, T0, &mut random).unwrap();
    }
    devices
        .measures(&light_state_from(2, true), T0 + 1, &mut random)
        .unwrap();
    assert_eq!(
        output_value(devices.by_eui64(&EUI).unwrap(), "state"),
        &serde_json::json!(true)
    );
}

#[test]
fn an_old_stored_duo_with_state_only_sets_state_from_endpoint_2_as_before() {
    let mut random = counter();
    let mut devices = Devices::new();
    for event in [identified_event(), duo_event(&[], &[0x0006])] {
        devices.apply(&event, T0, &mut random).unwrap();
    }
    devices
        .measures(&light_state_from(2, false), T0 + 1, &mut random)
        .unwrap();
    assert_eq!(
        output_value(devices.by_eui64(&EUI).unwrap(), "state"),
        &serde_json::json!(false)
    );
}

#[test]
fn reports_alternating_between_the_outputs_never_move_the_route_nor_mark_the_definitions() {
    use solite_core::radio::RouteUpdate;
    let mut random = counter();
    let mut devices = duo(&mut random);
    devices.clear_changes();
    for (nwk, endpoint) in [(0x1111, 1), (0x1111, 2), (0x1111, 1), (0x1111, 2)] {
        devices.set_route(&RouteUpdate {
            eui64: EUI,
            nwk,
            endpoint: Some(endpoint),
        });
    }
    let route = devices.by_eui64(&EUI).unwrap().route;
    assert_eq!(route.endpoint, Some(1), "the main endpoint stays");
    assert_eq!(route.nwk, Some(0x1111), "the address still follows");
    // The address changed once (a definition); the alternation changed nothing more.
    devices.clear_changes();
    for endpoint in [2, 1, 2] {
        devices.set_route(&RouteUpdate {
            eui64: EUI,
            nwk: 0x1111,
            endpoint: Some(endpoint),
        });
    }
    assert_eq!(devices.changes(), (false, false));
}

#[test]
fn a_single_output_devices_route_follows_its_frames_as_before() {
    use solite_core::radio::RouteUpdate;
    let mut random = counter();
    let mut devices = Devices::new();
    for event in [identified_event(), duo_event(&[], &[0x0006])] {
        devices.apply(&event, T0, &mut random).unwrap();
    }
    devices.clear_changes();
    devices.set_route(&RouteUpdate {
        eui64: EUI,
        nwk: 0x2222,
        endpoint: Some(3),
    });
    assert_eq!(devices.by_eui64(&EUI).unwrap().route.endpoint, Some(3));
    assert_eq!(devices.changes(), (true, false));
}

#[test]
fn a_device_with_no_order_never_rewrites_the_definitions_for_its_endpoint() {
    use solite_core::radio::RouteUpdate;
    let mut random = counter();
    let mut devices = Devices::new();
    // A remote: it sends commands, it receives none.
    devices.apply(&identified_event(), T0, &mut random).unwrap();
    assert!(devices.list()[0].orders.is_empty());
    let press = |devices: &mut Devices, endpoint| {
        devices.set_route(&RouteUpdate {
            eui64: EUI,
            nwk: 0x2222,
            endpoint: Some(endpoint),
        });
    };
    press(&mut devices, 1);
    devices.clear_changes();
    for endpoint in [2, 1, 3] {
        press(&mut devices, endpoint);
        assert_eq!(devices.changes(), (false, false), "endpoint {endpoint}");
    }
    let route = devices.by_eui64(&EUI).unwrap().route;
    assert_eq!(route.endpoint, Some(3), "still followed in RAM");
}

// ---- The table of known models (spec 097) ----

mod known_models {
    use super::*;
    use serde_json::Value as Json;
    use solite_core::radio::measures::REMOTE_ACTION;
    use solite_core::radio::zcl::Action;
    use solite_core::radio::{Enrollment, EnrollmentOutcome, RouteUpdate};

    const AQARA: &str = "LUMI";

    fn unit_of(kind: &'static str, value: Value, unit: &'static str) -> Measure {
        Measure {
            kind,
            value,
            unit,
            device_value: None,
        }
    }

    fn event(measures: Vec<Measure>) -> MeasureEvent {
        MeasureEvent {
            sender: Sender::Eui64(EUI),
            endpoint: 1,
            measures,
        }
    }

    fn voltage_mv(mv: f64) -> Measure {
        Measure {
            kind: "voltage",
            value: Value::Number(mv / 1000.0),
            unit: "V",
            device_value: Some(mv),
        }
    }

    fn flag(kind: &'static str, on: bool) -> Measure {
        unit_of(kind, Value::Bool(on), "")
    }

    fn num(kind: &'static str, value: f64) -> Measure {
        unit_of(kind, Value::Number(value), "")
    }

    fn named(command: Action) -> Measure {
        unit_of("action", Value::Action(command), "")
    }

    fn data_value(devices: &Devices, key: &str) -> Option<Json> {
        devices.list()[0]
            .data
            .iter()
            .find(|d| &*d.key == key)
            .map(|d| d.value.clone())
    }

    fn order_keys(devices: &Devices) -> Vec<&str> {
        devices.list()[0].orders.iter().map(|o| &*o.key).collect()
    }

    /// Identifies the device with this manufacturer and model (and nothing else).
    fn identified(manufacturer: &str, model: &str) -> Devices {
        let mut devices = Devices::new();
        devices
            .identified(EUI, Some(manufacturer), Some(model), T0, &mut counter())
            .unwrap();
        devices
    }

    /// Applies the measures at `now`, counting the data told as updated.
    fn apply(devices: &mut Devices, now: u64, measures: Vec<Measure>) -> Vec<(String, Json)> {
        let mut told = Vec::new();
        devices
            .measures_with(&event(measures), now, &mut counter(), &mut |_, data, _| {
                told.push((data.key.to_string(), data.value.clone()))
            })
            .unwrap();
        told
    }

    fn text(value: &str) -> Json {
        Json::String(value.to_string())
    }

    #[test]
    fn an_aqara_weather_sensor_has_its_data_from_the_table_and_no_order() {
        let devices = identified(AQARA, "lumi.weather");
        assert_eq!(
            keys(&devices.list()[0]),
            vec!["temperature", "humidity", "pressure", "battery", "voltage"]
        );
        assert!(order_keys(&devices).is_empty());
    }

    #[test]
    fn an_aqara_door_sensors_on_off_is_its_contact_and_it_has_no_state_and_no_order() {
        let mut devices = identified(AQARA, "lumi.sensor_magnet.aq2");
        assert_eq!(
            keys(&devices.list()[0]),
            vec!["contact", "battery", "voltage"]
        );
        assert!(order_keys(&devices).is_empty());
        let opened = apply(&mut devices, T0 + 1, vec![flag("on_off_state", true)]);
        assert_eq!(data_value(&devices, "contact"), Some(Json::Bool(false)));
        let closed = apply(&mut devices, T0 + 2, vec![flag("on_off_state", false)]);
        assert_eq!(data_value(&devices, "contact"), Some(Json::Bool(true)));
        assert_eq!(opened.len() + closed.len(), 2);
    }

    #[test]
    fn a_leak_sensor_has_water_leak_from_the_table_even_if_its_enrollment_failed() {
        let mut devices = identified(AQARA, "lumi.sensor_wleak.aq1");
        devices
            .apply(
                &PairingEvent::ReportsByItself {
                    eui64: EUI,
                    enrollment: Some(Enrollment {
                        zone_type: None,
                        outcome: EnrollmentOutcome::Failed,
                    }),
                },
                T0,
                &mut counter(),
            )
            .unwrap();
        assert_eq!(
            keys(&devices.list()[0]),
            vec!["water_leak", "battery", "voltage"]
        );
        apply(&mut devices, T0 + 1, vec![flag("alarm", true)]);
        assert_eq!(data_value(&devices, "water_leak"), Some(Json::Bool(true)));
    }

    #[test]
    fn the_mini_switch_gives_its_presses_each_one_an_event() {
        let mut devices = identified(AQARA, "lumi.sensor_switch.aq2");
        assert_eq!(
            keys(&devices.list()[0]),
            vec!["battery", "voltage", "action"]
        );
        let single = apply(&mut devices, T0 + 1, vec![flag("on_off_state", true)]);
        let again = apply(&mut devices, T0 + 2, vec![flag("on_off_state", true)]);
        let double = apply(&mut devices, T0 + 3, vec![num("clicks", 2.0)]);
        let nothing = apply(&mut devices, T0 + 4, vec![flag("on_off_state", false)]);
        assert_eq!(single, vec![("action".to_string(), text("single"))]);
        assert_eq!(again, single);
        assert_eq!(double, vec![("action".to_string(), text("double"))]);
        assert!(nothing.is_empty());
        assert_eq!(data_value(&devices, "action"), Some(text("double")));
    }

    #[test]
    fn the_b1acn01_gives_hold_release_and_double_from_its_multistate_input() {
        let mut devices = identified(AQARA, "lumi.remote.b1acn01");
        let mut seen = Vec::new();
        for (i, value) in [0.0, 255.0, 2.0].into_iter().enumerate() {
            let told = apply(&mut devices, T0 + i as u64, vec![num("multistate", value)]);
            seen.push(told[0].1.clone());
        }
        assert_eq!(seen, vec![text("hold"), text("release"), text("double")]);
    }

    #[test]
    fn the_sonoff_button_names_toggle_on_off_single_double_long() {
        let mut devices = identified("eWeLink", "WB01");
        devices
            .reporting_configured(EUI, &[0x0001, REMOTE_ACTION], T0, &mut counter())
            .unwrap();
        let mut seen = Vec::new();
        for (i, command) in [Action::Toggle, Action::On, Action::Off]
            .into_iter()
            .enumerate()
        {
            let told = apply(&mut devices, T0 + i as u64, vec![named(command)]);
            seen.push(told[0].1.clone());
        }
        assert_eq!(seen, vec![text("single"), text("double"), text("long")]);
    }

    #[test]
    fn an_aqara_motion_sensors_illuminance_is_lux_and_means_motion() {
        let mut devices = identified(AQARA, "lumi.sensor_motion.aq2");
        assert_eq!(
            keys(&devices.list()[0]),
            vec!["illuminance", "occupancy", "battery", "voltage"]
        );
        apply(
            &mut devices,
            T0 + 1,
            vec![num("luminosity", 1.0), num("luminosity_raw", 150.0)],
        );
        assert_eq!(data_value(&devices, "illuminance"), Some(Json::from(150)));
        assert_eq!(data_value(&devices, "occupancy"), Some(Json::Bool(true)));
    }

    /// An Aqara motion sensor that reported motion at `T0`.
    fn moving() -> Devices {
        let mut devices = identified(AQARA, "lumi.sensor_motion.aq2");
        apply(&mut devices, T0, vec![flag("motion", true)]);
        devices
    }

    fn expire(devices: &mut Devices, now: u64) -> usize {
        let mut told = 0;
        devices.expire_motion(now, &mut |_, data, _| {
            assert_eq!(&*data.key, "occupancy");
            assert_eq!(data.value, Json::Bool(false));
            told += 1;
        });
        told
    }

    #[test]
    fn the_motion_goes_back_to_false_90_seconds_after_the_last_report_with_one_event() {
        let mut devices = moving();
        assert_eq!(expire(&mut devices, T0 + 89_000), 0);
        assert_eq!(expire(&mut devices, T0 + 90_000), 0);
        assert_eq!(expire(&mut devices, T0 + 90_001), 1);
        assert_eq!(data_value(&devices, "occupancy"), Some(Json::Bool(false)));
        assert_eq!(expire(&mut devices, T0 + 200_000), 0);
    }

    #[test]
    fn a_second_motion_pushes_the_return_to_false() {
        let mut devices = moving();
        apply(&mut devices, T0 + 60_000, vec![flag("motion", true)]);
        assert_eq!(expire(&mut devices, T0 + 149_000), 0);
        assert_eq!(expire(&mut devices, T0 + 150_001), 1);
    }

    #[test]
    fn a_motion_no_report_ever_clears_goes_false_at_the_first_check_after_a_restart() {
        let devices = moving();
        let json = devices.to_json().unwrap();
        let mut loaded = Devices::from_list(parse_list(&json).unwrap());
        // The reading is 10 minutes old when the first check runs.
        assert_eq!(expire(&mut loaded, T0 + 10 * MINUTE), 1);
        assert_eq!(data_value(&loaded, "occupancy"), Some(Json::Bool(false)));
    }

    #[test]
    fn a_motion_with_no_last_updated_goes_false_at_once_and_a_future_one_counts_as_now() {
        // Forgotten at load: a stored `true` whose date is of a former boot (before 2001).
        let mut devices = moving();
        let json = devices.to_json().unwrap();
        let mut value: Json = serde_json::from_str(&json).unwrap();
        for data in value[0]["data"].as_array_mut().unwrap() {
            if data["key"] == "occupancy" {
                data["lastUpdated"] = text("1970-01-01T00:00:10.000Z");
                data["value"] = Json::Bool(true);
            }
        }
        let mut loaded = Devices::from_list(parse_list(&value.to_string()).unwrap());
        assert_eq!(data_value(&loaded, "occupancy"), Some(Json::Bool(true)));
        assert_eq!(expire(&mut loaded, T0), 1);

        // The clock was set back: `lastUpdated` is 30 s after now, counted as now.
        apply(&mut devices, T0 + 30_000, vec![flag("motion", true)]);
        assert_eq!(expire(&mut devices, T0), 0);
        assert_eq!(expire(&mut devices, T0 + 90_000), 0);
        assert_eq!(expire(&mut devices, T0 + 90_001), 1);
    }

    #[test]
    fn a_generic_motion_sensor_is_never_expired() {
        let mut devices = Devices::new();
        devices
            .identified(EUI, Some("eWeLink"), Some("MS01"), T0, &mut counter())
            .unwrap();
        devices
            .zone_enrolled(
                EUI,
                &Enrollment {
                    zone_type: Some(0x000D),
                    outcome: EnrollmentOutcome::Enrolled,
                },
                T0,
                &mut counter(),
            )
            .unwrap();
        apply(&mut devices, T0, vec![flag("alarm", true)]);
        assert_eq!(data_value(&devices, "occupancy"), Some(Json::Bool(true)));
        assert_eq!(expire(&mut devices, T0 + HOUR), 0);
        assert_eq!(data_value(&devices, "occupancy"), Some(Json::Bool(true)));
    }

    #[test]
    fn the_wiser_valves_battery_is_computed_from_its_voltage_and_its_percentage_is_ignored() {
        let mut devices = identified("Schneider Electric", "iTRV");
        devices
            .reporting_configured(EUI, &[0x0001, 0x0201], T0, &mut counter())
            .unwrap();
        apply(&mut devices, T0 + 1, vec![voltage_mv(2900.0)]);
        assert_eq!(data_value(&devices, "voltage"), Some(Json::from(2900)));
        assert_eq!(data_value(&devices, "battery"), Some(Json::from(57)));
        let battery = Measure {
            kind: "battery",
            value: Value::Number(100.0),
            unit: "%",
            device_value: None,
        };
        apply(&mut devices, T0 + 2, vec![battery]);
        assert_eq!(data_value(&devices, "battery"), Some(Json::from(57)));
    }

    #[test]
    fn the_wiser_valve_has_its_battery_data_even_if_the_power_setup_was_refused() {
        let mut devices = identified("Schneider Electric", "iTRV");
        // Only the thermostat's setup succeeded.
        devices
            .reporting_configured(EUI, &[0x0201], T0, &mut counter())
            .unwrap();
        let mut got = keys(&devices.list()[0]);
        got.sort_unstable();
        assert_eq!(
            got,
            vec!["battery", "local_temperature", "setpoint", "voltage"]
        );
    }

    #[test]
    fn the_legrand_shutter_has_its_position_and_orders_from_the_table_at_identification() {
        let devices = identified("Legrand", "Shutter switch with neutral");
        assert_eq!(keys(&devices.list()[0]), vec!["position"]);
        assert_eq!(order_keys(&devices), vec!["state", "position"]);
    }

    #[test]
    fn the_odace_dimmers_route_stays_on_endpoint_3_whatever_endpoint_a_frame_comes_from() {
        let mut devices = identified("Schneider Electric", "NHPB/UNIDIM/1");
        devices
            .apply(
                &PairingEvent::ReportingConfigured {
                    eui64: EUI,
                    ok: vec![0x0006, 0x0008],
                    failed: vec![],
                    no_descriptor: false,
                    enrollment: None,
                    outputs: vec![],
                    failed_outputs: vec![],
                    main_endpoint: 3,
                },
                T0,
                &mut counter(),
            )
            .unwrap();
        assert_eq!(devices.list()[0].route.endpoint, Some(3));
        devices.set_route(&RouteUpdate {
            eui64: EUI,
            nwk: 0x1234,
            endpoint: Some(21),
        });
        assert_eq!(devices.list()[0].route.endpoint, Some(3));
        assert_eq!(devices.list()[0].route.nwk, Some(0x1234));
    }

    #[test]
    fn a_stored_aqara_device_is_known_at_load() {
        let devices = identified(AQARA, "lumi.weather");
        let json = devices.to_json().unwrap();
        let mut loaded = Devices::from_list(parse_list(&json).unwrap());
        apply(&mut loaded, T0 + 1, vec![voltage_mv(2950.0)]);
        assert_eq!(data_value(&loaded, "battery"), Some(Json::from(67)));
    }

    /// A door sensor paired before this version: a light, with `state` and its order, whose model
    /// is the table's.
    fn door_paired_before() -> Devices {
        let mut devices = identified(AQARA, "other");
        devices
            .reporting_configured(EUI, &[0x0006], T0, &mut counter())
            .unwrap();
        let json = devices
            .to_json()
            .unwrap()
            .replace("\"other\"", "\"lumi.sensor_magnet.aq2\"");
        Devices::from_list(parse_list(&json).unwrap())
    }

    #[test]
    fn a_door_sensor_paired_before_keeps_its_state_and_its_order() {
        let mut devices = door_paired_before();
        assert_eq!(keys(&devices.list()[0]), vec!["state"]);
        apply(&mut devices, T0 + 1, vec![flag("on_off_state", true)]);
        assert_eq!(data_value(&devices, "state"), Some(Json::Bool(true)));
        apply(&mut devices, T0 + 2, vec![flag("on_off_state", false)]);
        assert_eq!(data_value(&devices, "state"), Some(Json::Bool(false)));
        assert_eq!(order_keys(&devices), vec!["state"]);
    }

    #[test]
    fn a_door_sensor_paired_again_without_deletion_has_both_state_and_contact() {
        let mut devices = door_paired_before();
        devices
            .identified(
                EUI,
                Some(AQARA),
                Some("lumi.sensor_magnet.aq2"),
                T0 + 5,
                &mut counter(),
            )
            .unwrap();
        let mut got = keys(&devices.list()[0]);
        got.sort_unstable();
        assert_eq!(got, vec!["battery", "contact", "state", "voltage"]);
        apply(&mut devices, T0 + 6, vec![flag("on_off_state", true)]);
        assert_eq!(data_value(&devices, "contact"), Some(Json::Bool(false)));
        assert_eq!(data_value(&devices, "state"), Some(Json::Bool(true)));
        assert_eq!(order_keys(&devices), vec!["state"]);
    }

    #[test]
    fn an_unknown_model_gets_nothing_from_the_new_kinds_and_keeps_the_zcls_illuminance() {
        let mut devices = identified("Other", "X1");
        devices
            .reporting_configured(EUI, &[0x0400], T0, &mut counter())
            .unwrap();
        let before = keys(&devices.list()[0]).len();
        let told = apply(
            &mut devices,
            T0 + 1,
            vec![
                num("clicks", 2.0),
                num("multistate", 1.0),
                voltage_mv(2950.0),
                unit_of("luminosity", Value::Number(1.0), "lx"),
                num("luminosity_raw", 150.0),
            ],
        );
        assert_eq!(keys(&devices.list()[0]).len(), before);
        assert_eq!(told, vec![("illuminance".to_string(), Json::from(1))]);
        assert_eq!(data_value(&devices, "illuminance"), Some(Json::from(1)));
    }

    #[test]
    fn an_odace_dimmer_listing_only_endpoint_1_keeps_its_route_on_the_frames_endpoint() {
        let mut devices = identified("Schneider Electric", "NHPB/UNIDIM/1");
        devices
            .apply(
                &PairingEvent::ReportingConfigured {
                    eui64: EUI,
                    ok: vec![0x0006, 0x0008],
                    failed: vec![],
                    no_descriptor: false,
                    enrollment: None,
                    outputs: vec![],
                    failed_outputs: vec![],
                    main_endpoint: 1,
                },
                T0,
                &mut counter(),
            )
            .unwrap();
        devices.set_route(&RouteUpdate {
            eui64: EUI,
            nwk: 0x1234,
            endpoint: Some(1),
        });
        assert_eq!(devices.list()[0].route.endpoint, Some(1));
    }

    /// A device of this model paired before the table: its data are those of `clusters`.
    fn stored_before(model: &str, clusters: &[u16]) -> Devices {
        let mut devices = identified(AQARA, "other");
        devices
            .reporting_configured(EUI, clusters, T0, &mut counter())
            .unwrap();
        let json = devices
            .to_json()
            .unwrap()
            .replace("\"other\"", &format!("\"{model}\""));
        Devices::from_list(parse_list(&json).unwrap())
    }

    #[test]
    fn a_mini_switch_stored_before_keeps_its_state_and_is_read_as_before() {
        let mut devices = stored_before("lumi.sensor_switch.aq2", &[0x0006]);
        apply(&mut devices, T0 + 1, vec![flag("on_off_state", true)]);
        assert_eq!(data_value(&devices, "state"), Some(Json::Bool(true)));
        assert_eq!(data_value(&devices, "action"), None);
    }

    #[test]
    fn a_motion_sensor_stored_before_keeps_the_zcls_illuminance_and_its_motion() {
        let mut devices = stored_before("lumi.sensor_motion.aq2", &[0x0406, 0x0400]);
        apply(
            &mut devices,
            T0,
            vec![
                flag("motion", true),
                num("luminosity", 1.0),
                num("luminosity_raw", 150.0),
            ],
        );
        assert_eq!(data_value(&devices, "illuminance"), Some(Json::from(1)));
        assert_eq!(expire(&mut devices, T0 + HOUR), 0);
        assert_eq!(data_value(&devices, "occupancy"), Some(Json::Bool(true)));
    }

    #[test]
    fn the_table_is_looked_up_on_the_cleaned_text_at_load() {
        let devices = identified(AQARA, "lumi.weather");
        let json = devices
            .to_json()
            .unwrap()
            .replace("\"lumi.weather\"", "\" lumi.weather\"");
        let mut loaded = Devices::from_list(parse_list(&json).unwrap());
        apply(&mut loaded, T0 + 1, vec![voltage_mv(2950.0)]);
        assert_eq!(data_value(&loaded, "battery"), Some(Json::from(67)));
    }
}

// ---- The radio's freshness (spec 114) ----

fn radio_home(capabilities: &[(u8, u8)]) -> Devices {
    // (last byte of the address, capability): one paired device each.
    let mut devices = Devices::new();
    let mut random = counter();
    for (last, capability) in capabilities {
        devices.announced(eui(*last), *capability, T0);
        devices
            .identified(eui(*last), None, Some("TH01"), T0, &mut random)
            .unwrap();
    }
    devices
}

fn heard_count(devices: &Devices, at: u64) -> u32 {
    devices.radio_resources(at).per_hour
}

#[test]
fn a_paired_devices_measure_message_and_announce_are_each_recorded() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let before = heard_count(&devices, T0 + 1000);
    devices
        .measures(&temperature(20.0), T0 + 1000, &mut counter())
        .unwrap();
    assert_eq!(heard_count(&devices, T0 + 1000), before + 1);
    devices.apply_activity(
        &Activity::Message {
            sender: Sender::Eui64(EUI),
        },
        T0 + 2000,
    );
    assert_eq!(heard_count(&devices, T0 + 2000), before + 2);
    devices.apply_activity(
        &Activity::Announced {
            eui64: EUI,
            capability: 0x80,
        },
        T0 + 3000,
    );
    assert_eq!(heard_count(&devices, T0 + 3000), before + 3);
    assert_eq!(
        devices
            .radio_resources(T0 + 3000)
            .last_message_at
            .as_deref(),
        Some("2026-11-21T09:12:06.120Z")
    );
}

#[test]
fn a_strangers_message_is_not_recorded() {
    let mut devices = Devices::new();
    snzb02(&mut devices, &mut counter());
    let before = devices.radio_resources(T0 + 5000);
    devices.apply_activity(
        &Activity::Message {
            sender: Sender::Eui64(eui(0x99)),
        },
        T0 + 5000,
    );
    devices.apply_activity(
        &Activity::Message {
            sender: Sender::Nwk(0x1234),
        },
        T0 + 5000,
    );
    devices.apply_activity(
        &Activity::Announced {
            eui64: eui(0x99),
            capability: 0x8C,
        },
        T0 + 5000,
    );
    assert_eq!(devices.radio_resources(T0 + 5000), before);
}

#[test]
fn the_radio_silence_limit_follows_the_power_of_the_devices() {
    let limit = |devices: &Devices| devices.radio_resources(T0).silent_after_min;
    // A mains device, alone or with a battery one: 10 minutes.
    assert_eq!(limit(&radio_home(&[(1, 0x8C)])), Some(10));
    assert_eq!(limit(&radio_home(&[(1, 0x80), (2, 0x8C)])), Some(10));
    // Battery or unknown power only: 25 hours.
    assert_eq!(limit(&radio_home(&[(1, 0x80)])), Some(1500));
    let mut unknown = Devices::new();
    unknown
        .identified(EUI, None, Some("TH01"), T0, &mut counter())
        .unwrap();
    assert_eq!(limit(&unknown), Some(1500));
    // No device: no limit, never silent.
    let none = Devices::new();
    let mut none_started = Devices::new();
    none_started.start_radio(T0);
    let answer = none_started.radio_resources(T0 + 100 * HOUR);
    assert_eq!(limit(&none), None);
    assert_eq!(
        (answer.silent_after_min, answer.silent, answer.devices),
        (None, false, 0)
    );
}

#[test]
fn the_radio_is_silent_past_its_limit_from_the_last_message_or_the_start() {
    let mut mains = radio_home(&[(1, 0x8C)]);
    mains.start_radio(T0);
    let at = |d: &Devices, ms: u64| d.radio_resources(T0 + ms).silent;
    assert!(!at(&mains, 10 * MINUTE));
    assert!(at(&mains, 10 * MINUTE + 1));
    mains.apply_activity(
        &Activity::Message {
            sender: Sender::Eui64(eui(1)),
        },
        T0 + 8 * MINUTE,
    );
    assert!(!at(&mains, 18 * MINUTE));
    assert!(at(&mains, 18 * MINUTE + 1));
    // Battery only: 25 hours.
    let mut battery = radio_home(&[(1, 0x80)]);
    battery.start_radio(T0);
    assert!(!at(&battery, 25 * HOUR));
    assert!(at(&battery, 25 * HOUR + 1));
}

#[test]
fn the_home_starts_the_radio_at_its_first_turn_and_shifts_it_when_the_clock_is_set() {
    use solite_core::home::Home;
    // A mains device; the engine's first turn before the clock is set, then the clock set.
    let mut home = Home::from_devices(radio_home(&[(1, 0x8C)]), BOOT);
    home.observe_wall(BOOT);
    home.observe_wall(T0);
    // The start moved with the clock: silent only 10 minutes after it, not at once.
    let silent = |home: &Home, at: u64| home.resources(at).radio.map(|r| r.silent);
    assert_eq!(silent(&home, T0 + 10 * MINUTE), Some(false));
    assert_eq!(silent(&home, T0 + 10 * MINUTE + 1), Some(true));
}
