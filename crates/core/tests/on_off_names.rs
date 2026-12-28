//! Specs 121 and 126 (issue #237): the box writes Sowel's names of the on/off reading and order
//! (`on_off_state`, `toggle_power`); a `devices.json` stored under the former ones
//! (`light_state`, `light_toggle`) reads as one with them.

mod former_home;
mod mem_storage;
mod ring_mem;
mod support;

use former_home::{FILES, From, former_home};

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::devices::parse_list;
use solite_core::engine::load_home;
use solite_core::equipments::EquipmentType;
use solite_core::equipments::propose::plan;
use solite_core::home::Home;
use solite_core::radio::zcl::Command;
use support::{PIR, RELAY, Rig, T0, motion, state};

/// The home's three files, `devices.json` with the former names.
fn renamed(home: &Home) -> MemStorage {
    let devices = serde_json::to_string(&home.devices.snapshot())
        .unwrap()
        .replace("\"on_off_state\"", "\"light_state\"")
        .replace("\"toggle_power\"", "\"light_toggle\"");
    assert!(devices.contains("light_state") && devices.contains("light_toggle"));
    let zones = serde_json::to_string(home.zones().list()).unwrap();
    let equipments = home.equipments().to_json().unwrap();
    MemStorage::with(&[
        ("devices.json", &devices),
        ("zones.json", &zones),
        ("equipments.json", &equipments),
    ])
}

#[test]
fn a_home_stored_with_the_former_names_answers_as_before() {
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
fn the_box_writes_the_current_names_whatever_it_read() {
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
    stored[0]["data"][0]["category"] = json!("light_state_2");
    stored[0]["orders"][0]["category"] = json!("valve_toggle");
    let list = parse_list(&stored.to_string()).unwrap();
    assert_eq!(list[0].data[0].category, "light_state_2");
    assert_eq!(list[0].orders[0].category.as_deref(), Some("valve_toggle"));
}

#[test]
fn a_home_stored_by_the_release_before_keeps_its_equipments_and_bindings() {
    let mut rig = former_home(From::Files);
    let list = rig.get("/api/v1/equipments").1;
    let bound: Vec<(String, Vec<String>, Vec<String>)> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let of = |field: &str| {
                e[field]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| {
                        format!(
                            "{}:{}",
                            b["alias"].as_str().unwrap(),
                            b["category"].as_str().unwrap()
                        )
                    })
                    .collect()
            };
            (
                e["name"].as_str().unwrap().to_string(),
                of("dataBindings"),
                of("orderBindings"),
            )
        })
        .collect();
    let text = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let relay = |name: &str| {
        (
            name.to_string(),
            text(&["state:on_off_state"]),
            text(&["state:toggle_power"]),
        )
    };
    assert_eq!(bound[0], relay("Garage light"), "{bound:?}");
    assert_eq!(bound[3..], [relay("Pump"), relay("Valve")], "{bound:?}");
    let (name, data, orders) = &bound[2];
    assert_eq!(name, "Heating");
    assert_eq!(
        *data,
        text(&[
            "local_temperature:temperature",
            "setpoint:setpoint",
            "state:on_off_state"
        ])
    );
    assert_eq!(
        *orders,
        text(&["setpoint:set_setpoint", "state:toggle_power"])
    );
    // Two hours after their last report, the relays are heard again.
    rig.measure(&state(RELAY, false));
    rig.measure(&state(0x73, false));
    let zones = rig.get("/api/v1/zones/aggregation").1;
    let room = zones
        .as_object()
        .unwrap()
        .values()
        .find(|z| z["waterValvesTotal"] == json!(1))
        .unwrap();
    assert_eq!(room["lightsTotal"], json!(1), "{room}");
}

/// The translation of the previous release (0.15.0, spec 121): it reads the two current names as
/// its own, and knows no other.
const PREVIOUS_READER: [(&str, &str); 2] = [
    ("on_off_state", "light_state"),
    ("toggle_power", "light_toggle"),
];

#[test]
fn what_this_release_writes_is_what_the_previous_one_reads() {
    let rig = former_home(From::Files);
    let written = serde_json::to_string(&rig.home.devices.snapshot()).unwrap();
    assert!(!written.contains("light_state") && !written.contains("light_toggle"));
    let read_back = PREVIOUS_READER
        .iter()
        .fold(written, |text, (current, former)| {
            text.replace(&format!("\"{current}\""), &format!("\"{former}\""))
        });
    let mut stored: Value = serde_json::from_str(FILES[0].1).unwrap();
    // The file also keeps when each value last changed, which the served list leaves out.
    for device in stored.as_array_mut().unwrap() {
        for data in device["data"].as_array_mut().unwrap() {
            data.as_object_mut().unwrap().remove("lastChanged");
        }
    }
    assert_eq!(serde_json::from_str::<Value>(&read_back).unwrap(), stored);
}

#[test]
fn a_home_and_its_backup_from_before_keep_their_modes_recipes_dashboard_and_history() {
    for from in [From::Files, From::Backup] {
        let mut rig = former_home(from);
        let equipments = rig.get("/api/v1/equipments").1;
        let id = |name: &str| {
            equipments
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["name"] == name)
                .unwrap()["id"]
                .clone()
        };

        let widgets = rig.get("/api/v1/dashboard/widgets").1;
        assert_eq!(widgets.as_array().unwrap().len(), 2, "{from:?}: {widgets}");
        assert_eq!(widgets[0]["equipmentId"], id("Garage light"), "{from:?}");

        let heating = id("Heating");
        let path = format!(
            "/api/v1/history/{}/local_temperature?from=-1d&aggregation=1h",
            heating.as_str().unwrap()
        );
        let (status, history) = rig.get(&path);
        assert_eq!(status, 200, "{from:?}: {history}");
        let values: Vec<f64> = history["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["value"].as_f64().unwrap())
            .collect();
        assert!(values == [20.5, 21.0], "{from:?}: {history}");

        // The mode turns the lamp off and the plug on.
        let modes = rig.get("/api/v1/modes").1;
        assert_eq!(modes[0]["name"], "Away", "{from:?}");
        let path = format!(
            "/api/v1/modes/{}/activate",
            modes[0]["id"].as_str().unwrap()
        );
        assert_eq!(rig.post(&path, json!({})).0, 200);
        assert_eq!(rig.sent(), [Command::Off, Command::On], "{from:?}");

        // The motion-light instance still switches the lamp on.
        rig.load_motion_light();
        rig.start_recipes();
        rig.turn();
        rig.sent();
        rig.measure(&motion(PIR, true));
        rig.turn();
        assert_eq!(rig.sent(), [Command::On], "{from:?}");
    }
}

#[test]
fn a_relay_planned_on_a_thermostat_keeps_state_and_a_thermostats_on_off_takes_power() {
    let mut rig = Rig::new();
    let relay = rig.relay(0x75);
    let e = support::eui(0x76);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("THM02"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0006, 0x0201], rig.now, &mut *rig.random)
        .unwrap();
    let thermostat = rig.device(0x76);
    for (device, alias) in [(relay, "state"), (thermostat, "power")] {
        let device = rig
            .home
            .devices
            .list()
            .iter()
            .find(|d| *d.device.id.to_string() == device)
            .unwrap();
        let plan = plan(device, EquipmentType::Thermostat, None);
        let on_off = plan
            .orders
            .iter()
            .find(|(id, _)| {
                device
                    .orders
                    .iter()
                    .any(|o| o.id == *id && o.category.as_deref() == Some("toggle_power"))
            })
            .unwrap();
        assert_eq!(&*on_off.1, alias);
        // The reading comes with the thermostat's own on/off alone, under `state` (Sowel).
        let reading = plan.data.iter().find(|(id, _)| {
            device
                .data
                .iter()
                .any(|d| d.id == *id && d.category == "on_off_state")
        });
        assert_eq!(
            reading.map(|(_, name)| &**name),
            (alias == "power").then_some("state"),
            "{alias}"
        );
    }
}
