//! Spec 090 (energy, increment 086a): the registry makes Sowel's `energy` (the Wh since the
//! previous counter report) from the meter's counter `energy_total`, converts a device paired
//! before, and adds `voltage` and `power_factor` at their first valid reading.

mod support;

use std::sync::{Mutex, Once};

use serde_json::{Value as Json, json};
use solite_core::devices::{DeviceWithDetails, Devices, MAX_DATA, data_for_cluster, parse_list};
use solite_core::radio::measures::{Measure, Value};
use solite_core::radio::{MeasureEvent, Sender};
use support::{Rig, T0, eui};

const MINUTE: u64 = 60_000;

// ---- What the tests share ----

/// The warnings the code logs, kept so a test can see them. Every line names its device by
/// address, and each test has its own address, so tests running in parallel do not mix.
struct Capture;
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if let Ok(mut lines) = LINES.lock() {
            lines.push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

fn warnings(last: u8) -> Vec<String> {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = log::set_logger(&Capture);
        log::set_max_level(log::LevelFilter::Warn);
    });
    let text = format!("0x00124b00123456{last:02x}");
    LINES
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains(&text))
        .cloned()
        .collect()
}

/// Warnings of a device are read after the code ran: the logger must be set before.
fn logging() {
    let _ = warnings(0);
}

/// Random bytes that differ from call to call, from `start` (a test that restarts starts the
/// second source elsewhere, so no id is used twice).
fn random_from(start: u8) -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut n = start;
    move |buffer: &mut [u8]| {
        n = n.wrapping_add(1);
        buffer.fill(n);
        Ok(())
    }
}

/// A plug with Metering and Electrical Measurement, as a new pairing gives it.
fn plug(last: u8) -> Devices {
    let mut devices = Devices::new();
    let mut random = random_from(0);
    let e = eui(last);
    devices.announced(e, 0x8C, T0);
    devices
        .identified(e, Some("TEST"), Some("PLG01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(e, &[0x0006, 0x0702, 0x0B04], T0, &mut random)
        .unwrap();
    devices
}

fn event(last: u8, measures: Vec<Measure>) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64(eui(last)),
        endpoint: 1,
        measures,
    }
}

fn measure(kind: &'static str, value: f64, unit: &'static str) -> Measure {
    Measure {
        kind,
        value: Value::Number(value),
        unit,
        device_value: None,
    }
}

/// A counter report, in kWh.
fn counter(last: u8, kwh: f64) -> MeasureEvent {
    event(last, vec![measure("energy_total", kwh, "kWh")])
}

/// Applies an event at `now`; the data that got a value, in the order they were told, with the
/// value they have.
fn apply(devices: &mut Devices, event: &MeasureEvent, now: u64) -> Vec<(String, Json)> {
    apply_with(devices, event, now, &mut random_from(200))
}

fn apply_with(
    devices: &mut Devices,
    event: &MeasureEvent,
    now: u64,
    random: &mut impl FnMut(&mut [u8]) -> Result<(), String>,
) -> Vec<(String, Json)> {
    let mut told = Vec::new();
    devices
        .measures_with(event, now, random, &mut |_, data, _| {
            told.push((data.key.to_string(), data.value.clone()));
        })
        .unwrap();
    told
}

fn item(devices: &Devices, last: u8) -> &DeviceWithDetails {
    let text = format!("0x00124b00123456{last:02x}");
    devices
        .list()
        .iter()
        .find(|d| *d.device.source_device_id == *text)
        .unwrap()
}

fn data<'a>(
    devices: &'a Devices,
    last: u8,
    key: &str,
) -> Option<&'a solite_core::devices::DeviceData> {
    item(devices, last).data.iter().find(|d| d.key == key)
}

fn value(devices: &Devices, last: u8, key: &str) -> f64 {
    data(devices, last, key)
        .unwrap_or_else(|| panic!("no data {key}"))
        .value
        .as_f64()
        .unwrap_or_else(|| panic!("{key} is no number"))
}

fn keys(devices: &Devices, last: u8) -> Vec<String> {
    item(devices, last)
        .data
        .iter()
        .map(|d| d.key.to_string())
        .collect()
}

/// A device as `devices.json` kept it before this spec, written as JSON: the data given as
/// `(key, category, type, value, unit)`.
fn stored(last: u8, data: &[(&str, &str, &str, Json, Option<&str>)]) -> Devices {
    let id = |prefix: u8, j: usize| {
        format!("{prefix:02x}{last:02x}{j:02x}00-0000-4000-8000-000000000000")
    };
    let items: Vec<Json> = data
        .iter()
        .enumerate()
        .map(|(i, (key, category, kind, value, unit))| {
            let mut item = json!({
                "id": id(0xda, i),
                "deviceId": id(0xd0, 0),
                "key": key,
                "type": kind,
                "category": category,
                "value": value,
                "lastUpdated": solite_core::devices::format_iso(T0),
                "lastChanged": solite_core::devices::format_iso(T0),
            });
            if let Some(unit) = unit {
                item["unit"] = json!(unit);
            }
            item
        })
        .collect();
    let device = json!({
        "id": id(0xd0, 0),
        "integrationId": "solite",
        "sourceDeviceId": format!("0x00124b00123456{last:02x}"),
        "name": "Plug",
        "zoneId": null,
        "source": "solite",
        "status": "online",
        "powerSource": "mains",
        "lastSeen": solite_core::devices::format_iso(T0),
        "createdAt": solite_core::devices::format_iso(T0),
        "updatedAt": solite_core::devices::format_iso(T0),
        "data": items,
        "orders": [],
    });
    Devices::from_list(parse_list(&Json::Array(vec![device]).to_string()).unwrap())
}

/// A plug paired before this spec: its kWh `energy` is 12.34.
fn old_plug(last: u8) -> Devices {
    stored(
        last,
        &[
            ("state", "on_off_state", "boolean", json!(true), None),
            ("power", "power", "number", json!(120), Some("W")),
            ("energy", "energy", "number", json!(12.34), Some("kWh")),
            ("current", "current", "number", json!(0.5), Some("A")),
        ],
    )
}

/// The devices as they are after a stop and a start: written, read, loaded.
fn restarted(devices: &Devices) -> Devices {
    Devices::from_list(parse_list(&devices.to_json().unwrap()).unwrap())
}

fn data_id(devices: &Devices, last: u8, key: &str) -> String {
    data(devices, last, key).unwrap().id.to_string()
}

// ---- The counter and its delta (R1) ----

#[test]
fn a_counter_of_1_000_1_004_1_010_gives_0_4_6_wh_and_the_total_as_received() {
    let mut devices = plug(0x10);
    let mut wh = Vec::new();
    for (i, kwh) in [1.000, 1.004, 1.010].into_iter().enumerate() {
        apply(&mut devices, &counter(0x10, kwh), T0 + i as u64 * MINUTE);
        wh.push((
            value(&devices, 0x10, "energy"),
            value(&devices, 0x10, "energy_total"),
        ));
    }
    assert_eq!(wh, [(0.0, 1.0), (4.0, 1.004), (6.0, 1.01)]);
}

#[test]
fn the_deltas_over_a_simulated_hour_sum_to_the_counters_difference() {
    let mut devices = plug(0x11);
    let mut sum = 0.0;
    let mut counter_wh = 123_456u64;
    apply(&mut devices, &counter(0x11, counter_wh as f64 / 1000.0), T0);
    // 60 reports a minute apart, 1 to 37 Wh each.
    for minute in 1..=60u64 {
        counter_wh += 1 + (minute * 7) % 37;
        apply(
            &mut devices,
            &counter(0x11, counter_wh as f64 / 1000.0),
            T0 + minute * MINUTE,
        );
        sum += value(&devices, 0x11, "energy");
    }
    assert_eq!(sum, (counter_wh - 123_456) as f64, "no drift");
}

#[test]
fn the_first_report_ever_gives_0_wh_and_sets_the_baseline() {
    let mut devices = plug(0x12);
    assert_eq!(data(&devices, 0x12, "energy").unwrap().value, Json::Null);
    apply(&mut devices, &counter(0x12, 55.5), T0);
    assert_eq!(value(&devices, 0x12, "energy"), 0.0);
    assert_eq!(value(&devices, 0x12, "energy_total"), 55.5);
    apply(&mut devices, &counter(0x12, 55.52), T0 + MINUTE);
    assert_eq!(value(&devices, 0x12, "energy"), 20.0);
}

#[test]
fn a_counter_that_goes_back_gives_0_wh_a_warning_and_the_next_report_credits_from_it() {
    logging();
    let mut devices = plug(0x13);
    apply(&mut devices, &counter(0x13, 5.0), T0);
    assert!(warnings(0x13).is_empty());
    apply(&mut devices, &counter(0x13, 4.0), T0 + MINUTE);
    assert_eq!(value(&devices, 0x13, "energy"), 0.0);
    assert_eq!(
        value(&devices, 0x13, "energy_total"),
        4.0,
        "the baseline is set again"
    );
    assert_eq!(warnings(0x13).len(), 1, "{:?}", warnings(0x13));
    apply(&mut devices, &counter(0x13, 4.5), T0 + 2 * MINUTE);
    assert_eq!(value(&devices, 0x13, "energy"), 500.0);
    assert_eq!(warnings(0x13).len(), 1);
}

#[test]
fn a_jump_of_10_001_kwh_gives_0_wh_with_a_warning_and_one_of_10_000_is_credited() {
    logging();
    let mut devices = plug(0x14);
    apply(&mut devices, &counter(0x14, 1.0), T0);
    apply(&mut devices, &counter(0x14, 11.001), T0 + MINUTE);
    assert_eq!(value(&devices, 0x14, "energy"), 0.0);
    assert_eq!(warnings(0x14).len(), 1, "{:?}", warnings(0x14));
    // Exactly 10,000 Wh: credited, no new warning.
    apply(&mut devices, &counter(0x14, 21.001), T0 + 2 * MINUTE);
    assert_eq!(value(&devices, 0x14, "energy"), 10_000.0);
    assert_eq!(warnings(0x14).len(), 1);
}

#[test]
fn the_same_counter_twice_gives_0_wh_the_second_time_and_last_updated_moves() {
    let mut devices = plug(0x15);
    apply(&mut devices, &counter(0x15, 3.0), T0);
    apply(&mut devices, &counter(0x15, 3.02), T0 + MINUTE);
    assert_eq!(value(&devices, 0x15, "energy"), 20.0);
    apply(&mut devices, &counter(0x15, 3.02), T0 + 2 * MINUTE);
    assert_eq!(value(&devices, 0x15, "energy"), 0.0);
    for key in ["energy", "energy_total"] {
        assert_eq!(
            data(&devices, 0x15, key).unwrap().last_updated,
            Some(T0 + 2 * MINUTE),
            "{key}"
        );
    }
}

#[test]
fn both_data_go_to_the_callback_the_total_first_then_the_delta() {
    let mut devices = plug(0x16);
    apply(&mut devices, &counter(0x16, 2.0), T0);
    let told = apply(&mut devices, &counter(0x16, 2.007), T0 + MINUTE);
    assert_eq!(
        told,
        [
            ("energy_total".to_string(), json!(2.007)),
            ("energy".to_string(), json!(7)),
        ]
    );
}

#[test]
fn the_counter_and_its_delta_are_numbers_so_a_report_marks_measures_not_states() {
    let mut devices = plug(0x17);
    apply(&mut devices, &counter(0x17, 2.0), T0);
    devices.clear_changes();
    apply(&mut devices, &counter(0x17, 2.5), T0 + MINUTE);
    assert_eq!(devices.reading_changes(), (false, true));
    assert!(!devices.changes().0, "no definitions write for a counter");
}

// ---- The baseline across a restart ----

#[test]
fn a_restart_between_two_reports_credits_the_wh_between_them_once() {
    let mut devices = plug(0x20);
    apply(&mut devices, &counter(0x20, 12.34), T0);
    apply(&mut devices, &counter(0x20, 12.37), T0 + MINUTE);
    assert_eq!(value(&devices, 0x20, "energy"), 30.0);
    // The box stops; the meter goes on; the box starts and hears the counter at 12.50.
    let mut devices = restarted(&devices);
    assert_eq!(value(&devices, 0x20, "energy_total"), 12.37);
    apply(&mut devices, &counter(0x20, 12.50), T0 + 10 * MINUTE);
    assert_eq!(value(&devices, 0x20, "energy"), 130.0);
    // Credited once: the same counter again gives nothing more.
    apply(&mut devices, &counter(0x20, 12.50), T0 + 11 * MINUTE);
    assert_eq!(value(&devices, 0x20, "energy"), 0.0);
}

// ---- A device paired before (R2) ----

#[test]
fn a_stored_kwh_energy_becomes_wh_with_the_same_id_and_the_total_is_added() {
    let mut devices = old_plug(0x21);
    let id = data_id(&devices, 0x21, "energy");
    assert_eq!(
        data(&devices, 0x21, "energy").unwrap().unit.as_deref(),
        Some("kWh")
    );
    devices.clear_changes();
    apply(&mut devices, &counter(0x21, 12.35), T0 + MINUTE);
    let energy = data(&devices, 0x21, "energy").unwrap();
    assert_eq!(energy.id.to_string(), id, "the bindings stay valid");
    assert_eq!(
        (&*energy.category, energy.unit.as_deref()),
        ("energy", Some("Wh"))
    );
    assert_eq!(energy.value.as_f64(), Some(10.0));
    let total = data(&devices, 0x21, "energy_total").unwrap();
    assert_eq!(
        (&*total.category, total.unit.as_deref()),
        ("generic", Some("kWh"))
    );
    assert_eq!(total.value.as_f64(), Some(12.35));
    assert_eq!(
        keys(&devices, 0x21),
        ["state", "power", "energy", "energy_total", "current"]
    );
    assert!(devices.changes().0, "devices.json is marked changed");
    // Once: the next report converts nothing and marks no definitions.
    devices.clear_changes();
    apply(&mut devices, &counter(0x21, 12.36), T0 + 2 * MINUTE);
    assert!(
        !devices.changes().0,
        "no second conversion, no second write"
    );
    assert_eq!(item(&devices, 0x21).data.len(), 5);
    assert_eq!(value(&devices, 0x21, "energy"), 10.0);
}

#[test]
fn at_the_conversion_a_counter_5_wh_below_is_0_wh_without_a_warning_and_15_wh_below_with_one() {
    logging();
    let mut five = old_plug(0x22);
    apply(&mut five, &counter(0x22, 12.335), T0);
    assert_eq!(value(&five, 0x22, "energy"), 0.0);
    assert!(warnings(0x22).is_empty(), "{:?}", warnings(0x22));
    let mut fifteen = old_plug(0x23);
    apply(&mut fifteen, &counter(0x23, 12.325), T0);
    assert_eq!(value(&fifteen, 0x23, "energy"), 0.0);
    assert_eq!(warnings(0x23).len(), 1, "{:?}", warnings(0x23));
}

#[test]
fn the_grace_of_10_wh_is_for_the_conversion_report_only() {
    logging();
    let mut devices = old_plug(0x24);
    apply(&mut devices, &counter(0x24, 12.40), T0);
    assert_eq!(value(&devices, 0x24, "energy"), 60.0);
    // A later report 5 Wh below the baseline is a counter that went back.
    apply(&mut devices, &counter(0x24, 12.395), T0 + MINUTE);
    assert_eq!(value(&devices, 0x24, "energy"), 0.0);
    assert_eq!(warnings(0x24).len(), 1, "{:?}", warnings(0x24));
}

fn eight_data(last: u8) -> Devices {
    stored(
        last,
        &[
            ("state", "on_off_state", "boolean", json!(true), None),
            ("power", "power", "number", json!(120), Some("W")),
            ("energy", "energy", "number", json!(12.34), Some("kWh")),
            ("current", "current", "number", json!(0.5), Some("A")),
            (
                "temperature",
                "temperature",
                "number",
                json!(20),
                Some("°C"),
            ),
            ("humidity", "humidity", "number", json!(50), Some("%")),
            ("pressure", "pressure", "number", json!(1000), Some("hPa")),
            ("battery", "battery", "number", json!(90), Some("%")),
        ],
    )
}

#[test]
fn a_device_at_8_data_has_its_energy_turned_into_the_total_in_place_with_one_warning() {
    logging();
    let mut devices = eight_data(0x25);
    assert_eq!(item(&devices, 0x25).data.len(), MAX_DATA);
    let id = data_id(&devices, 0x25, "energy");
    apply(&mut devices, &counter(0x25, 12.35), T0);
    apply(&mut devices, &counter(0x25, 12.40), T0 + MINUTE);
    assert!(data(&devices, 0x25, "energy").is_none(), "no Wh energy");
    let total = data(&devices, 0x25, "energy_total").unwrap();
    assert_eq!(total.id.to_string(), id, "a binding follows the counter");
    assert_eq!(
        (&*total.category, total.unit.as_deref()),
        ("generic", Some("kWh"))
    );
    assert_eq!(total.value.as_f64(), Some(12.4));
    assert_eq!(item(&devices, 0x25).data.len(), MAX_DATA);
    assert_eq!(warnings(0x25).len(), 1, "{:?}", warnings(0x25));
}

#[test]
fn the_crash_between_the_two_files_loads_and_the_next_report_gives_a_delta_or_a_warning() {
    logging();
    // devices.json converted, device-values.json still the old kWh figure on the Wh `energy`.
    let crashed = |last: u8| {
        stored(
            last,
            &[
                ("state", "on_off_state", "boolean", json!(true), None),
                ("power", "power", "number", json!(120), Some("W")),
                ("energy", "energy", "number", json!(12.34), Some("Wh")),
                (
                    "energy_total",
                    "generic",
                    "number",
                    json!(12.35),
                    Some("kWh"),
                ),
                ("current", "current", "number", json!(0.5), Some("A")),
            ],
        )
    };
    let mut devices = crashed(0x26);
    assert_eq!(
        value(&devices, 0x26, "energy"),
        12.34,
        "the old figure, shown as Wh"
    );
    apply(&mut devices, &counter(0x26, 12.36), T0);
    assert_eq!(value(&devices, 0x26, "energy"), 10.0);
    // A baseline above the counter: 0 Wh and a warning.
    let mut above = crashed(0x27);
    apply(&mut above, &counter(0x27, 12.0), T0);
    assert_eq!(value(&above, 0x27, "energy"), 0.0);
    assert_eq!(warnings(0x27).len(), 1);
}

#[test]
fn a_bound_equipment_follows_the_converted_energy_in_wh() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    let id = |part: u8| format!("{part:02x}000000-0000-4000-8000-000000000000");
    let boiler = json!({
        "id": id(0xd1),
        "integrationId": "solite",
        "sourceDeviceId": "0x00124b00123456a1",
        "name": "Boiler",
        "zoneId": null,
        "source": "solite",
        "status": "online",
        "powerSource": "mains",
        "lastSeen": solite_core::devices::format_iso(T0),
        "createdAt": solite_core::devices::format_iso(T0),
        "updatedAt": solite_core::devices::format_iso(T0),
        "data": [
            { "id": id(0xa1), "deviceId": id(0xd1), "key": "state", "type": "boolean",
              "category": "on_off_state", "value": true,
              "lastUpdated": solite_core::devices::format_iso(T0) },
            { "id": id(0xa2), "deviceId": id(0xd1), "key": "power", "type": "number",
              "category": "power", "value": 100, "unit": "W",
              "lastUpdated": solite_core::devices::format_iso(T0) },
            { "id": id(0xa3), "deviceId": id(0xd1), "key": "energy", "type": "number",
              "category": "energy", "value": 12.34, "unit": "kWh",
              "lastUpdated": solite_core::devices::format_iso(T0) },
        ],
        "orders": [],
    });
    rig.add_devices(vec![boiler]);
    let equipment = rig.equipment("Boiler", "water_heater", &zone, &[&id(0xd1)]);
    let binding_of = |rig: &mut Rig| {
        let body = rig.get(&format!("/api/v1/equipments/{equipment}")).1;
        body["dataBindings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["alias"] == "energy")
            .map(|b| b["deviceDataId"].as_str().unwrap().to_string())
    };
    let before = binding_of(&mut rig).expect("the water heater binds its energy");
    assert_eq!(before, id(0xa3));
    let event = MeasureEvent {
        sender: Sender::Eui64([0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, 0xA1]),
        endpoint: 1,
        measures: vec![measure("energy_total", 12.35, "kWh")],
    };
    rig.measure(&event);
    assert_eq!(
        binding_of(&mut rig),
        Some(before.clone()),
        "the same data id"
    );
    let body = rig.get(&format!("/api/v1/equipments/{equipment}")).1;
    let binding = body["dataBindings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["alias"] == "energy")
        .unwrap()
        .clone();
    assert_eq!(binding["unit"], "Wh", "{binding}");
    assert_eq!(binding["value"], 10, "{binding}");
}

// ---- Voltage and power factor (R3) ----

#[test]
fn a_valid_voltage_and_power_factor_add_their_data_in_the_catalogs_order() {
    let mut devices = plug(0x30);
    assert_eq!(
        keys(&devices, 0x30),
        ["state", "power", "energy", "energy_total", "current"]
    );
    let both = event(
        0x30,
        vec![
            measure("mains_voltage", 230.4, "V"),
            measure("power_factor", 0.98, ""),
        ],
    );
    apply(&mut devices, &both, T0 + MINUTE);
    assert_eq!(
        keys(&devices, 0x30),
        [
            "state",
            "voltage",
            "power",
            "energy",
            "energy_total",
            "current",
            "power_factor"
        ]
    );
    let voltage = data(&devices, 0x30, "voltage").unwrap();
    assert_eq!(
        (&*voltage.category, voltage.unit.as_deref()),
        ("voltage", Some("V"))
    );
    assert_eq!(voltage.value.as_f64(), Some(230.4));
    let factor = data(&devices, 0x30, "power_factor").unwrap();
    assert_eq!(
        (&*factor.category, factor.unit.as_deref()),
        ("generic", None)
    );
    assert_eq!(factor.value.as_f64(), Some(0.98));
    assert!(devices.changes().0, "the new data are a definitions change");
    assert!(item(&devices, 0x30).data.len() <= MAX_DATA, "7 data");
}

#[test]
fn a_plug_that_never_reports_them_or_reports_only_invalid_ones_has_no_such_data() {
    // An invalid reading (0xFFFF, 0x80) is no measure: the radio gives none, so the event is
    // only the counter.
    let mut devices = plug(0x31);
    apply(&mut devices, &counter(0x31, 1.0), T0);
    assert!(data(&devices, 0x31, "voltage").is_none());
    assert!(data(&devices, 0x31, "power_factor").is_none());
}

#[test]
fn a_battery_voltage_device_gets_one_voltage_the_mains_one_and_ignores_the_battery_after() {
    let mut devices = Devices::new();
    let mut random = random_from(0);
    let e = eui(0x32);
    devices
        .identified(e, Some("TEST"), Some("PLG01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(e, &[0x0001, 0x0B04, 0x0702], T0, &mut random)
        .unwrap();
    let battery = Measure {
        kind: "voltage",
        value: Value::Number(3.0),
        unit: "V",
        device_value: Some(3000.0),
    };
    apply(&mut devices, &event(0x32, vec![battery]), T0 + MINUTE);
    assert_eq!(
        data(&devices, 0x32, "voltage").unwrap().unit.as_deref(),
        Some("mV")
    );
    assert_eq!(value(&devices, 0x32, "voltage"), 3000.0);
    devices.clear_changes();
    apply(
        &mut devices,
        &event(0x32, vec![measure("mains_voltage", 229.5, "V")]),
        T0 + 2 * MINUTE,
    );
    let voltages: Vec<_> = item(&devices, 0x32)
        .data
        .iter()
        .filter(|d| d.key == "voltage")
        .collect();
    assert_eq!(voltages.len(), 1, "one `voltage`");
    assert_eq!(voltages[0].unit.as_deref(), Some("V"));
    assert_eq!(voltages[0].value.as_f64(), Some(229.5));
    assert!(devices.changes().0, "definitions changed");
    // A second mains reading is only a value: no definitions change.
    devices.clear_changes();
    apply(
        &mut devices,
        &event(0x32, vec![measure("mains_voltage", 230.0, "V")]),
        T0 + 3 * MINUTE,
    );
    assert!(!devices.changes().0, "changed once, not twice");
    // A later battery reading is ignored.
    apply(&mut devices, &event(0x32, vec![battery]), T0 + 4 * MINUTE);
    assert_eq!(value(&devices, 0x32, "voltage"), 230.0);
}

#[test]
fn a_mains_device_whose_battery_cluster_is_set_up_later_has_one_voltage_in_volts() {
    let mut devices = plug(0x33);
    apply(
        &mut devices,
        &event(0x33, vec![measure("mains_voltage", 230.4, "V")]),
        T0 + MINUTE,
    );
    let mut random = random_from(100);
    devices
        .reporting_configured(eui(0x33), &[0x0001], T0 + 2 * MINUTE, &mut random)
        .unwrap();
    let voltages: Vec<_> = item(&devices, 0x33)
        .data
        .iter()
        .filter(|d| d.key == "voltage")
        .collect();
    assert_eq!(voltages.len(), 1);
    assert_eq!(voltages[0].unit.as_deref(), Some("V"));
    assert_eq!(voltages[0].value.as_f64(), Some(230.4));
    assert!(
        data(&devices, 0x33, "battery").is_some(),
        "the battery is added"
    );
}

#[test]
fn a_device_at_8_data_gets_neither_voltage_nor_power_factor_and_one_warning_each() {
    logging();
    let mut devices = stored(
        0x34,
        &[
            ("state", "on_off_state", "boolean", json!(true), None),
            ("power", "power", "number", json!(120), Some("W")),
            ("energy", "energy", "number", json!(1), Some("Wh")),
            ("energy_total", "generic", "number", json!(1), Some("kWh")),
            ("current", "current", "number", json!(0.5), Some("A")),
            (
                "temperature",
                "temperature",
                "number",
                json!(20),
                Some("°C"),
            ),
            ("humidity", "humidity", "number", json!(50), Some("%")),
            ("pressure", "pressure", "number", json!(1000), Some("hPa")),
        ],
    );
    for i in 0..2 {
        let both = event(
            0x34,
            vec![
                measure("mains_voltage", 230.4, "V"),
                measure("power_factor", 0.98, ""),
            ],
        );
        apply(&mut devices, &both, T0 + i * MINUTE);
    }
    assert!(data(&devices, 0x34, "voltage").is_none());
    assert!(data(&devices, 0x34, "power_factor").is_none());
    let said = warnings(0x34);
    let count = |key: &str| said.iter().filter(|l| l.contains(key)).count();
    assert_eq!(
        (count("voltage"), count("power_factor")),
        (1, 1),
        "{said:?}"
    );
}

// ---- The catalog (R3) ----

#[test]
fn a_metering_relay_with_everything_has_7_data_inside_the_bound() {
    let mut devices = plug(0x40);
    let both = event(
        0x40,
        vec![
            measure("mains_voltage", 230.4, "V"),
            measure("power_factor", 0.98, ""),
        ],
    );
    apply(&mut devices, &both, T0);
    assert_eq!(item(&devices, 0x40).data.len(), 7);
    assert!(item(&devices, 0x40).data.len() <= MAX_DATA);
}

#[test]
fn the_pairing_of_both_electrical_clusters_gives_the_keys_and_units_of_the_table() {
    let units = |cluster| {
        data_for_cluster(cluster)
            .iter()
            .map(|d| (d.key, d.unit))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        units(0x0702),
        [
            ("power", Some("W")),
            ("energy_total", Some("kWh")),
            ("energy", Some("Wh"))
        ]
    );
    assert_eq!(
        units(0x0B04),
        [("power", Some("W")), ("current", Some("A"))]
    );
}

// ---- The API ----

#[test]
fn the_devices_route_shows_energy_in_wh_the_total_in_kwh_the_voltage_and_the_power_factor() {
    let mut rig = Rig::new();
    let e = eui(0x50);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("PLG01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0006, 0x0702, 0x0B04], rig.now, &mut *rig.random)
        .unwrap();
    for event in [
        event(0x50, vec![measure("energy_total", 12.34, "kWh")]),
        event(
            0x50,
            vec![
                measure("energy_total", 12.36, "kWh"),
                measure("mains_voltage", 230.4, "V"),
                measure("power_factor", 0.98, ""),
            ],
        ),
    ] {
        rig.measure(&event);
    }
    let (status, body) = rig.get("/api/v1/devices");
    assert_eq!(status, 200, "{body}");
    let data: Vec<(String, String, Json, Option<String>)> = body[0]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["key"].as_str().unwrap().to_string(),
                d["category"].as_str().unwrap().to_string(),
                d["value"].clone(),
                d["unit"].as_str().map(str::to_string),
            )
        })
        .collect();
    let find = |key: &str| {
        data.iter()
            .find(|d| d.0 == key)
            .unwrap_or_else(|| panic!("{key}"))
    };
    assert_eq!(
        find("energy"),
        &(
            "energy".into(),
            "energy".into(),
            json!(20),
            Some("Wh".into())
        )
    );
    assert_eq!(
        find("energy_total"),
        &(
            "energy_total".into(),
            "generic".into(),
            json!(12.36),
            Some("kWh".into())
        )
    );
    assert_eq!(
        find("voltage"),
        &(
            "voltage".into(),
            "voltage".into(),
            json!(230.4),
            Some("V".into())
        )
    );
    assert_eq!(
        find("power_factor"),
        &("power_factor".into(), "generic".into(), json!(0.98), None)
    );
}

#[test]
fn a_device_paired_with_one_data_slot_left_for_the_meter_keeps_the_counter() {
    // State, brightness, colour temperature, colour, position, power, current: 7 data before the
    // Metering cluster, which then has room for one: the counter, not its delta (review of 090).
    let mut devices = Devices::new();
    let mut random = random_from(0);
    let e = eui(0x31);
    devices.announced(e, 0x8C, T0);
    devices
        .identified(e, Some("TEST"), Some("PLG07"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(
            e,
            &[0x0006, 0x0008, 0x0300, 0x0102, 0x0B04, 0x0702],
            T0,
            &mut random,
        )
        .unwrap();
    let k = keys(&devices, 0x31);
    assert_eq!(k.len(), 8, "{k:?}");
    assert!(k.contains(&"energy_total".to_string()), "{k:?}");
    assert!(!k.contains(&"energy".to_string()), "{k:?}");
    apply(&mut devices, &counter(0x31, 1.0), T0 + 1);
    assert_eq!(value(&devices, 0x31, "energy_total"), 1.0);
}
