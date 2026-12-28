//! Spec 117 (issue #239), Sowel's spec 245: the category alone decides what a room averages; the
//! effective category of a binding; the owner's choice, its route, its file and its backups.

mod mem_storage;
mod support;

use std::io::{Cursor, Read};

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::backup::apply_pending;
use solite_core::engine::load_home;
use solite_core::equipments::DataBinding;
use solite_core::home::Home;
use support::backup_fake::{Clock, MemFiles};
use support::*;

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn aggregate(rig: &mut Rig, zone: &str) -> Value {
    rig.get("/api/v1/zones/aggregation").1[zone].clone()
}

/// A device made from JSON, in a new equipment of this type; the equipment's id.
fn place(rig: &mut Rig, zone: &str, kind: &str, name: &str, device: Value) -> String {
    let id = device_json_id(&device);
    rig.add_devices(vec![device]);
    rig.equipment(name, kind, zone, &[&id])
}

/// A mains or battery device with these `(key, category, value)` numbers.
fn numbers(n: u8, data: &[(&str, &str, f64)]) -> Value {
    let data: Vec<_> = data
        .iter()
        .map(|(key, category, value)| (*key, *category, "number", json!(value), Some(T0)))
        .collect();
    device_json(n, &format!("Device {n}"), true, &data)
}

fn bindings(rig: &mut Rig, equipment: &str) -> Vec<Value> {
    rig.get(&format!("/api/v1/equipments/{equipment}")).1["dataBindings"]
        .as_array()
        .unwrap()
        .clone()
}

/// The binding of this alias.
fn binding(rig: &mut Rig, equipment: &str, alias: &str) -> Value {
    bindings(rig, equipment)
        .into_iter()
        .find(|b| b["alias"] == alias)
        .unwrap_or_else(|| panic!("no binding {alias}"))
}

fn patch(rig: &mut Rig, equipment: &str, binding: &str, body: &str) -> (u16, String) {
    rig.refused(
        "PATCH",
        &format!("/api/v1/equipments/{equipment}/data-bindings/{binding}"),
        body,
    )
}

fn choose(rig: &mut Rig, equipment: &str, alias: &str, category: &str) {
    let id = text(&binding(rig, equipment, alias)["id"]).to_string();
    let body = json!({ "category": category }).to_string();
    assert_eq!(patch(rig, equipment, &id, &body), (204, String::new()));
}

/// The three files of the home, loaded again: a restart.
fn restarted(home: &Home) -> Home {
    let devices = serde_json::to_string(&home.devices.snapshot()).unwrap();
    let zones = serde_json::to_string(home.zones().list()).unwrap();
    let equipments = home.equipments().to_json().unwrap();
    let storage = MemStorage::with(&[
        ("devices.json", &devices),
        ("zones.json", &zones),
        ("equipments.json", &equipments),
    ]);
    load_home(&&storage, T0).unwrap()
}

#[test]
fn a_second_temperature_of_one_equipment_and_a_second_thermometer_count() {
    let mut rig = Rig::new();
    let zone = rig.zone("Room");
    let eq = place(
        &mut rig,
        &zone,
        "sensor",
        "Climate",
        numbers(1, &[("temperature", "temperature", 18.0)]),
    );
    let second = numbers(2, &[("temperature", "temperature", 20.0)]);
    let data = data_id(&second, 0);
    rig.add_devices(vec![second]);
    let (status, _) = rig.post(
        &format!("/api/v1/equipments/{eq}/data-bindings"),
        json!({"deviceDataId": data, "alias": "temperature_2"}),
    );
    assert_eq!(status, 201);
    assert_eq!(aggregate(&mut rig, &zone)["temperature"], json!(19));
    place(
        &mut rig,
        &zone,
        "sensor",
        "Other",
        numbers(3, &[("temperature", "temperature", 25.0)]),
    );
    assert_eq!(aggregate(&mut rig, &zone)["temperature"], json!(21));
}

#[test]
fn a_water_heater_never_counts_whatever_its_alias() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    place(
        &mut rig,
        &zone,
        "sensor",
        "Probe",
        numbers(1, &[("temperature", "temperature", 18.0)]),
    );
    let eq = place(
        &mut rig,
        &zone,
        "water_heater",
        "Boiler",
        numbers(2, &[("temperature", "temperature", 55.0)]),
    );
    let water = bindings(&mut rig, &eq)[0].clone();
    assert_eq!(water["category"], "temperature_water");
    assert!(water.get("defaultCategory").is_none(), "no choice was made");
    assert_eq!(aggregate(&mut rig, &zone)["temperature"], json!(18));
    // The device's own reading keeps the category it declares.
    let (_, devices) = rig.get("/api/v1/devices");
    assert!(
        devices
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|d| d["data"].as_array().unwrap())
            .all(|d| d["category"] == "temperature")
    );
    // Changed to a plain sensor, the same binding is the room's air again.
    let (status, _) = rig.put(
        &format!("/api/v1/equipments/{eq}"),
        json!({"type": "sensor"}),
    );
    assert_eq!(status, 200);
    assert_eq!(bindings(&mut rig, &eq)[0]["category"], "temperature");
    assert_eq!(aggregate(&mut rig, &zone)["temperature"], json!(36.5));
}

#[test]
fn the_keys_of_a_chip_and_of_the_soil_and_the_setpoint_alias_are_not_the_room() {
    let mut rig = Rig::new();
    let zone = rig.zone("Garden");
    let device = numbers(
        1,
        &[
            ("device_temperature", "temperature", 40.0),
            ("soil_temperature", "temperature", 10.0),
            ("soil_moisture", "humidity", 70.0),
            ("setpoint", "temperature", 19.0),
        ],
    );
    let eq = place(&mut rig, &zone, "sensor", "Probe", device);
    let categories: Vec<Value> = bindings(&mut rig, &eq)
        .iter()
        .map(|b| b["category"].clone())
        .collect();
    assert_eq!(
        categories,
        [
            "temperature_device",
            "temperature_soil",
            "humidity_soil",
            "setpoint"
        ]
    );
    let data = aggregate(&mut rig, &zone);
    assert_eq!(data["temperature"], Value::Null);
    assert_eq!(data["humidity"], Value::Null);
}

#[test]
fn the_owners_choice_takes_a_probe_out_and_back_and_survives_a_restart_and_a_type_change() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    let eq = place(
        &mut rig,
        &zone,
        "sensor",
        "Freezer",
        numbers(
            1,
            &[
                ("temperature", "temperature", -18.0),
                ("humidity", "humidity", 40.0),
            ],
        ),
    );
    choose(&mut rig, &eq, "temperature", "temperature_other");
    let chosen = binding(&mut rig, &eq, "temperature");
    assert_eq!(chosen["category"], "temperature_other");
    assert_eq!(chosen["defaultCategory"], "temperature");
    assert!(chosen.get("userCategory").is_none(), "not in Sowel's API");
    let data = aggregate(&mut rig, &zone);
    assert_eq!(data["temperature"], Value::Null, "the zone follows at once");
    assert_eq!(data["humidity"], json!(40));

    let mut after = Rig::of(restarted(&rig.home));
    assert_eq!(
        binding(&mut after, &eq, "temperature")["category"],
        "temperature_other"
    );
    assert_eq!(aggregate(&mut after, &zone)["temperature"], Value::Null);

    let (status, _) = after.put(
        &format!("/api/v1/equipments/{eq}"),
        json!({"type": "water_heater"}),
    );
    assert_eq!(status, 200);
    let kept = binding(&mut after, &eq, "temperature");
    assert_eq!(kept["category"], "temperature_other");
    assert_eq!(kept["defaultCategory"], "temperature_water");

    // `null`, or the default chosen again, is no choice.
    let id = text(&kept["id"]).to_string();
    assert_eq!(patch(&mut after, &eq, &id, r#"{"category":null}"#).0, 204);
    let back = binding(&mut after, &eq, "temperature");
    assert_eq!(back["category"], "temperature_water");
    assert!(back.get("defaultCategory").is_none());
    choose(&mut after, &eq, "temperature", "temperature_water");
    assert!(
        binding(&mut after, &eq, "temperature")
            .get("defaultCategory")
            .is_none()
    );
    assert!(
        !after
            .home
            .equipments()
            .to_json()
            .unwrap()
            .contains("userCategory")
    );
}

#[test]
fn a_choice_follows_its_binding_when_another_is_removed() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    let eq = place(
        &mut rig,
        &zone,
        "sensor",
        "Probe",
        numbers(
            1,
            &[
                ("temperature", "temperature", 18.0),
                ("humidity", "humidity", 40.0),
            ],
        ),
    );
    choose(&mut rig, &eq, "humidity", "humidity_other");
    let first = text(&binding(&mut rig, &eq, "temperature")["id"]).to_string();
    let (status, _) = rig.delete(&format!("/api/v1/equipments/{eq}/data-bindings/{first}"));
    assert_eq!(status, 204);
    assert_eq!(
        binding(&mut rig, &eq, "humidity")["category"],
        "humidity_other"
    );
}

#[test]
fn every_bad_patch_is_refused_and_changes_nothing() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    let eq = place(
        &mut rig,
        &zone,
        "sensor",
        "Probe",
        numbers(
            1,
            &[
                ("temperature", "temperature", 18.0),
                ("power", "power", 3.0),
            ],
        ),
    );
    let temperature = text(&binding(&mut rig, &eq, "temperature")["id"]).to_string();
    let power = text(&binding(&mut rig, &eq, "power")["id"]).to_string();
    let file = rig.home.equipments().to_json().unwrap();
    let nobody = "11111111-1111-4111-8111-111111111111";
    let missing = (404, "DataBinding not found".to_string());
    let other = r#"{"category":"temperature_other"}"#;
    assert_eq!(patch(&mut rig, nobody, &temperature, other), missing);
    assert_eq!(patch(&mut rig, &eq, nobody, other), missing);
    assert_eq!(patch(&mut rig, &eq, "nope", other), missing);
    for (binding, body, message) in [
        (
            &temperature,
            r#"{"category":"humidity"}"#,
            r#"A "temperature" reading cannot be a "humidity""#,
        ),
        (
            &temperature,
            r#"{"category":"attic"}"#,
            r#"A "temperature" reading cannot be a "attic""#,
        ),
        (
            &power,
            r#"{"category":"temperature"}"#,
            r#"A "power" reading cannot be a "temperature""#,
        ),
        (&temperature, "{}", "Missing field: category"),
        (&temperature, r#"{"category":3}"#, "Invalid field: category"),
        (
            &temperature,
            r#"{"category":null,"alias":"x"}"#,
            "Unknown field: alias",
        ),
        (&temperature, "[]", "Invalid JSON"),
    ] {
        assert_eq!(
            patch(&mut rig, &eq, binding, body),
            (400, message.to_string()),
            "{body}"
        );
    }
    assert_eq!(rig.home.equipments().to_json().unwrap(), file);
}

#[test]
fn an_older_firmware_reads_a_binding_with_a_choice_and_a_newer_choice_is_ignored() {
    // The binding's type is the one older firmwares read: unknown fields are skipped.
    let older: DataBinding = serde_json::from_value(json!({
        "id": "11111111-1111-4111-8111-111111111111",
        "deviceDataId": "22222222-2222-4222-8222-222222222222",
        "alias": "temperature",
        "userCategory": "temperature_other",
    }))
    .unwrap();
    assert_eq!(&*older.alias, "temperature");
    let device = numbers(1, &[("temperature", "temperature", 18.0)]);
    for said in [
        json!("temperature_attic"),
        json!("humidity_other"),
        json!(3),
        Value::Null,
    ] {
        let equipment = "33333333-3333-4333-8333-333333333333";
        let file = json!([{
            "id": equipment,
            "name": "Probe", "type": "sensor", "zoneId": ROOT, "enabled": true,
            "createdAt": "2026-11-21T09:12:03.120Z", "updatedAt": "2026-11-21T09:12:03.120Z",
            "dataBindings": [{
                "id": "11111111-1111-4111-8111-111111111111",
                "deviceDataId": data_id(&device, 0),
                "alias": "temperature",
                "userCategory": said,
            }],
            "orderBindings": [],
        }]);
        let storage = MemStorage::with(&[
            ("devices.json", &json!([device]).to_string()),
            ("equipments.json", &file.to_string()),
        ]);
        let mut rig = Rig::of(load_home(&&storage, T0).unwrap());
        let read = binding(&mut rig, equipment, "temperature");
        assert_eq!(read["category"], "temperature", "{said}");
        assert!(read.get("defaultCategory").is_none(), "{said}");
    }
}

const PASSWORD: &str = "correct horse battery";
/// The fewest a restore accepts, so that the test is quick.
const ITER: u32 = 1000;

fn random_bytes(buffer: &mut [u8]) -> Result<(), String> {
    buffer.fill(7);
    Ok(())
}

/// The files of a box put in a full backup and restored on another.
fn through_a_backup(source: &MemFiles) -> MemFiles {
    let home = Home::new(T0);
    let Ok(mut reader) = home.backup_begin(false).unwrap().export_with_iterations(
        Some(PASSWORD),
        Box::new(source.clone()),
        Box::new(Clock::new()),
        &mut random_bytes,
        ITER,
    ) else {
        panic!("the export was refused before its stream");
    };
    let mut archive = Vec::new();
    reader.read_to_end(&mut archive).unwrap();
    let mut target = MemFiles::new();
    let answer = home.backup_begin(true).unwrap().restore(
        true,
        false,
        Some(archive.len() as u64),
        Some(PASSWORD),
        &mut Cursor::new(&archive),
        &mut target,
        &mut Clock::new(),
    );
    assert_eq!(answer.status, 200, "{answer:?}");
    apply_pending(&mut target).unwrap();
    target
}

#[test]
fn an_old_file_and_an_old_backup_keep_a_water_heater_out() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    place(
        &mut rig,
        &zone,
        "sensor",
        "Probe",
        numbers(1, &[("temperature", "temperature", 18.0)]),
    );
    // What an older firmware stored: the alias of the room on a water heater, and a room sensor
    // under another name, neither with any new field.
    place(
        &mut rig,
        &zone,
        "water_heater",
        "Boiler",
        numbers(2, &[("temperature", "temperature", 55.0)]),
    );
    let devices = serde_json::to_string(&rig.home.devices.snapshot()).unwrap();
    let zones = serde_json::to_string(rig.home.zones().list()).unwrap();
    let equipments = rig.home.equipments().to_json().unwrap();
    assert!(!equipments.contains("userCategory") && !equipments.contains("temperature_water"));
    let files = [
        ("devices.json", devices.as_str()),
        ("zones.json", zones.as_str()),
        ("equipments.json", equipments.as_str()),
    ];
    let old = MemStorage::with(&files);
    let mut started = Rig::of(load_home(&&old, T0).unwrap());
    assert_eq!(aggregate(&mut started, &zone)["temperature"], json!(18));

    let restored = through_a_backup(&MemFiles::with(&files));
    let restored_equipments = restored.text("equipments.json").unwrap();
    let target = MemStorage::with(&[
        ("devices.json", &restored.text("devices.json").unwrap()),
        ("zones.json", &restored.text("zones.json").unwrap()),
        ("equipments.json", &restored_equipments),
    ]);
    let mut restored = Rig::of(load_home(&&target, T0).unwrap());
    assert_eq!(aggregate(&mut restored, &zone)["temperature"], json!(18));
}

#[test]
fn a_choice_is_in_a_backup_and_comes_back_with_it() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    let eq = place(
        &mut rig,
        &zone,
        "sensor",
        "Freezer",
        numbers(1, &[("temperature", "temperature", -18.0)]),
    );
    choose(&mut rig, &eq, "temperature", "temperature_other");
    let devices = serde_json::to_string(&rig.home.devices.snapshot()).unwrap();
    let zones = serde_json::to_string(rig.home.zones().list()).unwrap();
    let equipments = rig.home.equipments().to_json().unwrap();
    let restored = through_a_backup(&MemFiles::with(&[
        ("devices.json", &devices),
        ("zones.json", &zones),
        ("equipments.json", &equipments),
    ]));
    assert_eq!(restored.text("equipments.json").unwrap(), equipments);
}

#[test]
fn a_water_heaters_water_and_a_probe_taken_out_stay_in_the_history() {
    let mut rig = Rig::new();
    // The store as the saver leaves it on a new box: no directory read, ready.
    rig.home.history_set_directory(None);
    rig.home.history_set_ready(rig.now, None);
    let th = rig.sensor(1);
    let zone = rig.zone("Cellar");
    let eq = rig.equipment("Boiler", "water_heater", &zone, &[&th]);
    rig.report(&temperature(1, 55.0));
    let (status, body) = rig.get(&format!("/api/v1/history/{eq}/temperature?aggregation=raw"));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["category"], "temperature_water");
    assert_eq!(body["points"].as_array().unwrap().len(), 1, "{body}");

    // A probe taken out of the room is still recorded.
    let other = rig.sensor(2);
    let probe = rig.equipment("Probe", "sensor", &zone, &[&other]);
    choose(&mut rig, &probe, "temperature", "temperature_outdoor");
    rig.report(&temperature(2, 4.0));
    let (status, body) = rig.get(&format!(
        "/api/v1/history/{probe}/temperature?aggregation=raw"
    ));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["category"], "temperature_outdoor");
    assert_eq!(body["points"][0]["value"].as_f64(), Some(4.0), "{body}");
}

#[test]
fn a_device_removed_takes_its_bindings_and_the_others_keep_their_choice() {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    let eq = place(
        &mut rig,
        &zone,
        "sensor",
        "Probe",
        numbers(1, &[("temperature", "temperature", 18.0)]),
    );
    let other = numbers(2, &[("humidity", "humidity", 40.0)]);
    let data = data_id(&other, 0);
    let first_device = device_json_id(&numbers(1, &[]));
    rig.add_devices(vec![other]);
    rig.post(
        &format!("/api/v1/equipments/{eq}/data-bindings"),
        json!({"deviceDataId": data, "alias": "humidity"}),
    );
    choose(&mut rig, &eq, "humidity", "humidity_other");
    let (status, _) = rig.delete(&format!("/api/v1/devices/{first_device}"));
    assert_eq!(status, 204);
    assert_eq!(bindings(&mut rig, &eq).len(), 1);
    assert_eq!(
        binding(&mut rig, &eq, "humidity")["category"],
        "humidity_other"
    );
}

#[test]
fn a_pool_heat_pump_and_an_ev_charger_are_not_the_room() {
    let mut rig = Rig::new();
    let zone = rig.zone("Outside");
    for (n, kind, category) in [
        (1, "pool_heat_pump", "temperature_water"),
        (2, "ev_charger", "temperature_device"),
    ] {
        let device = numbers(
            n,
            &[
                ("temperature", "temperature", 30.0),
                ("setpoint", "temperature", 28.0),
            ],
        );
        let eq = place(&mut rig, &zone, kind, kind, device);
        assert_eq!(
            binding(&mut rig, &eq, "temperature")["category"],
            category,
            "{kind}"
        );
        assert_eq!(binding(&mut rig, &eq, "setpoint")["category"], "setpoint");
    }
    assert_eq!(aggregate(&mut rig, &zone)["temperature"], Value::Null);
}
