//! A gate's and a pool cover's virtual binding (spec 091 R2): Sowel's `deriveGateState`,
//! `trackGatePending`, `deriveCoverState`, the status rule that counts the virtual binding, and
//! the events of the gate's state.

mod support;

use serde_json::{Value as Json, json};
use solite_core::equipments::{EquipmentStatus, StatusTracker, status_of};
use solite_core::live::LiveHandle;
use solite_core::radio::measures::{Measure, Value};
use solite_core::radio::{MeasureEvent, Sender};
use support::*;

/// A contact sensor as JSON: one boolean `contact` (a `contact_door`), `value` at `T0`.
fn contact(n: u8, value: Json) -> Json {
    device_json(
        n,
        &format!("Contact {n}"),
        true,
        &[("contact", "contact_door", "boolean", value, Some(T0))],
    )
}

/// The measure of a contact sensor `n` (made by `contact`): `open` is the alarm bit.
fn alarm(n: u8, open: bool) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64([0x00, 0x12, 0x4b, 0x00, 0xff, 0x00, 0x00, n]),
        endpoint: 1,
        measures: vec![Measure {
            kind: "alarm",
            value: Value::Bool(open),
            unit: "",
            device_value: None,
        }],
    }
}

/// A gate with these contacts bound (and no order): its id.
fn gate_on(rig: &mut Rig, zone: &str, contacts: Vec<Json>) -> String {
    let ids: Vec<String> = contacts.iter().map(device_json_id).collect();
    rig.add_devices(contacts);
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    rig.equipment("Gate", "gate", zone, &refs)
}

fn equipment(rig: &mut Rig, id: &str) -> Json {
    let (status, body) = rig.get(&format!("/api/v1/equipments/{id}"));
    assert_eq!(status, 200, "{body}");
    body
}

fn gate_state(rig: &mut Rig, id: &str) -> Json {
    equipment(rig, id)["dataBindings"][0]["value"].clone()
}

#[test]
fn a_gates_first_data_binding_is_the_virtual_state_with_sowels_fields() {
    let mut rig = Rig::new();
    let zone = rig.zone("Yard");
    let id = gate_on(&mut rig, &zone, vec![contact(1, json!(true))]);
    let body = equipment(&mut rig, &id);
    let first = &body["dataBindings"][0];
    assert_eq!(first["id"], format!("virtual:gate_state:{id}"));
    assert_eq!(first["equipmentId"], id);
    assert_eq!(first["deviceDataId"], "");
    assert_eq!(first["deviceId"], "");
    assert_eq!(first["deviceName"], "");
    assert_eq!(first["alias"], "state");
    assert_eq!(first["key"], "gate_state");
    assert_eq!(first["type"], "enum");
    assert_eq!(first["category"], "opening_state");
    assert_eq!(first["value"], "closed");
    assert_eq!(first["stale"], false);
    assert!(first.get("unit").is_none());
    assert_eq!(first["lastUpdated"], solite_core::devices::format_iso(T0));
    assert_eq!(first["lastChanged"], first["lastUpdated"]);
    // The real binding comes after it.
    assert_eq!(body["dataBindings"][1]["alias"], "contact");
    assert_eq!(body["dataBindings"].as_array().unwrap().len(), 2);
}

#[test]
fn the_state_is_closed_on_true_open_on_false_and_unknown_otherwise() {
    for (value, expected) in [
        (json!(true), "closed"),
        (json!(false), "open"),
        (Json::Null, "unknown"),
        // A string is not a boolean: skipped (Sowel's `deriveGateState`).
        (json!("unknown"), "unknown"),
    ] {
        let mut rig = Rig::new();
        let zone = rig.zone("Yard");
        let id = gate_on(&mut rig, &zone, vec![contact(1, value.clone())]);
        assert_eq!(gate_state(&mut rig, &id), expected, "{value}");
    }
}

#[test]
fn a_gate_with_no_contact_is_unknown() {
    let mut rig = Rig::new();
    let zone = rig.zone("Yard");
    let id = rig.equipment("Gate", "gate", &zone, &[]);
    assert_eq!(gate_state(&mut rig, &id), "unknown");
}

/// A gate with a contact per leaf, bound in this order: contact 1 then contact 2, with these
/// values; `swapped` binds contact 2 first. Returns the gate's zone and id.
fn two_leaves(rig: &mut Rig, one: Json, two: Json, swapped: bool) -> (String, String) {
    let zone = rig.zone("Yard");
    let mut leaves = [contact(1, one), contact(2, two)];
    if swapped {
        leaves.reverse();
    }
    let [first, second] = leaves;
    let data = data_id(&second, 0);
    rig.add_devices(vec![second]);
    let id = gate_on(rig, &zone, vec![first]);
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/data-bindings"),
        json!({"deviceDataId": data, "alias": "contact_2"}),
    );
    assert_eq!(status, 201, "{body}");
    (zone, id)
}

fn open_doors(rig: &mut Rig, zone: &str) -> Json {
    rig.get("/api/v1/zones/aggregation").1[zone]["openDoors"].clone()
}

#[test]
fn two_contacts_are_open_when_one_is_open_and_closed_only_when_both_say_closed() {
    // `true` is closed, `false` is open. The third column is what the zone counts.
    for (one, two, expected, doors) in [
        (json!(true), json!(true), "closed", 0),
        (json!(true), json!(false), "open", 1),
        (json!(false), json!(false), "open", 2),
        (json!(false), Json::Null, "open", 1),
        // One closed and one that never reported: the box does not know.
        (json!(true), Json::Null, "unknown", 0),
        (json!(true), json!("far"), "unknown", 0),
        (Json::Null, Json::Null, "unknown", 0),
    ] {
        for swapped in [false, true] {
            let mut rig = Rig::new();
            let (zone, id) = two_leaves(&mut rig, one.clone(), two.clone(), swapped);
            let context = format!("{one} and {two}, swapped {swapped}");
            assert_eq!(gate_state(&mut rig, &id), expected, "{context}");
            assert_eq!(open_doors(&mut rig, &zone), doors, "{context}");
        }
    }
}

#[test]
fn the_live_state_of_two_contacts_is_the_apis_and_a_press_stays_unknown_until_either_reports() {
    for swapped in [false, true] {
        let mut rig = Rig::new();
        let (zone, id) = two_leaves(&mut rig, json!(true), json!(true), swapped);
        let gate_id = solite_core::devices::Id::parse(&id).unwrap();
        let hub = rig.home.live();
        let watcher = client(&hub);
        rig.home.orders().note_command_done(gate_id);
        rig.home.tick(rig.now);
        assert_eq!(gate_state(&mut rig, &id), "unknown");
        events(&hub, watcher);
        // The second leaf opens: the mark ends, and one open leaf opens the gate.
        rig.report(&alarm(2, true));
        let told = events(&hub, watcher);
        let derived = state_events(&told);
        assert_eq!(derived.len(), 1);
        assert_eq!(derived[0]["value"], "open");
        assert_eq!(gate_state(&mut rig, &id), "open");
        assert_eq!(open_doors(&mut rig, &zone), 1);
        // The first leaf reports closed, the second is still open.
        rig.report(&alarm(1, false));
        let told = events(&hub, watcher);
        assert_eq!(state_events(&told)[0]["value"], "open");
        rig.report(&alarm(2, false));
        let told = events(&hub, watcher);
        assert_eq!(state_events(&told)[0]["value"], "closed");
        assert_eq!(gate_state(&mut rig, &id), "closed");
        assert_eq!(open_doors(&mut rig, &zone), 0);
    }
}

/// The gate of a contact `n` with one order (a relay's), under the alias `command`.
fn pressable(rig: &mut Rig, n: u8, value: Json) -> String {
    let zone = rig.zone("Yard");
    let id = gate_on(rig, &zone, vec![contact(n, value)]);
    let relay = rig.relay(0x7A);
    let order = rig.get(&format!("/api/v1/devices/{relay}")).1["orders"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/order-bindings"),
        json!({"deviceOrderId": order, "alias": "command"}),
    );
    assert_eq!(status, 201, "{body}");
    id
}

fn client(hub: &LiveHandle) -> solite_core::live::ClientId {
    let id = hub.connect().expect("a slot");
    assert!(hub.subscribe(id, r#"{"type":"subscribe","topics":["equipments"]}"#));
    id
}

fn events(hub: &LiveHandle, id: solite_core::live::ClientId) -> Vec<Json> {
    match hub.take_batch(id) {
        None => Vec::new(),
        Some(text) => serde_json::from_str::<Json>(&text)
            .unwrap()
            .as_array()
            .unwrap()
            .clone(),
    }
}

fn state_events(list: &[Json]) -> Vec<&Json> {
    list.iter()
        .filter(|e| e["type"] == "equipment.data.changed" && e["alias"] == "state")
        .collect()
}

#[test]
fn a_successful_press_makes_the_state_unknown_until_the_next_reading_then_the_contacts_state() {
    let mut rig = Rig::new();
    let id = pressable(&mut rig, 1, json!(true));
    let hub = rig.home.live();
    let watcher = client(&hub);
    assert_eq!(gate_state(&mut rig, &id), "closed");
    // The runner finished a successful order on `command`; the home reads it at its next turn.
    let gate_id = solite_core::devices::Id::parse(&id).unwrap();
    rig.home.orders().note_command_done(gate_id);
    assert!(
        rig.home.gate_pending().is_empty(),
        "nothing before the turn"
    );
    rig.home.tick(rig.now);
    assert_eq!(rig.home.gate_pending(), [gate_id]);
    assert_eq!(gate_state(&mut rig, &id), "unknown");
    let told = events(&hub, watcher);
    let told = state_events(&told);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["value"], "unknown");
    assert_eq!(told[0]["equipmentId"], id);
    // The contact reports (open): the mark is cleared, the state is the contact's.
    rig.report(&alarm(1, true));
    assert!(rig.home.gate_pending().is_empty());
    assert_eq!(gate_state(&mut rig, &id), "open");
    let told = events(&hub, watcher);
    let raw: Vec<&Json> = told
        .iter()
        .filter(|e| e["type"] == "equipment.data.changed" && e["alias"] == "contact")
        .collect();
    assert_eq!(raw.len(), 1, "the raw event as today");
    let derived = state_events(&told);
    assert_eq!(derived.len(), 1, "and the derived one");
    assert_eq!(derived[0]["value"], "open");
    assert!(
        derived[0].get("previous").is_none(),
        "no `previous` field, as Sowel's undefined"
    );
}

#[test]
fn every_reading_of_a_gate_gives_the_raw_event_and_the_derived_state_and_a_switch_gives_none() {
    let mut rig = Rig::new();
    let id = pressable(&mut rig, 1, json!(true));
    // A switch on a second contact: no derived event.
    let zone = rig.zone("Hall");
    let other = contact(2, json!(true));
    let other_id = device_json_id(&other);
    let mut all = rig.home.devices.snapshot();
    all.extend(solite_core::devices::parse_list(&Json::Array(vec![other]).to_string()).unwrap());
    let (zones, equipments) = (
        rig.home.zones().list().to_vec(),
        rig.home.equipments().list().to_vec(),
    );
    rig.home = solite_core::home::Home::from_parts(
        solite_core::devices::Devices::from_list(all),
        zones,
        equipments,
        rig.now,
    );
    rig.equipment("Switch", "switch", &zone, &[&other_id]);
    let hub = rig.home.live();
    let watcher = client(&hub);
    rig.report(&alarm(2, true));
    let told = events(&hub, watcher);
    assert!(state_events(&told).is_empty(), "{told:?}");
    rig.report(&alarm(1, true));
    let told = events(&hub, watcher);
    assert_eq!(state_events(&told).len(), 1);
    assert_eq!(gate_state(&mut rig, &id), "open");
}

#[test]
fn a_press_with_no_data_binding_stays_unknown_and_a_second_press_is_accepted() {
    let mut rig = Rig::new();
    let zone = rig.zone("Yard");
    let id = rig.equipment("Gate", "gate", &zone, &[]);
    let gate_id = solite_core::devices::Id::parse(&id).unwrap();
    for _ in 0..2 {
        rig.home.orders().note_command_done(gate_id);
        rig.home.tick(rig.now);
        assert_eq!(rig.home.gate_pending(), [gate_id], "one mark per gate");
        assert_eq!(gate_state(&mut rig, &id), "unknown");
    }
}

#[test]
fn the_finished_order_of_an_equipment_that_is_not_a_gate_sets_no_mark() {
    let mut rig = Rig::new();
    let zone = rig.zone("Hall");
    let id = rig.equipment("Switch", "switch", &zone, &[]);
    rig.home
        .orders()
        .note_command_done(solite_core::devices::Id::parse(&id).unwrap());
    rig.home.tick(rig.now);
    assert!(rig.home.gate_pending().is_empty());
}

#[test]
fn deleting_a_gate_with_a_mark_pending_drops_the_mark_and_a_restart_shows_the_derived_state() {
    let mut rig = Rig::new();
    let id = pressable(&mut rig, 1, json!(true));
    let gate_id = solite_core::devices::Id::parse(&id).unwrap();
    rig.home.orders().note_command_done(gate_id);
    rig.home.tick(rig.now);
    assert_eq!(rig.home.gate_pending().len(), 1);
    // A restart: the home is rebuilt from its parts, the marks are not saved.
    rig.add_devices(Vec::new());
    assert!(rig.home.gate_pending().is_empty());
    assert_eq!(gate_state(&mut rig, &id), "closed");
    // And a delete clears a mark.
    rig.home.orders().note_command_done(gate_id);
    rig.home.tick(rig.now);
    assert_eq!(rig.home.gate_pending().len(), 1);
    assert_eq!(rig.delete(&format!("/api/v1/equipments/{id}")).0, 204);
    assert!(rig.home.gate_pending().is_empty());
}

#[test]
fn a_reading_of_any_binding_of_the_gate_clears_the_mark_not_only_the_contact() {
    // A second data of the gate: a second contact, closed like the first.
    let mut rig = Rig::new();
    let zone = rig.zone("Yard");
    let second = contact(2, json!(true));
    let data = data_id(&second, 0);
    let id = gate_on(&mut rig, &zone, vec![contact(1, json!(true)), second]);
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/data-bindings"),
        json!({"deviceDataId": data, "alias": "contact2"}),
    );
    assert_eq!(status, 201, "{body}");
    let gate_id = solite_core::devices::Id::parse(&id).unwrap();
    rig.home.orders().note_command_done(gate_id);
    rig.home.tick(rig.now);
    assert_eq!(gate_state(&mut rig, &id), "unknown");
    rig.report(&alarm(2, true));
    assert!(rig.home.gate_pending().is_empty());
    assert_eq!(gate_state(&mut rig, &id), "open", "the second leaf is open");
}

#[test]
fn the_virtual_binding_is_not_counted_in_the_eight_bindings_bound() {
    let mut rig = Rig::new();
    let zone = rig.zone("Yard");
    let mut device = device_json(
        1,
        "Many",
        false,
        &(0..8)
            .map(|i| {
                let key: &'static str = ["a", "b", "c", "d", "e", "f", "g", "h"][i];
                (key, "generic", "boolean", json!(true), Some(T0))
            })
            .collect::<Vec<_>>(),
    );
    device["name"] = json!("Many");
    let id = device_json_id(&device);
    rig.add_devices(vec![device]);
    let gate = rig.equipment("Gate", "gate", &zone, &[&id]);
    let body = equipment(&mut rig, &gate);
    assert_eq!(body["dataBindings"].as_array().unwrap().len(), 9);
    assert_eq!(body["dataBindings"][0]["category"], "opening_state");
    // Saved: only the real ones.
    let saved = rig.home.take_equipments_json().unwrap();
    assert!(!saved.contains("virtual:"), "never stored");
}

// ---- The pool cover ----

fn cover_with(rig: &mut Rig, zone: &str, n: u8, position: Option<Json>) -> String {
    let data: Vec<(&str, &str, &str, Json, Option<u64>)> = match position {
        Some(value) => vec![("position", "shutter_position", "number", value, Some(T0))],
        None => Vec::new(),
    };
    let device = device_json(n, &format!("Cover {n}"), false, &data);
    let id = device_json_id(&device);
    let mut all = rig.home.devices.snapshot();
    all.extend(solite_core::devices::parse_list(&Json::Array(vec![device]).to_string()).unwrap());
    let (zones, equipments) = (
        rig.home.zones().list().to_vec(),
        rig.home.equipments().list().to_vec(),
    );
    rig.home = solite_core::home::Home::from_parts(
        solite_core::devices::Devices::from_list(all),
        zones,
        equipments,
        rig.now,
    );
    rig.equipment("Cover", "pool_cover", zone, &[&id])
}

#[test]
fn the_cover_state_follows_the_position_bands() {
    let mut rig = Rig::new();
    let zone = rig.zone("Pool");
    for (n, (position, expected)) in [
        (json!(0), "CLOSED"),
        (json!(5), "CLOSED"),
        (json!(6), "PARTIAL"),
        (json!(94), "PARTIAL"),
        (json!(95), "OPEN"),
        (json!(100), "OPEN"),
        (json!(-3), "CLOSED"),
        (json!(120), "OPEN"),
        (json!("50"), "PARTIAL"),
        (json!(true), "CLOSED"),
        (json!(false), "CLOSED"),
        (json!(""), "CLOSED"),
    ]
    .into_iter()
    .enumerate()
    {
        let n = u8::try_from(n).unwrap() + 1;
        let id = cover_with(&mut rig, &zone, n, Some(position.clone()));
        assert_eq!(gate_state(&mut rig, &id), expected, "{position}");
    }
}

#[test]
fn the_cover_state_is_null_with_no_position_or_a_null_one_and_has_its_own_json() {
    let mut rig = Rig::new();
    let zone = rig.zone("Pool");
    let none = cover_with(&mut rig, &zone, 1, None);
    let null = cover_with(&mut rig, &zone, 2, Some(Json::Null));
    let word = cover_with(&mut rig, &zone, 3, Some(json!("far")));
    for id in [&none, &null, &word] {
        assert_eq!(gate_state(&mut rig, id), Json::Null);
    }
    let first = equipment(&mut rig, &none)["dataBindings"][0].clone();
    assert_eq!(first["id"], format!("virtual:cover_state:{none}"));
    assert_eq!(first["alias"], "cover_state");
    assert_eq!(first["key"], "cover_state");
    assert_eq!(first["category"], "opening_state");
    assert_eq!(first["type"], "enum");
    assert_eq!(first["deviceId"], "");
    assert_eq!(first["deviceDataId"], "");
}

// ---- The status ----

#[test]
fn a_gate_with_only_a_relay_and_a_pool_cover_with_no_position_are_online_and_a_light_is_offline() {
    let mut rig = Rig::new();
    let zone = rig.zone("Yard");
    let gate = rig.equipment("Gate", "gate", &zone, &[]);
    let cover = cover_with(&mut rig, &zone, 1, None);
    let light = rig.equipment("Light", "light_onoff", &zone, &[]);
    assert_eq!(equipment(&mut rig, &gate)["status"], "online");
    assert_eq!(equipment(&mut rig, &cover)["status"], "online");
    assert_eq!(equipment(&mut rig, &light)["status"], "offline");
}

#[test]
fn a_pool_cover_whose_only_device_is_offline_is_offline() {
    let mut rig = Rig::new();
    let zone = rig.zone("Pool");
    let mut device = device_json(
        1,
        "Cover",
        false,
        &[(
            "position",
            "shutter_position",
            "number",
            json!(50),
            Some(T0),
        )],
    );
    device["status"] = json!("offline");
    let id = device_json_id(&device);
    rig.add_devices(vec![device]);
    let cover = rig.equipment("Cover", "pool_cover", &zone, &[&id]);
    // A day passes with no message: the device is offline.
    rig.now += 26 * HOUR;
    rig.home.devices.refresh_status(rig.now);
    assert_eq!(equipment(&mut rig, &cover)["status"], "offline");
}

#[test]
fn the_api_the_zone_aggregation_and_the_status_tracker_agree_on_a_gates_status() {
    let mut rig = Rig::new();
    let zone = rig.zone("Yard");
    let gate = rig.equipment("Gate", "gate", &zone, &[]);
    // Online with no data binding: the API, the aggregation (no unavailable) and the tracker.
    let mut tracker = StatusTracker::new();
    assert!(
        tracker
            .check(&rig.home.devices, rig.home.equipments(), rig.now)
            .is_empty()
    );
    assert_eq!(equipment(&mut rig, &gate)["status"], "online");
    let (_, aggregation) = rig.get("/api/v1/zones/aggregation");
    assert_eq!(
        aggregation[&zone]["unavailableEquipmentsByCategory"],
        json!({})
    );
    // Then a contact whose device is offline is bound: offline in all three.
    let mut device = contact(1, json!(true));
    device["status"] = json!("offline");
    let data = data_id(&device, 0);
    let (zones, equipments) = (
        rig.home.zones().list().to_vec(),
        rig.home.equipments().list().to_vec(),
    );
    let mut all = rig.home.devices.snapshot();
    all.extend(solite_core::devices::parse_list(&Json::Array(vec![device]).to_string()).unwrap());
    rig.home = solite_core::home::Home::from_parts(
        solite_core::devices::Devices::from_list(all),
        zones,
        equipments,
        rig.now,
    );
    rig.now += 26 * HOUR;
    rig.home.devices.refresh_status(rig.now);
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{gate}/data-bindings"),
        json!({"deviceDataId": data, "alias": "contact"}),
    );
    assert_eq!(status, 201, "{body}");
    assert_eq!(equipment(&mut rig, &gate)["status"], "offline");
    let (_, aggregation) = rig.get("/api/v1/zones/aggregation");
    assert_eq!(
        aggregation[&zone]["unavailableEquipmentsByCategory"],
        json!({"contact_door": 1})
    );
    // The tracker's own rule is the same function.
    let item = rig.home.equipments().get(&gate).unwrap();
    assert_eq!(
        status_of(&rig.home.devices, item, rig.now).0,
        EquipmentStatus::Offline
    );
    let changes = tracker.check(&rig.home.devices, rig.home.equipments(), rig.now);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].old, EquipmentStatus::Online);
    assert_eq!(changes[0].new, EquipmentStatus::Offline);
}

// ---- a contact that no longer answers ----

/// A gate with a battery contact saying `value` and a mains relay that keeps answering; 26 h
/// later the contact is offline, the relay online.
fn silent_contact(rig: &mut Rig, value: Json) -> (String, String) {
    let zone = rig.zone("Yard");
    let mut device = contact(1, value);
    device["powerSource"] = json!("battery");
    let id = gate_on(rig, &zone, vec![device]);
    let relay = rig.relay(0x7A);
    let data = rig.get(&format!("/api/v1/devices/{relay}")).1["data"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/data-bindings"),
        json!({"deviceDataId": data, "alias": "relay"}),
    );
    assert_eq!(status, 201, "{body}");
    (zone, id)
}

/// Time passes, the relay alone answering.
fn a_day_of_silence(rig: &mut Rig) {
    rig.now += 26 * HOUR;
    rig.report(&support::state(0x7A, false));
}

#[test]
fn a_closed_contact_that_is_offline_says_nothing_and_the_clients_are_told() {
    let mut rig = Rig::new();
    let (_, id) = silent_contact(&mut rig, json!(true));
    rig.report(&alarm(1, false));
    let hub = rig.home.live();
    let watcher = client(&hub);
    rig.home.recompute(rig.now);
    assert_eq!(gate_state(&mut rig, &id), "closed");
    events(&hub, watcher);
    a_day_of_silence(&mut rig);
    assert_eq!(equipment(&mut rig, &id)["status"], "degraded");
    assert_eq!(gate_state(&mut rig, &id), "unknown");
    let told = events(&hub, watcher);
    let derived = state_events(&told);
    assert_eq!(derived.len(), 1, "{told:?}");
    assert_eq!(derived[0]["value"], "unknown");
    assert_eq!(derived[0]["equipmentId"], id);
    // The contact answers again: its state, and the clients are told.
    rig.report(&alarm(1, false));
    assert_eq!(gate_state(&mut rig, &id), "closed");
    let told = events(&hub, watcher);
    assert_eq!(state_events(&told).last().unwrap()["value"], "closed");
}

#[test]
fn an_offline_contact_beside_one_that_says_open_leaves_the_gate_open() {
    let mut rig = Rig::new();
    let (_, id) = silent_contact(&mut rig, json!(true));
    let other = contact(2, json!(false));
    let data = data_id(&other, 0);
    rig.add_devices(vec![other]);
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/data-bindings"),
        json!({"deviceDataId": data, "alias": "contact_2"}),
    );
    assert_eq!(status, 201, "{body}");
    rig.now += 26 * HOUR;
    rig.report(&alarm(2, true));
    assert_eq!(gate_state(&mut rig, &id), "open");
}
