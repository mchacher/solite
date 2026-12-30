//! The saves of spec 025: a burst of definition changes written once after the delay, the hold and
//! the flush of the serial console, the write counter. The clock is the `now` given to `tick`; the
//! storage is in memory and counts its writes per file.

mod mem_storage;
mod support;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mem_storage::MemStorage;
use serde_json::json;
use solite_core::devices::{MEASURE_WRITE_INTERVAL_MS, STATE_WRITE_INTERVAL_MS, format_iso, lock};
use solite_core::engine::{
    DEFINITION_DELAY_MS, DEVICE_VALUES_FILE, DEVICES_FILE, Damaged, EQUIPMENTS_FILE, MODES_FILE,
    RECIPE_STATE_FILE, RECIPES_FILE, RETRY_MS, SETTINGS_FILE, SaveControl, Saver, WriteCounter,
    ZONES_FILE, flash_line, flushed_line, load_home, load_home_as,
};
use solite_core::home::Home;
use solite_core::radio::measures::{Measure, Value};
use solite_core::radio::{MeasureEvent, Sender};
use support::{Garage, HOUR, MINUTE, PIR, RELAY, Rig, T0, eui, motion, state, temperature};

/// A start a little after the rig's time, so `T0` is the saver's own start.
const T: u64 = T0 + 1_000;

/// The garage (a zone, a motion sensor, a relay, two equipments), a sensor and a recipe instance,
/// with everything written once: from here a test sees only its own changes.
struct Bench {
    rig: Rig,
    garage: Garage,
    sensor: String,
    home: Mutex<Home>,
    storage: MemStorage,
}

impl Bench {
    fn new() -> Bench {
        let mut rig = Rig::new();
        let garage = rig.garage();
        let sensor = rig.sensor(1);
        rig.measure(&temperature(1, 19.0));
        rig.garage_instance(&garage, json!({}));
        let home = Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0)));
        let storage = MemStorage::default();
        Saver::new(&storage, T0).tick(&home, T0, true).unwrap();
        storage.per_file.borrow_mut().clear();
        storage.attempts.set(0);
        Bench {
            rig,
            garage,
            sensor,
            home,
            storage,
        }
    }

    /// Runs a request of the API on the home in the mutex.
    fn with_rig<R>(&mut self, at: u64, body: impl FnOnce(&mut Rig) -> R) -> R {
        std::mem::swap(&mut self.rig.home, &mut *lock(&self.home));
        self.rig.now = at;
        let result = body(&mut self.rig);
        std::mem::swap(&mut self.rig.home, &mut *lock(&self.home));
        result
    }

    fn rename_light(&mut self, at: u64, name: &str) {
        let path = format!("/api/v1/equipments/{}", self.garage.light);
        let (status, body) = self.with_rig(at, |rig| rig.put(&path, json!({ "name": name })));
        assert_eq!(status, 200, "{body}");
    }

    fn rename_zone(&mut self, at: u64, name: &str) {
        let path = format!("/api/v1/zones/{}", self.garage.zone);
        let (status, body) = self.with_rig(at, |rig| rig.put(&path, json!({ "name": name })));
        assert_eq!(status, 200, "{body}");
    }

    fn rename_device(&mut self, at: u64, name: &str) {
        let path = format!("/api/v1/devices/{}", self.sensor);
        let (status, body) = self.with_rig(at, |rig| rig.put(&path, json!({ "name": name })));
        assert_eq!(status, 200, "{body}");
    }

    fn disable_recipe(&mut self, at: u64) {
        let (_, list) = self.with_rig(at, |rig| rig.get("/api/v1/recipe-instances"));
        let id = list[0]["id"].as_str().unwrap().to_string();
        let path = format!("/api/v1/recipe-instances/{id}/disable");
        let (status, body) = self.with_rig(at, |rig| rig.post(&path, json!({})));
        assert_eq!(status, 200, "{body}");
    }

    /// Changes the four files.
    fn change_everything(&mut self, at: u64) {
        self.rename_zone(at, "Garage 2");
        self.rename_light(at, "Light 2");
        self.rename_device(at, "Sensor 2");
        self.disable_recipe(at);
    }

    fn equipments(&self) -> usize {
        self.storage.writes(EQUIPMENTS_FILE)
    }
}

fn delayed(storage: &MemStorage) -> Saver<&MemStorage> {
    Saver::new(storage, T0).with_definition_delay(DEFINITION_DELAY_MS)
}

fn control() -> &'static SaveControl {
    Box::leak(Box::new(SaveControl::new()))
}

// ---- The delay (R3) ----

#[test]
fn a_burst_of_33_changes_within_2_s_is_one_write() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    for i in 0..33u64 {
        let at = T + i * 50;
        bench.rename_light(at, &format!("Light {i}"));
        saver.tick(&bench.home, at, false).unwrap();
    }
    saver.tick(&bench.home, T + 1_999, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 0, "nothing before 2 s");
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 1);
    assert!(storage.text(EQUIPMENTS_FILE).unwrap().contains("Light 32"));
    assert_eq!(
        storage.attempts.get(),
        1,
        "the other files had nothing to write"
    );
}

#[test]
fn a_change_after_the_write_is_a_new_write_after_the_delay() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.rename_light(T, "First");
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 1);
    bench.rename_light(T + 4_000, "Second");
    saver.tick(&bench.home, T + 4_000, false).unwrap();
    saver.tick(&bench.home, T + 5_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 1, "waits");
    saver.tick(&bench.home, T + 6_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 2);
    assert!(storage.text(EQUIPMENTS_FILE).unwrap().contains("Second"));
}

#[test]
fn a_stream_of_changes_is_still_written_every_2_s() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    for k in 0..=10u64 {
        let at = T + k * 500;
        bench.rename_light(at, &format!("Light {k}"));
        saver.tick(&bench.home, at, false).unwrap();
    }
    let writes = storage.writes(EQUIPMENTS_FILE);
    assert!((2..=3).contains(&writes), "{writes} writes in 5 s");
}

#[test]
fn a_stop_during_the_wait_writes_at_once() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.rename_light(T, "Stopped");
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + 500, true).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 1);
    assert!(storage.text(EQUIPMENTS_FILE).unwrap().contains("Stopped"));
}

#[test]
fn a_failed_write_after_the_delay_is_retried_after_retry_ms_not_sooner() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let shown = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&shown);
    let mut saver =
        delayed(&storage).with_sink(move |message| lock(&sink).push(message.to_string()));
    bench.rename_light(T, "Retried");
    saver.tick(&bench.home, T, false).unwrap();
    storage.fail_writes.set(true);
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert!(
        lock(&shown)[0].starts_with("equipments: "),
        "{:?}",
        lock(&shown)
    );
    storage.fail_writes.set(false);
    for at in [T + 4_000, T + 30_000, T + 2_000 + RETRY_MS - 1] {
        saver.tick(&bench.home, at, false).unwrap();
    }
    assert_eq!(
        storage.writes(EQUIPMENTS_FILE),
        1,
        "not tried again before the retry"
    );
    saver
        .tick(&bench.home, T + 2_000 + RETRY_MS, false)
        .unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 2);
    assert!(storage.text(EQUIPMENTS_FILE).unwrap().contains("Retried"));
}

#[test]
fn the_clock_going_back_restarts_the_wait_from_the_new_time() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.rename_light(T + HOUR, "Back");
    saver.tick(&bench.home, T + HOUR, false).unwrap();
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + 1_000, false).unwrap();
    assert_eq!(bench.equipments(), 0);
    assert_eq!(
        storage.writes(EQUIPMENTS_FILE),
        0,
        "waits 2 s from the new time"
    );
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 1, "not an hour later");
}

#[test]
fn values_alone_are_written_at_their_interval_without_the_delay() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.with_rig(T, |rig| rig.measure(&temperature(1, 21.5)));
    assert_eq!(lock(&bench.home).devices.changes(), (false, true));
    saver.tick(&bench.home, T, false).unwrap();
    assert_eq!(
        storage.writes(DEVICE_VALUES_FILE),
        0,
        "values wait for their interval"
    );
    saver
        .tick(&bench.home, T0 + MEASURE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(
        storage.writes(DEVICE_VALUES_FILE),
        1,
        "at the interval, at once"
    );
    assert_eq!(
        storage.writes(DEVICES_FILE),
        0,
        "readings alone never rewrite devices.json"
    );
    assert_eq!(lock(&bench.home).devices.changes(), (false, false));
}

#[test]
fn a_device_renamed_is_written_after_the_delay() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.rename_device(T, "Renamed sensor");
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + 1_000, false).unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 0);
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 1);
    assert!(
        storage
            .text(DEVICES_FILE)
            .unwrap()
            .contains("Renamed sensor")
    );
}

#[test]
fn without_a_delay_or_with_0_a_change_is_written_at_the_next_tick() {
    for delay in [None, Some(0)] {
        let mut bench = Bench::new();
        let storage = std::mem::take(&mut bench.storage);
        let mut saver = Saver::new(&storage, T0);
        if let Some(delay) = delay {
            saver = saver.with_definition_delay(delay);
        }
        bench.rename_light(T, "At once");
        saver.tick(&bench.home, T, false).unwrap();
        assert_eq!(storage.writes(EQUIPMENTS_FILE), 1, "{delay:?}");
    }
}

#[test]
fn the_wait_starts_when_the_clock_gate_opens() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let open = Arc::new(AtomicBool::new(false));
    let gate = Arc::clone(&open);
    let mut saver = delayed(&storage).with_gate(move || gate.load(Ordering::SeqCst));
    bench.rename_light(T, "Gated");
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + 5_000, false).unwrap();
    open.store(true, Ordering::SeqCst);
    saver.tick(&bench.home, T + 5_000, false).unwrap();
    saver.tick(&bench.home, T + 6_000, false).unwrap();
    assert_eq!(
        storage.writes(EQUIPMENTS_FILE),
        0,
        "2 s from the gate's opening"
    );
    saver.tick(&bench.home, T + 7_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 1);
}

// ---- The hold and the flush (R1) ----

#[test]
fn while_held_nothing_is_written_and_every_file_stays_due() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let mut saver = delayed(&storage).with_control(control);
    control.hold();
    bench.change_everything(T);
    for minute in 0..=20 {
        bench.with_rig(T + minute * MINUTE, |rig| {
            rig.measure(&temperature(1, 20.0 + minute as f64 / 10.0));
        });
        saver.tick(&bench.home, T + minute * MINUTE, false).unwrap();
    }
    assert_eq!(storage.attempts.get(), 0, "nothing written while held");
    let home = lock(&bench.home);
    assert_eq!(home.changes(), (true, true));
    assert!(home.recipes_changed());
    assert!(home.devices.changes().0);
}

#[test]
fn a_flush_writes_each_changed_file_once_and_ends_the_hold() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let mut saver = delayed(&storage).with_control(control);
    control.hold();
    bench.change_everything(T);
    saver.tick(&bench.home, T, false).unwrap();
    control.ask_flush();
    saver.tick(&bench.home, T + 100, false).unwrap();
    for name in [DEVICES_FILE, ZONES_FILE, EQUIPMENTS_FILE, RECIPES_FILE] {
        assert_eq!(storage.writes(name), 1, "{name}");
    }
    assert!(!control.is_held(), "the hold ended");
    assert_eq!(flushed_line(4), "saves: flushed, 4 files written");
    // Then the normal rule: a new change waits for the delay.
    bench.rename_light(T + 1_000, "After");
    saver.tick(&bench.home, T + 1_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 1);
    saver.tick(&bench.home, T + 3_000, false).unwrap();
    assert_eq!(storage.writes(EQUIPMENTS_FILE), 2);
}

#[test]
fn a_flush_writes_the_settings_among_the_changed_files() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let mut saver = delayed(&storage).with_control(control);
    control.hold();
    let (status, body) = bench.with_rig(T, |rig| {
        rig.put("/api/v1/settings", json!({"home.name": "Annexe"}))
    });
    assert_eq!(status, 200, "{body}");
    bench.rename_zone(T, "Garage 2");
    saver.tick(&bench.home, T + 5_000, false).unwrap();
    assert_eq!(storage.attempts.get(), 0, "held");
    control.ask_flush();
    saver.tick(&bench.home, T + 5_100, false).unwrap();
    assert_eq!(storage.writes(SETTINGS_FILE), 1);
    assert_eq!(storage.writes(ZONES_FILE), 1);
    assert_eq!(storage.attempts.get(), 2, "the two files the flush counts");
    assert_eq!(
        storage.text(SETTINGS_FILE).unwrap(),
        r#"{"home.name":"Annexe"}"#
    );
    assert!(!control.is_held());
}

#[test]
fn a_flush_with_nothing_unsaved_writes_nothing_and_ends_the_hold() {
    let bench = Bench::new();
    let control = control();
    let mut saver = delayed(&bench.storage).with_control(control);
    control.hold();
    control.ask_flush();
    saver.tick(&bench.home, T, false).unwrap();
    assert_eq!(bench.storage.attempts.get(), 0);
    assert!(!control.is_held());
}

#[test]
fn a_flush_asked_while_the_clock_gate_is_closed_waits_for_it() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let open = Arc::new(AtomicBool::new(false));
    let gate = Arc::clone(&open);
    let mut saver = delayed(&storage)
        .with_gate(move || gate.load(Ordering::SeqCst))
        .with_control(control);
    control.hold();
    bench.rename_zone(T, "Gated zone");
    control.ask_flush();
    saver.tick(&bench.home, T, false).unwrap();
    assert_eq!(storage.attempts.get(), 0, "no 1970 date: the flush waits");
    assert!(control.is_held());
    open.store(true, Ordering::SeqCst);
    saver.tick(&bench.home, T + 100, false).unwrap();
    assert_eq!(storage.writes(ZONES_FILE), 1);
    assert!(!control.is_held());
}

#[test]
fn a_stop_while_held_writes_the_files() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let mut saver = delayed(&storage).with_control(control);
    control.hold();
    bench.change_everything(T);
    saver.tick(&bench.home, T + 100, true).unwrap();
    assert_eq!(storage.attempts.get(), 4);
}

#[test]
fn a_flush_whose_zones_write_fails_writes_the_others_and_retries_the_zones_later() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let shown = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&shown);
    let mut saver = delayed(&storage)
        .with_control(control)
        .with_sink(move |message| lock(&sink).push(message.to_string()));
    control.hold();
    bench.change_everything(T);
    *storage.fail_file.borrow_mut() = Some(ZONES_FILE.to_string());
    control.ask_flush();
    saver.tick(&bench.home, T, false).unwrap();
    assert!(lock(&shown)[0].starts_with("zones: "), "{:?}", lock(&shown));
    let written: Vec<_> = [DEVICES_FILE, EQUIPMENTS_FILE, RECIPES_FILE]
        .into_iter()
        .filter(|name| storage.text(name).is_some())
        .collect();
    assert_eq!(written.len(), 3, "the three others written: {written:?}");
    assert!(!control.is_held());
    *storage.fail_file.borrow_mut() = None;
    saver.tick(&bench.home, T + 10_000, false).unwrap();
    assert_eq!(storage.writes(ZONES_FILE), 1, "not before the retry");
    saver.tick(&bench.home, T + RETRY_MS, false).unwrap();
    assert_eq!(storage.writes(ZONES_FILE), 2);
    assert!(storage.text(ZONES_FILE).unwrap().contains("Garage 2"));
}

#[test]
fn holding_twice_is_one_hold_and_a_second_flush_writes_only_what_changed_since() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let mut saver = delayed(&storage).with_control(control);
    control.hold();
    control.hold();
    bench.change_everything(T);
    control.ask_flush();
    saver.tick(&bench.home, T, false).unwrap();
    assert_eq!(storage.attempts.get(), 4);
    control.hold();
    bench.rename_zone(T + 1_000, "Garage 3");
    control.ask_flush();
    saver.tick(&bench.home, T + 1_000, false).unwrap();
    assert_eq!(storage.attempts.get(), 5, "the zones only");
    assert_eq!(storage.writes(ZONES_FILE), 2);
}

// ---- The write counter (R2) ----

#[test]
fn the_write_counter_counts_and_stops_at_its_maximum() {
    let counter = WriteCounter::new();
    assert_eq!(
        (counter.record(), counter.record(), counter.record()),
        (1, 2, 3)
    );
    assert_eq!(counter.count(), 3);
    assert_eq!(flash_line(3), "flash: 3 writes since boot");
    let full = WriteCounter::starting_at(u32::MAX - 1);
    assert_eq!(full.record(), u32::MAX);
    assert_eq!(full.record(), u32::MAX, "never wraps");
    assert_eq!(full.count(), u32::MAX);
}

#[test]
fn the_values_interval_starts_again_when_the_clock_gate_opens() {
    // The box's saver starts in 1970: when the clock is set, the values are not due at once.
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let open = Arc::new(AtomicBool::new(false));
    let gate = Arc::clone(&open);
    let mut saver = Saver::new(&storage, 0).with_gate(move || gate.load(Ordering::SeqCst));
    saver.tick(&bench.home, 1_000, false).unwrap();
    open.store(true, Ordering::SeqCst);
    bench.with_rig(T, |rig| rig.measure(&temperature(1, 22.5)));
    assert_eq!(lock(&bench.home).devices.changes(), (false, true));
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + MINUTE, false).unwrap();
    assert_eq!(
        storage.writes(DEVICE_VALUES_FILE),
        0,
        "not at the clock's jump"
    );
    saver
        .tick(&bench.home, T + MEASURE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(
        storage.writes(DEVICE_VALUES_FILE),
        1,
        "60 minutes after the gate opened"
    );
}

// ---- The readings' file (spec 082) ----

impl Bench {
    /// A temperature of the sensor at `at`: the readings are unsaved.
    fn read(&mut self, at: u64, value: f64) {
        self.with_rig(at, |rig| rig.measure(&temperature(1, value)));
    }

    /// The readings' file, as JSON.
    fn values(storage: &MemStorage) -> serde_json::Value {
        serde_json::from_str(&storage.text(DEVICE_VALUES_FILE).expect("the values file")).unwrap()
    }
}

#[test]
fn readings_alone_at_a_stop_write_the_values_file_and_not_devices_json() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.read(T, 21.5);
    saver.tick(&bench.home, T + 1_000, true).unwrap();
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 1);
    assert_eq!(storage.writes(DEVICES_FILE), 0);
    let file = Bench::values(&storage);
    assert_eq!(file["version"], 1);
    let sensor = file["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == bench.sensor.as_str())
        .unwrap();
    let data = sensor["data"].as_array().unwrap();
    let temperature = data.iter().find(|d| d[0] == "temperature").unwrap();
    assert_eq!(temperature[1], json!(21.5));
}

#[test]
fn a_definition_change_writes_devices_json_once_with_the_readings_and_restarts_the_interval() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.rename_device(T, "Renamed sensor");
    bench.read(T, 23.0);
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 1);
    assert_eq!(
        storage.writes(DEVICE_VALUES_FILE),
        0,
        "no values write at the same turn: devices.json carries the readings"
    );
    let devices = storage.text(DEVICES_FILE).unwrap();
    assert!(devices.contains("Renamed sensor") && devices.contains("23"));
    assert_eq!(lock(&bench.home).devices.changes(), (false, false));
    // The 60 minutes start again from the write of devices.json.
    bench.read(T + 3_000, 24.0);
    saver
        .tick(&bench.home, T0 + MEASURE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 0, "not 60 minutes yet");
    saver
        .tick(&bench.home, T + 2_000 + MEASURE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 1);
    assert_eq!(storage.writes(DEVICES_FILE), 1);
}

#[test]
fn definition_and_readings_unsaved_at_a_stop_write_devices_json_only() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.rename_device(T, "Renamed sensor");
    bench.read(T, 22.0);
    saver.tick(&bench.home, T + 100, true).unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 1);
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 0, "same readings");
}

#[test]
fn nothing_unsaved_at_a_stop_writes_nothing() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    saver.tick(&bench.home, T, true).unwrap();
    assert_eq!(storage.attempts.get(), 0);
}

#[test]
fn a_failed_devices_json_write_is_retried_after_retry_ms_as_a_devices_write() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let shown = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&shown);
    let mut saver =
        delayed(&storage).with_sink(move |message| lock(&sink).push(message.to_string()));
    bench.rename_device(T, "Retried sensor");
    saver.tick(&bench.home, T, false).unwrap();
    *storage.fail_file.borrow_mut() = Some(DEVICES_FILE.to_string());
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert!(
        lock(&shown)[0].starts_with("devices: "),
        "{:?}",
        lock(&shown)
    );
    assert_eq!(
        lock(&bench.home).devices.changes(),
        (true, false),
        "the definition is unsaved again"
    );
    *storage.fail_file.borrow_mut() = None;
    for at in [T + 4_000, T + 30_000, T + 2_000 + RETRY_MS - 1] {
        saver.tick(&bench.home, at, false).unwrap();
    }
    assert_eq!(storage.writes(DEVICES_FILE), 1, "not before the retry");
    saver
        .tick(&bench.home, T + 2_000 + RETRY_MS, false)
        .unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 2);
    assert!(
        storage
            .text(DEVICES_FILE)
            .unwrap()
            .contains("Retried sensor")
    );
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 0);
}

#[test]
fn a_failed_values_write_is_retried_after_retry_ms_as_a_values_write() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let shown = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&shown);
    let mut saver =
        delayed(&storage).with_sink(move |message| lock(&sink).push(message.to_string()));
    bench.read(T, 25.5);
    let due = T0 + MEASURE_WRITE_INTERVAL_MS;
    *storage.fail_file.borrow_mut() = Some(DEVICE_VALUES_FILE.to_string());
    saver.tick(&bench.home, due, false).unwrap();
    assert!(
        lock(&shown)[0].starts_with("device-values: "),
        "{:?}",
        lock(&shown)
    );
    assert_eq!(
        lock(&bench.home).devices.reading_changes(),
        (false, true),
        "the measures are back, no state"
    );
    *storage.fail_file.borrow_mut() = None;
    for at in [due + 1_000, due + RETRY_MS - 1] {
        saver.tick(&bench.home, at, false).unwrap();
    }
    assert_eq!(
        storage.writes(DEVICE_VALUES_FILE),
        1,
        "not before the retry"
    );
    saver.tick(&bench.home, due + RETRY_MS, false).unwrap();
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 2);
    assert!(storage.text(DEVICE_VALUES_FILE).unwrap().contains("25.5"));
    assert_eq!(storage.writes(DEVICES_FILE), 0, "never as a devices write");
}

#[test]
fn a_lasting_failure_of_a_device_file_doubles_its_retry_up_to_the_interval_and_a_success_resets_it()
{
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage).with_sink(|_| {});
    bench.read(T, 25.5);
    let mut at = T0 + MEASURE_WRITE_INTERVAL_MS;
    *storage.fail_file.borrow_mut() = Some(DEVICE_VALUES_FILE.to_string());
    saver.tick(&bench.home, at, false).unwrap();
    // Each wait doubles: 1, 2, 4, 8 minutes, then 10 (the interval) and stays there.
    let mut wait = RETRY_MS;
    let mut tries = 1;
    for expected in [2, 4, 8, 10, 10] {
        saver.tick(&bench.home, at + wait - 1, false).unwrap();
        assert_eq!(storage.attempts.get(), tries, "not before {wait} ms");
        at += wait;
        saver.tick(&bench.home, at, false).unwrap();
        tries += 1;
        assert_eq!(storage.attempts.get(), tries);
        wait = (expected * RETRY_MS).min(STATE_WRITE_INTERVAL_MS);
    }
    *storage.fail_file.borrow_mut() = None;
    at += wait;
    saver.tick(&bench.home, at, false).unwrap();
    assert!(
        storage.text(DEVICE_VALUES_FILE).unwrap().contains("25.5"),
        "a success"
    );
    // Reset: the next failure waits RETRY_MS again.
    bench.read(at, 26.5);
    *storage.fail_file.borrow_mut() = Some(DEVICE_VALUES_FILE.to_string());
    at += MEASURE_WRITE_INTERVAL_MS;
    saver.tick(&bench.home, at, false).unwrap();
    *storage.fail_file.borrow_mut() = None;
    saver.tick(&bench.home, at + RETRY_MS - 1, false).unwrap();
    assert!(!storage.text(DEVICE_VALUES_FILE).unwrap().contains("26.5"));
    saver.tick(&bench.home, at + RETRY_MS, false).unwrap();
    assert!(storage.text(DEVICE_VALUES_FILE).unwrap().contains("26.5"));
}

#[test]
fn an_export_streaming_when_the_values_file_is_due_skips_it_and_it_is_written_after() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.read(T, 26.5);
    let due = T0 + MEASURE_WRITE_INTERVAL_MS;
    let ticket = lock(&bench.home).backup_begin(false).unwrap();
    assert!(ticket.hold_for_export());
    saver.tick(&bench.home, due, false).unwrap();
    assert_eq!(
        storage.attempts.get(),
        0,
        "skipped while the export streams"
    );
    drop(ticket);
    saver.tick(&bench.home, due + 1_000, false).unwrap();
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 1);
}

#[test]
fn the_devices_only_saver_writes_both_device_files_and_nothing_else() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = Saver::devices_only(&storage, T0);
    bench.rename_zone(T, "Garage 2");
    bench.rename_device(T, "Renamed sensor");
    saver.tick(&bench.home, T, false).unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 1);
    bench.read(T + 1_000, 20.5);
    saver.tick(&bench.home, T + 2_000, true).unwrap();
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 1);
    assert_eq!(storage.attempts.get(), 2, "the zones are not written");
}

#[test]
fn saves_held_then_readings_changed_and_flushed_write_the_values_file_once() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let control = control();
    let mut saver = delayed(&storage).with_control(control);
    control.hold();
    bench.read(T, 27.5);
    saver.tick(&bench.home, T + 1_000, false).unwrap();
    assert_eq!(storage.attempts.get(), 0, "held");
    control.ask_flush();
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert_eq!(storage.attempts.get(), 1);
    assert_eq!(storage.writes(DEVICE_VALUES_FILE), 1);
    assert!(!control.is_held());
}

// ---- The cadences by kind (spec 085) ----

impl Bench {
    /// The motion sensor reports `on` at `at`: a state of a device (a boolean).
    fn motion(&mut self, at: u64, on: bool) {
        self.with_rig(at, |rig| rig.measure(&motion(PIR, on)));
    }

    /// Every device reports: the same states again (never a state change) and a temperature, so
    /// no status goes offline.
    fn alive(&mut self, at: u64, value: f64) {
        self.with_rig(at, |rig| {
            rig.measure(&temperature(1, value));
            rig.measure(&motion(PIR, false));
            rig.measure(&state(RELAY, false));
        });
    }

    fn values_writes(storage: &MemStorage) -> usize {
        storage.writes(DEVICE_VALUES_FILE)
    }
}

#[test]
fn only_numeric_reports_write_the_readings_once_an_hour() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    for minute in 1..60 {
        let at = T0 + minute * MINUTE;
        bench.alive(at, 20.0 + minute as f64 / 10.0);
        saver.tick(&bench.home, at, false).unwrap();
    }
    assert_eq!(Bench::values_writes(&storage), 0, "nothing in 59 minutes");
    bench.alive(T0 + HOUR, 30.0);
    saver.tick(&bench.home, T0 + HOUR, false).unwrap();
    assert_eq!(Bench::values_writes(&storage), 1, "one write at 60 minutes");
}

#[test]
fn energy_and_energy_total_reports_write_the_readings_once_an_hour_like_any_number() {
    // Spec 090: the counter and its Wh delta are numbers (spec 085): measures, not states.
    let mut bench = Bench::new();
    let plug = eui(0x60);
    bench.with_rig(T0, |rig| {
        rig.home
            .devices
            .identified(plug, Some("TEST"), Some("PLG01"), T0, &mut *rig.random)
            .unwrap();
        rig.home
            .devices
            .reporting_configured(plug, &[0x0702], T0, &mut *rig.random)
            .unwrap();
    });
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    // The pairing is a definitions change: written after the delay; the 60 minutes start there.
    let base = T0 + DEFINITION_DELAY_MS;
    saver.tick(&bench.home, T0, false).unwrap();
    saver.tick(&bench.home, base, false).unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 1);
    storage.per_file.borrow_mut().clear();
    let counter = |kwh: f64| MeasureEvent {
        sender: Sender::Eui64(plug),
        endpoint: 1,
        measures: vec![Measure {
            kind: "energy_total",
            value: Value::Number(kwh),
            unit: "kWh",
            device_value: None,
        }],
    };
    for minute in 1..60 {
        let at = base + minute * MINUTE;
        bench.alive(at, 20.0);
        bench.with_rig(at, |rig| {
            rig.measure(&counter(1.0 + minute as f64 / 1000.0))
        });
        saver.tick(&bench.home, at, false).unwrap();
    }
    assert_eq!(Bench::values_writes(&storage), 0, "nothing in 59 minutes");
    bench.alive(base + HOUR, 30.0);
    bench.with_rig(base + HOUR, |rig| rig.measure(&counter(1.5)));
    saver.tick(&bench.home, base + HOUR, false).unwrap();
    assert_eq!(Bench::values_writes(&storage), 1, "one write at 60 minutes");
}

#[test]
fn a_boolean_changing_10_minutes_after_the_last_write_is_written_at_that_tick() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.motion(T0 + STATE_WRITE_INTERVAL_MS, true);
    saver
        .tick(&bench.home, T0 + STATE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(Bench::values_writes(&storage), 1);
}

#[test]
fn a_boolean_changing_3_minutes_after_a_write_waits_for_10_minutes_after_that_write() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.motion(T0 + 3 * MINUTE, true);
    for at in [3 * MINUTE, 9 * MINUTE] {
        saver.tick(&bench.home, T0 + at, false).unwrap();
    }
    assert_eq!(Bench::values_writes(&storage), 0);
    saver
        .tick(&bench.home, T0 + STATE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(Bench::values_writes(&storage), 1);
}

#[test]
fn a_status_going_offline_by_silence_is_a_state_written_at_the_later_of_both_times() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    // A write of the readings 3 minutes before the silence is noticed.
    let silence = T0 + 30 * HOUR;
    lock(&bench.home).devices.mark_measures_changed();
    saver.tick(&bench.home, silence - 3 * MINUTE, true).unwrap();
    assert_eq!(Bench::values_writes(&storage), 1);
    assert!(lock(&bench.home).devices.refresh_status(silence));
    assert_eq!(
        lock(&bench.home).devices.reading_changes(),
        (true, false),
        "a status is a state"
    );
    saver.tick(&bench.home, silence, false).unwrap();
    assert_eq!(Bench::values_writes(&storage), 1, "not before 10 minutes");
    saver
        .tick(
            &bench.home,
            silence - 3 * MINUTE + STATE_WRITE_INTERVAL_MS,
            false,
        )
        .unwrap();
    assert_eq!(Bench::values_writes(&storage), 2);
    // Back online: the next message makes it a state again, with the 10-minute rule.
    let back = silence + 8 * MINUTE;
    bench.read(back, 22.0);
    assert!(lock(&bench.home).devices.reading_changes().0);
    saver.tick(&bench.home, back, false).unwrap();
    assert_eq!(Bench::values_writes(&storage), 2, "10 minutes not passed");
    saver
        .tick(&bench.home, back + STATE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(Bench::values_writes(&storage), 3);
}

#[test]
fn a_failed_readings_write_of_states_gives_the_states_back_and_the_backoff_retries_it() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage).with_sink(|_| {});
    bench.motion(T0 + MINUTE, true);
    let due = T0 + STATE_WRITE_INTERVAL_MS;
    *storage.fail_file.borrow_mut() = Some(DEVICE_VALUES_FILE.to_string());
    saver.tick(&bench.home, due, false).unwrap();
    assert_eq!(
        lock(&bench.home).devices.reading_changes(),
        (true, true),
        "the states are back (with the measures of the same message)"
    );
    *storage.fail_file.borrow_mut() = None;
    saver.tick(&bench.home, due + RETRY_MS - 1, false).unwrap();
    assert_eq!(
        Bench::values_writes(&storage),
        1,
        "only the failed try, not before the backoff"
    );
    saver.tick(&bench.home, due + RETRY_MS, false).unwrap();
    assert_eq!(Bench::values_writes(&storage), 2);
    assert_eq!(lock(&bench.home).devices.reading_changes(), (false, false));
}

#[test]
fn the_gate_opening_restarts_both_intervals_a_state_is_written_10_minutes_after() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let open = Arc::new(AtomicBool::new(false));
    let gate = Arc::clone(&open);
    let mut saver = Saver::new(&storage, 0).with_gate(move || gate.load(Ordering::SeqCst));
    saver.tick(&bench.home, 1_000, false).unwrap();
    open.store(true, Ordering::SeqCst);
    bench.motion(T, true);
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + MINUTE, false).unwrap();
    assert_eq!(Bench::values_writes(&storage), 0, "not at the clock's jump");
    saver
        .tick(&bench.home, T + STATE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(Bench::values_writes(&storage), 1, "10 minutes after");
}

#[test]
fn a_definition_write_clears_both_flags_and_restarts_both_intervals() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    bench.rename_device(T, "Renamed sensor");
    bench.motion(T, true);
    bench.read(T, 23.0);
    saver.tick(&bench.home, T, false).unwrap();
    saver.tick(&bench.home, T + 2_000, false).unwrap();
    assert_eq!(storage.writes(DEVICES_FILE), 1);
    assert_eq!(lock(&bench.home).devices.reading_changes(), (false, false));
    bench.motion(T + 3_000, false);
    saver
        .tick(&bench.home, T + 2_000 + STATE_WRITE_INTERVAL_MS - 1, false)
        .unwrap();
    assert_eq!(
        Bench::values_writes(&storage),
        0,
        "10 minutes from the write"
    );
    saver
        .tick(&bench.home, T + 2_000 + STATE_WRITE_INTERVAL_MS, false)
        .unwrap();
    assert_eq!(Bench::values_writes(&storage), 1);
}

#[test]
fn the_recipe_state_is_written_at_60_minutes_not_at_59() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = delayed(&storage);
    lock(&bench.home).mark_recipe_state_unsaved();
    saver.tick(&bench.home, T0 + 59 * MINUTE, false).unwrap();
    assert_eq!(storage.writes(RECIPE_STATE_FILE), 0);
    saver.tick(&bench.home, T0 + 60 * MINUTE, false).unwrap();
    assert_eq!(storage.writes(RECIPE_STATE_FILE), 1);
}

// ---- A damaged secondary file is set aside, not a reason to stop ----

/// The bench's files, one of them cut short.
fn saved_with(bench: &Bench, name: &str, text: &str) -> MemStorage {
    let files = bench.storage.files.borrow().clone();
    let storage = MemStorage::default();
    *storage.files.borrow_mut() = files;
    storage
        .files
        .borrow_mut()
        .insert(name.to_string(), text.to_string());
    storage
}

fn resources(home: &Home) -> serde_json::Value {
    serde_json::to_value(home.resources(T)).unwrap()
}

#[test]
fn a_damaged_modes_settings_or_recipes_file_is_set_aside_and_the_home_loads() {
    let bench = Bench::new();
    for (name, bad) in [
        (MODES_FILE, "modes.json.bad"),
        (SETTINGS_FILE, "settings.json.bad"),
        (RECIPES_FILE, "recipes.json.bad"),
    ] {
        let storage = saved_with(&bench, name, "[{\"id\":");
        // An older copy of the same name is replaced.
        storage
            .files
            .borrow_mut()
            .insert(bad.to_string(), "older".to_string());
        let home = load_home(&&storage, T).expect(name);
        assert_eq!(home.devices.list().len(), 3, "{name}");
        assert_eq!(storage.text(bad).as_deref(), Some("[{\"id\":"), "{name}");
        assert_eq!(storage.text(name), None, "{name}");
        assert_eq!(resources(&home)["setAside"], json!([name]));
        // The next start renames nothing, and still says it.
        storage.per_file.borrow_mut().clear();
        let again = load_home(&&storage, T).expect(name);
        assert_eq!(storage.writes(bad), 0, "{name}");
        assert_eq!(resources(&again)["setAside"], json!([name]));
    }
}

#[test]
fn a_new_file_written_ends_the_line_of_the_one_set_aside() {
    let mut bench = Bench::new();
    let storage = saved_with(&bench, MODES_FILE, "[{\"id\":");
    *lock(&bench.home) = load_home(&&storage, T).expect("loads");
    let aside = |bench: &Bench| resources(&lock(&bench.home))["setAside"].clone();
    assert_eq!(aside(&bench), json!([MODES_FILE]));
    let (status, body) = bench.with_rig(T + 10, |rig| {
        rig.post("/api/v1/modes", json!({ "name": "Night" }))
    });
    assert_eq!(status, 201, "{body}");
    Saver::new(&storage, T)
        .tick(&bench.home, T + 20_000, true)
        .unwrap();
    assert!(storage.text(MODES_FILE).is_some());
    assert!(aside(&bench).is_null());
}

/// An update on probation whose reader is at fault must be rolled back, not confirmed on a home
/// without its recipes.
#[test]
fn a_damaged_file_stops_an_update_on_probation_and_nothing_is_touched() {
    let bench = Bench::new();
    for name in [MODES_FILE, SETTINGS_FILE, RECIPES_FILE] {
        let storage = saved_with(&bench, name, "[{\"id\":");
        assert!(load_home_as(&&storage, T, Damaged::Stop).is_err(), "{name}");
        assert_eq!(storage.text(name).as_deref(), Some("[{\"id\":"), "{name}");
        assert_eq!(storage.text(&format!("{name}.bad")), None, "{name}");
        storage.files.borrow_mut().remove(name);
        storage.put(name, &[0xff, 0xfe]);
        *storage.unreadable.borrow_mut() = Some(name.to_string());
        assert!(load_home_as(&&storage, T, Damaged::Stop).is_err(), "{name}");
        assert_eq!(storage.file(name), Some(vec![0xff, 0xfe]), "{name}");
    }
}

#[test]
fn a_secondary_file_that_is_not_text_is_set_aside_too() {
    let bench = Bench::new();
    let storage = saved_with(&bench, MODES_FILE, "");
    storage.files.borrow_mut().remove(MODES_FILE);
    storage.put(MODES_FILE, &[0xff, 0xfe, 0x00]);
    *storage.unreadable.borrow_mut() = Some(MODES_FILE.to_string());
    load_home(&&storage, T).expect("loads");
    assert_eq!(storage.file("modes.json.bad"), Some(vec![0xff, 0xfe, 0x00]));
    assert_eq!(storage.file(MODES_FILE), None);
}

#[test]
fn a_read_error_a_failed_copy_and_a_damaged_devices_file_still_stop_the_start() {
    let bench = Bench::new();
    for name in [MODES_FILE, SETTINGS_FILE, RECIPES_FILE] {
        let storage = saved_with(&bench, name, "[]");
        *storage.unreadable.borrow_mut() = Some(name.to_string());
        assert!(load_home(&&storage, T).is_err(), "{name}");
        // The copy cannot be made: the damaged file stays, nothing may write over it.
        let storage = saved_with(&bench, name, "[{");
        storage.fail_writes.set(true);
        assert!(load_home(&&storage, T).is_err(), "{name}");
        assert_eq!(storage.text(name).as_deref(), Some("[{"), "{name}");
    }
    for name in [DEVICES_FILE, ZONES_FILE, EQUIPMENTS_FILE] {
        let storage = saved_with(&bench, name, "[{");
        assert!(load_home(&&storage, T).is_err(), "{name}");
        assert_eq!(storage.text(name).as_deref(), Some("[{"), "{name}");
    }
}

#[test]
fn a_factory_reset_removes_the_files_set_aside() {
    let mut bench = Bench::new();
    for name in ["modes.json.bad", "settings.json.bad", "recipes.json.bad"] {
        bench
            .storage
            .files
            .borrow_mut()
            .insert(name.to_string(), "x".to_string());
    }
    bench.with_rig(T, |rig| rig.home.factory_reset(T).unwrap());
    Saver::new(&bench.storage, T)
        .tick(&bench.home, T, true)
        .unwrap();
    Saver::new(&bench.storage, T)
        .tick(&bench.home, T, false)
        .unwrap();
    for name in ["modes.json.bad", "settings.json.bad", "recipes.json.bad"] {
        assert_eq!(bench.storage.text(name), None, "{name}");
    }
}

// ---- A save that fails is told by the API, until it succeeds ----

#[test]
fn a_save_that_fails_is_told_by_the_resources_until_that_file_is_written() {
    let mut bench = Bench::new();
    let storage = std::mem::take(&mut bench.storage);
    let mut saver = Saver::new(&storage, T);
    let failure = |bench: &Bench| resources(&lock(&bench.home))["saveFailure"].clone();
    assert!(failure(&bench).is_null());
    *storage.fail_file.borrow_mut() = Some(ZONES_FILE.to_string());
    bench.rename_zone(T + 10, "Cellar");
    saver.tick(&bench.home, T + 20, false).unwrap();
    assert_eq!(
        failure(&bench),
        json!({ "file": ZONES_FILE, "at": format_iso(T + 20) })
    );
    // Another file written meanwhile says nothing about this one.
    bench.rename_light(T + 30, "Lamp");
    saver.tick(&bench.home, T + 40, false).unwrap();
    assert_eq!(failure(&bench)["file"], ZONES_FILE);
    // Tried again and failed again: it says since when, not the last try.
    saver.tick(&bench.home, T + 20 + RETRY_MS, false).unwrap();
    assert_eq!(failure(&bench)["at"], format_iso(T + 20));
    *storage.fail_file.borrow_mut() = None;
    saver
        .tick(&bench.home, T + 20 + 5 * RETRY_MS, false)
        .unwrap();
    assert!(failure(&bench).is_null());
}
