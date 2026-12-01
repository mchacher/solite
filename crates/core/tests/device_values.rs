//! The readings' file of spec 082: `device-values.json` as the Saver writes it (through the
//! cursor, 4 devices at a time) and as the boot applies it over `devices.json` (the newer of the
//! two winning, a file that cannot be used ignored).

mod mem_storage;
mod support;

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::devices::{DeviceWithDetails, Devices};
use solite_core::engine::{DEVICE_VALUES_FILE, DEVICES_FILE, load_home};
use solite_core::home::{CHUNK_ITEMS, Home, ListCursor};
use support::{MINUTE, Rig, T0, humidity, temperature};

/// The readings' file of a home, chunk by chunk as the Saver writes it.
fn chunks(home: &Home) -> Vec<String> {
    let mut cursor = ListCursor::saved_values(home);
    let mut all = Vec::new();
    while let Some(chunk) = cursor.next_chunk(home).unwrap() {
        all.push(chunk);
    }
    all
}

fn written(home: &Home) -> String {
    chunks(home).concat()
}

/// Two sensors heard at `T0`: the first has a temperature of 19 and a humidity, the second only
/// a temperature.
fn rig() -> Rig {
    let mut rig = Rig::new();
    rig.sensor(1);
    rig.sensor(2);
    rig.measure(&temperature(1, 19.0));
    rig.measure(&humidity(1, 40.0));
    rig.measure(&temperature(2, 18.0));
    rig
}

/// A storage holding `devices.json` as `devices` writes it and, when given, the readings' file.
fn storage_of(devices: &Devices, values: Option<&str>) -> MemStorage {
    let storage = MemStorage::with(&[(DEVICES_FILE, &devices.to_json().unwrap())]);
    if let Some(values) = values {
        storage
            .files
            .borrow_mut()
            .insert(DEVICE_VALUES_FILE.to_string(), values.to_string());
    }
    storage
}

fn item(home: &Home, last: u8) -> &DeviceWithDetails {
    let text = format!("0x00124b00123456{last:02x}");
    home.devices
        .list()
        .iter()
        .find(|d| *d.device.source_device_id == *text)
        .unwrap()
}

fn value_of(home: &Home, last: u8, key: &str) -> Value {
    item(home, last)
        .data
        .iter()
        .find(|d| &*d.key == key)
        .unwrap()
        .value
        .clone()
}

fn updated_of(home: &Home, last: u8, key: &str) -> Option<u64> {
    item(home, last)
        .data
        .iter()
        .find(|d| &*d.key == key)
        .unwrap()
        .last_updated
}

// ---- The file ----

#[test]
fn the_values_file_of_two_devices_one_without_reading_is_the_json_of_r1() {
    let mut rig = rig();
    // A third device that never spoke: no `lastSeen`, no value.
    let mut list = rig.home.devices.snapshot();
    let mut silent = list[1].clone();
    silent.device.id = solite_core::devices::Id::from_random([9; 16]);
    silent.device.source_device_id = "0x00124b0012345699".into();
    silent.device.last_seen = None;
    for data in &mut silent.data {
        data.value = Value::Null;
        data.last_updated = None;
        data.last_changed = None;
    }
    list.push(silent);
    rig.home = Home::from_devices(Devices::from_list(list), T0);
    let file: Value = serde_json::from_str(&written(&rig.home)).unwrap();
    assert_eq!(file["version"], 1);
    let devices = file["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 2, "the silent device is left out: {file}");
    let first = &devices[0];
    assert_eq!(first["id"], item(&rig.home, 1).device.id.to_string());
    assert_eq!(first["status"], "online");
    assert_eq!(first["lastSeen"], T0);
    assert_eq!(first["updatedAt"], item(&rig.home, 1).device.updated_at);
    let data = first["data"].as_array().unwrap();
    let temperature = data.iter().find(|d| d[0] == "temperature").unwrap();
    assert_eq!(temperature, &json!(["temperature", 19, T0, T0]));
    let humidity = data.iter().find(|d| d[0] == "humidity").unwrap();
    assert_eq!(humidity[1], json!(40));
    assert!(
        data.iter().all(|d| !d[1].is_null()),
        "a data with no value is left out: {data:?}"
    );
    assert!(
        data.len() < item(&rig.home, 1).data.len(),
        "the sensor has data with no value"
    );
}

#[test]
fn a_values_file_of_five_devices_goes_through_the_four_per_chunk_path_and_round_trips() {
    let mut rig = Rig::new();
    for last in 1..=5 {
        rig.sensor(last);
        rig.measure(&temperature(last, 20.0 + f64::from(last)));
    }
    let pieces = chunks(&rig.home);
    assert_eq!(CHUNK_ITEMS, 4);
    assert_eq!(pieces.len(), 2, "5 devices, 4 at a time");
    assert!(pieces[0].starts_with(r#"{"version":1,"devices":["#));
    assert!(pieces[1].ends_with("]}"));
    assert!(
        serde_json::from_str::<Value>(&pieces[0]).is_err(),
        "the object is closed by the last chunk only"
    );
    let file: Value = serde_json::from_str(&pieces.concat()).unwrap();
    assert_eq!(file["devices"].as_array().unwrap().len(), 5);
    // Round trip: applied over the same home's `devices.json` it changes nothing.
    let devices = Devices::from_list(rig.home.devices.snapshot());
    let storage = storage_of(&devices, Some(&pieces.concat()));
    let loaded = load_home(&&storage, T0).unwrap();
    assert_eq!(loaded.devices.list(), rig.home.devices.list());
}

#[test]
fn a_home_with_no_reading_writes_an_empty_but_valid_file() {
    let home = Home::new(T0);
    assert_eq!(written(&home), r#"{"version":1,"devices":[]}"#);
}

// ---- The load ----

#[test]
fn a_load_takes_the_readings_of_the_values_file_when_it_is_newer_than_devices_json() {
    let mut rig = rig();
    let storage_devices = Devices::from_list(rig.home.devices.snapshot());
    rig.now = T0 + 5 * MINUTE;
    rig.measure(&temperature(1, 22.5));
    let storage = storage_of(&storage_devices, Some(&written(&rig.home)));
    let home = load_home(&&storage, T0 + 6 * MINUTE).unwrap();
    assert_eq!(value_of(&home, 1, "temperature"), json!(22.5));
    assert_eq!(updated_of(&home, 1, "temperature"), Some(T0 + 5 * MINUTE));
    assert_eq!(item(&home, 1).device.last_seen, Some(T0 + 5 * MINUTE));
    // The other device did not change.
    assert_eq!(value_of(&home, 2, "temperature"), json!(18));
}

#[test]
fn a_load_keeps_the_readings_of_devices_json_when_it_was_written_after_the_values_file() {
    let mut rig = rig();
    let old_values = written(&rig.home);
    rig.now = T0 + 5 * MINUTE;
    rig.measure(&temperature(1, 23.5));
    // A definition change wrote `devices.json` after the readings' file.
    let storage = storage_of(&rig.home.devices, Some(&old_values));
    let home = load_home(&&storage, T0 + 6 * MINUTE).unwrap();
    assert_eq!(value_of(&home, 1, "temperature"), json!(23.5));
    assert_eq!(item(&home, 1).device.last_seen, Some(T0 + 5 * MINUTE));
    assert_eq!(updated_of(&home, 1, "temperature"), Some(T0 + 5 * MINUTE));
}

#[test]
fn a_load_with_a_device_or_a_key_not_found_skips_them_and_applies_the_rest() {
    let mut rig = rig();
    let devices = Devices::from_list(rig.home.devices.snapshot());
    rig.now = T0 + 5 * MINUTE;
    rig.measure(&temperature(1, 24.5));
    rig.measure(&temperature(2, 25.5));
    let mut file: Value = serde_json::from_str(&written(&rig.home)).unwrap();
    let list = file["devices"].as_array_mut().unwrap();
    // A key that is gone, then a device that is gone.
    list[0]["data"].as_array_mut().unwrap().insert(
        0,
        json!(["renamed-key", 1, T0 + 9 * MINUTE, T0 + 9 * MINUTE]),
    );
    list.push(json!({
        "id": "ffffffff-ffff-4fff-8fff-ffffffffffff",
        "status": "online",
        "lastSeen": T0,
        "updatedAt": T0,
        "data": [["temperature", 1, T0, T0]],
    }));
    let storage = storage_of(&devices, Some(&file.to_string()));
    let home = load_home(&&storage, T0 + 6 * MINUTE).unwrap();
    assert_eq!(value_of(&home, 1, "temperature"), json!(24.5));
    assert_eq!(value_of(&home, 2, "temperature"), json!(25.5));
    assert_eq!(home.devices.list().len(), 2);
}

#[test]
fn a_corrupt_unreadable_empty_or_other_version_values_file_is_ignored_and_the_boot_goes_on() {
    let rig = rig();
    let devices = Devices::from_list(rig.home.devices.snapshot());
    let before = devices.to_json().unwrap();
    for text in [
        "{\"version\":1,\"devices\":[{\"id\":",
        "",
        "not json",
        "[]",
        r#"{"version":2,"devices":[]}"#,
        r#"{"version":1,"devices":[{"id":"nope"}]}"#,
    ] {
        let storage = storage_of(&devices, Some(text));
        let home = load_home(&&storage, T0 + MINUTE).unwrap();
        assert_eq!(value_of(&home, 1, "temperature"), json!(19), "{text:?}");
        assert_eq!(
            storage.text(DEVICES_FILE).as_deref(),
            Some(before.as_str()),
            "devices.json is never rewritten by the load: {text:?}"
        );
    }
    // A file that cannot be read.
    let storage = storage_of(&devices, Some(r#"{"version":1,"devices":[]}"#));
    *storage.unreadable.borrow_mut() = Some(DEVICE_VALUES_FILE.to_string());
    let home = load_home(&&storage, T0 + MINUTE).unwrap();
    assert_eq!(value_of(&home, 1, "temperature"), json!(19));
}

#[test]
fn a_load_with_no_values_file_is_devices_json_as_before() {
    let rig = rig();
    let devices = Devices::from_list(rig.home.devices.snapshot());
    let storage = storage_of(&devices, None);
    let home = load_home(&&storage, T0 + MINUTE).unwrap();
    assert_eq!(home.devices.list(), devices.list());
    assert_eq!(home.devices.changes(), (false, false));
}

#[test]
fn the_same_last_seen_and_a_later_updated_at_gives_the_status_and_the_updated_at_of_the_file() {
    let rig = rig();
    let devices = Devices::from_list(rig.home.devices.snapshot());
    let mut file: Value = serde_json::from_str(&written(&rig.home)).unwrap();
    // A status changed by silence moves `updatedAt`, not `lastSeen`.
    file["devices"][0]["status"] = json!("offline");
    file["devices"][0]["updatedAt"] = json!(T0 + 30 * MINUTE);
    let storage = storage_of(&devices, Some(&file.to_string()));
    let home = load_home(&&storage, T0 + 31 * MINUTE).unwrap();
    // Not refreshed by the boot's status pass here: the load applied it first.
    let device = &item(&home, 1).device;
    assert_eq!(device.last_seen, Some(T0));
    assert_eq!(device.updated_at, T0 + 30 * MINUTE);
    assert_eq!(device.status, solite_core::devices::DeviceStatus::Offline);
}

#[test]
fn times_before_the_clock_was_set_in_the_values_file_are_dropped_and_the_values_are_flagged() {
    let rig = rig();
    let devices = Devices::from_list(rig.home.devices.snapshot());
    let mut file: Value = serde_json::from_str(&written(&rig.home)).unwrap();
    // A boot that wrote its times in 1970, before its clock was set.
    file["devices"][0]["lastSeen"] = json!(5_000);
    file["devices"][0]["updatedAt"] = json!(5_000);
    file["devices"][0]["data"][0][1] = json!(99);
    file["devices"][0]["data"][0][2] = json!(5_000);
    file["devices"][0]["data"][0][3] = json!(5_000);
    let storage = storage_of(&devices, Some(&file.to_string()));
    let home = load_home(&&storage, T0 + MINUTE).unwrap();
    let key = file["devices"][0]["data"][0][0].as_str().unwrap();
    assert_ne!(value_of(&home, 1, key), json!(99), "its time is unknown");
    assert_eq!(item(&home, 1).device.last_seen, Some(T0));
    assert!(home.devices.changes().1, "the readings are to be written");
}

#[test]
fn a_reading_with_no_time_clock_never_set_survives_a_reboot_through_the_values_file() {
    let mut rig = Rig::new();
    rig.now = 5_000;
    rig.sensor(1);
    rig.measure(&temperature(1, 19.0));
    let devices = Devices::from_list(rig.home.devices.snapshot());
    rig.measure(&temperature(1, 23.5));
    let storage = storage_of(&devices, Some(&written(&rig.home)));
    let home = load_home(&&storage, T0).unwrap();
    assert_eq!(value_of(&home, 1, "temperature"), json!(23.5));
}

// ---- Sizes ----

/// The realistic home's `devices.json` (`firmware/fixtures/`, 50 devices): its two files.
#[test]
fn the_realistic_homes_values_file_is_a_fraction_of_its_devices_json() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../firmware/fixtures/devices.json");
    let text = std::fs::read_to_string(path).unwrap();
    let devices = Devices::from_list(solite_core::devices::parse_list(&text).unwrap());
    let home = Home::from_devices(devices, T0);
    let values = written(&home);
    println!(
        "realistic fixture: devices.json {} bytes, device-values.json {} bytes",
        text.len(),
        values.len()
    );
    assert!(values.len() * 3 < text.len());
}
