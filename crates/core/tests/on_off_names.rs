//! Spec 121 (issue #237): a `devices.json` that holds Sowel's names of the on/off reading and order
//! (`on_off_state`, `toggle_power`) reads as one with the box's (`light_state`, `light_toggle`).

mod mem_storage;
mod support;

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::devices::parse_list;
use solite_core::engine::load_home;
use solite_core::home::Home;
use support::{Rig, T0};

/// The home's three files, `devices.json` with Sowel's names.
fn renamed(home: &Home) -> MemStorage {
    let devices = serde_json::to_string(&home.devices.snapshot())
        .unwrap()
        .replace("\"light_state\"", "\"on_off_state\"")
        .replace("\"light_toggle\"", "\"toggle_power\"");
    assert!(devices.contains("on_off_state") && devices.contains("toggle_power"));
    let zones = serde_json::to_string(home.zones().list()).unwrap();
    let equipments = home.equipments().to_json().unwrap();
    MemStorage::with(&[
        ("devices.json", &devices),
        ("zones.json", &zones),
        ("equipments.json", &equipments),
    ])
}

#[test]
fn a_home_stored_with_sowels_names_answers_as_before() {
    let mut rig = Rig::new();
    let zone = rig.zone("Garage");
    let lamp = rig.relay(0x71);
    rig.equipment("Lamp", "light_onoff", &zone, &[&lamp]);
    let plug = rig.relay(0x72);
    rig.equipment("Pump", "switch", &zone, &[&plug]);

    let mut back = Rig::of(load_home(&&renamed(&rig.home), T0).unwrap());
    for path in [
        "/api/v1/devices".to_string(),
        "/api/v1/equipments".to_string(),
        "/api/v1/zones/aggregation".to_string(),
        format!("/api/v1/devices/{lamp}/equipment-proposal"),
    ] {
        assert_eq!(back.get(&path), rig.get(&path), "{path}");
    }
    // The lamp counts as a light, the pump does not.
    let room = back.get("/api/v1/zones/aggregation").1[&zone].clone();
    assert_eq!(room["lightsTotal"], json!(1), "{room}");
}

#[test]
fn the_box_writes_its_own_names_whatever_it_read() {
    let mut rig = Rig::new();
    rig.relay(0x71);
    let before = serde_json::to_string(&rig.home.devices.snapshot()).unwrap();
    let back = load_home(&&renamed(&rig.home), T0).unwrap();
    assert_eq!(
        serde_json::to_string(&back.devices.snapshot()).unwrap(),
        before
    );
}

#[test]
fn only_the_two_names_are_translated() {
    let mut rig = Rig::new();
    rig.relay(0x71);
    let mut stored: Value = serde_json::to_value(rig.home.devices.snapshot()).unwrap();
    stored[0]["data"][0]["category"] = json!("on_off_state_2");
    stored[0]["orders"][0]["category"] = json!("valve_toggle");
    let list = parse_list(&stored.to_string()).unwrap();
    assert_eq!(list[0].data[0].category, "on_off_state_2");
    assert_eq!(list[0].orders[0].category.as_deref(), Some("valve_toggle"));
}
