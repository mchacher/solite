//! Modes (spec 061): Sowel's `Mode` routes and answers, the `mode.*` events, the bound, the file
//! `modes.json` (saved, read back, repaired) and the factory reset.

mod mem_storage;
mod support;

use std::sync::Mutex;

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::devices::lock;
use solite_core::engine::{DEFINITION_DELAY_MS, MODES_FILE, RETRY_MS, Saver, load_home};
use solite_core::home::Home;
use solite_core::modes::MAX_MODES;
use support::{Rig, T0};

const MODES: &str = "/api/v1/modes";

fn create(rig: &mut Rig, name: &str) -> Value {
    let (status, mode) = rig.post(MODES, json!({ "name": name }));
    assert_eq!(status, 201, "{mode}");
    mode
}

fn id(mode: &Value) -> String {
    mode["id"].as_str().unwrap().to_string()
}

#[test]
fn a_mode_is_created_with_sowels_fields_and_listed_with_empty_impacts_by_name() {
    let mut rig = Rig::new();
    assert_eq!(rig.get(MODES), (200, json!([])));
    let (status, night) = rig.post(
        MODES,
        json!({"name": "  Night ", "icon": "moon", "description": "Sleep"}),
    );
    assert_eq!(status, 201);
    assert_eq!(night["name"], "Night", "trimmed");
    assert_eq!(night["icon"], "moon");
    assert_eq!(night["description"], "Sleep");
    assert_eq!(night["active"], false);
    assert_eq!(night["createdAt"], "2026-11-21T09:12:03.120Z");
    assert_eq!(night["updatedAt"], night["createdAt"]);
    assert!(night.get("impacts").is_none(), "POST gives the Mode");
    create(&mut rig, "Away");
    let (status, list) = rig.get(MODES);
    assert_eq!(status, 200);
    let names: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Away", "Night"]);
    assert_eq!(list[0]["impacts"], json!([]));
    let (status, one) = rig.get(&format!("{MODES}/{}", id(&night)));
    assert_eq!(status, 200);
    assert_eq!(one["impacts"], json!([]));
    assert_eq!(one["name"], "Night");
}

#[test]
fn a_mode_is_updated_and_deleted_and_its_errors_have_sowels_texts() {
    let mut rig = Rig::new();
    let day = create(&mut rig, "Day");
    let path = format!("{MODES}/{}", id(&day));
    rig.now += 1_000;
    let (status, updated) = rig.put(&path, json!({"name": "Daytime", "icon": "sun"}));
    assert_eq!(status, 200);
    assert_eq!(updated["name"], "Daytime");
    assert_eq!(updated["icon"], "sun");
    assert_eq!(updated["updatedAt"], "2026-11-21T09:12:04.120Z");
    assert_eq!(updated["createdAt"], day["createdAt"]);
    let (_, cleared) = rig.put(&path, json!({"icon": null}));
    assert!(cleared.get("icon").is_none());
    assert_eq!(cleared["name"], "Daytime", "an absent field is kept");

    let missing = format!("{MODES}/00000000-0000-4000-8000-0000000000ff");
    assert_eq!(
        rig.refused("GET", &missing, ""),
        (404, "Mode not found".into())
    );
    for (method, suffix) in [
        ("PUT", ""),
        ("DELETE", ""),
        ("POST", "/activate"),
        ("POST", "/deactivate"),
    ] {
        let body = if method == "PUT" { "{}" } else { "" };
        let (status, text) = rig.refused(method, &format!("{missing}{suffix}"), body);
        assert_eq!(
            (status, text.as_str()),
            (404, "Mode not found: 00000000-0000-4000-8000-0000000000ff"),
            "{method} {suffix}"
        );
    }
    assert_eq!(
        rig.refused("POST", MODES, "{}"),
        (400, "Missing field: name".into())
    );
    assert_eq!(
        rig.refused("POST", MODES, r#"{"name":"  "}"#),
        (400, "Invalid name".into())
    );
    assert_eq!(
        rig.refused("POST", MODES, r#"{"name":3}"#),
        (400, "Invalid field: name".into())
    );
    assert_eq!(
        rig.refused("POST", MODES, r#"{"name":"a","x":1}"#),
        (400, "Unknown field: x".into())
    );
    assert_eq!(
        rig.refused("POST", MODES, "[1]"),
        (400, "Invalid JSON".into())
    );
    assert_eq!(rig.refused("PATCH", MODES, "{}").0, 405);

    assert_eq!(rig.delete(&path), (204, Value::Null));
    assert_eq!(rig.refused("DELETE", &path, "").0, 404);
}

#[test]
fn modes_are_not_exclusive_and_activating_twice_is_not_a_second_change() {
    let mut rig = Rig::new();
    let day = create(&mut rig, "Day");
    let night = create(&mut rig, "Night");
    let on = |rig: &mut Rig, mode: &Value, verb: &str| {
        rig.post(&format!("{MODES}/{}/{verb}", id(mode)), json!({}))
    };
    assert_eq!(on(&mut rig, &day, "activate"), (200, json!({"ok": true})));
    assert_eq!(on(&mut rig, &night, "activate"), (200, json!({"ok": true})));
    assert_eq!(on(&mut rig, &day, "activate"), (200, json!({"ok": true})));
    let (_, list) = rig.get(MODES);
    assert_eq!(list[0]["active"], true);
    assert_eq!(list[1]["active"], true, "two modes on at once");
    assert_eq!(on(&mut rig, &day, "deactivate"), (200, json!({"ok": true})));
    assert_eq!(on(&mut rig, &day, "deactivate"), (200, json!({"ok": true})));
    let (_, one) = rig.get(&format!("{MODES}/{}", id(&day)));
    assert_eq!(one["active"], false);
}

#[test]
fn the_ninth_mode_is_refused() {
    let mut rig = Rig::new();
    for n in 0..MAX_MODES {
        create(&mut rig, &format!("Mode {n}"));
    }
    assert_eq!(
        rig.refused("POST", MODES, r#"{"name":"One more"}"#),
        (400, "Too many modes (8)".into())
    );
}

#[test]
fn the_five_events_go_to_the_modes_topic_with_sowels_fields() {
    let mut rig = Rig::new();
    let home = rig.home.live();
    let client = home.connect().unwrap();
    let other = home.connect().unwrap();
    assert!(home.subscribe(client, r#"{"type":"subscribe","topics":["modes"]}"#));
    assert!(home.subscribe(other, r#"{"type":"subscribe","topics":["zones","system"]}"#));
    let mode = create(&mut rig, "Away");
    let path = format!("{MODES}/{}", id(&mode));
    rig.put(&path, json!({"description": "Out"}));
    rig.post(&format!("{path}/activate"), json!({}));
    rig.post(&format!("{path}/activate"), json!({}));
    rig.post(&format!("{path}/deactivate"), json!({}));
    rig.delete(&path);
    let text = home.take_batch(client).expect("events");
    let batch: Vec<Value> = serde_json::from_str(&text).unwrap();
    let types: Vec<_> = batch.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(
        types,
        [
            "mode.created",
            "mode.updated",
            "mode.activated",
            "mode.deactivated",
            "mode.removed"
        ],
        "the second activation sent nothing"
    );
    assert_eq!(batch[0]["mode"]["name"], "Away");
    assert_eq!(batch[1]["mode"]["description"], "Out");
    for event in &batch[2..] {
        assert_eq!(event["modeId"], id(&mode).as_str());
        assert_eq!(event["modeName"], "Away");
    }
    let leftover = home.take_batch(other).unwrap_or_else(|| "[]".into());
    assert!(
        !leftover.contains("mode."),
        "not on another topic: {leftover}"
    );
}

#[test]
fn modes_are_saved_after_the_delay_read_back_and_a_failed_write_is_tried_again() {
    let mut rig = Rig::new();
    let mode = create(&mut rig, "Away");
    rig.post(&format!("{MODES}/{}/activate", id(&mode)), json!({}));
    let home = Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0)));
    let storage = MemStorage::default();
    let mut saver = Saver::new(&storage, T0).with_definition_delay(DEFINITION_DELAY_MS);
    saver.tick(&home, T0 + 1, false).unwrap();
    assert_eq!(storage.writes(MODES_FILE), 0, "not before the delay");
    storage.fail_file.replace(Some(MODES_FILE.to_string()));
    saver
        .tick(&home, T0 + DEFINITION_DELAY_MS + 1, false)
        .unwrap_or(());
    assert!(storage.text(MODES_FILE).is_none(), "the write failed");
    storage.fail_file.replace(None);
    saver
        .tick(&home, T0 + DEFINITION_DELAY_MS + RETRY_MS + 2, false)
        .unwrap();
    assert!(storage.text(MODES_FILE).is_some(), "tried again");
    assert!(
        lock(&home).take_modes_cursor().is_none(),
        "nothing left to write"
    );

    let loaded = load_home(&&storage, T0).unwrap();
    assert_eq!(loaded.modes().list().len(), 1);
    let read = &loaded.modes().list()[0];
    assert_eq!(read.name, "Away");
    assert!(read.active, "the active flag survives a restart");
    assert_eq!(read.id.to_string(), id(&mode));
}

#[test]
fn a_file_with_a_duplicate_or_too_many_modes_is_repaired_and_written_again() {
    let mode = |n: usize, id: &str| {
        json!({"id": id, "name": format!("M{n}"), "active": false,
            "createdAt": "2026-11-21T09:12:03.120Z", "updatedAt": "2026-11-21T09:12:03.120Z"})
    };
    let mut list: Vec<Value> = (0..12)
        .map(|n| mode(n, &format!("00000000-0000-4000-8000-{n:012x}")))
        .collect();
    list.insert(1, list[0].clone());
    let storage = MemStorage::with(&[(MODES_FILE, &Value::Array(list).to_string())]);
    let mut home = load_home(&&storage, T0).unwrap();
    assert_eq!(home.modes().list().len(), MAX_MODES);
    assert!(home.modes_changed(), "to be written again");
    assert!(home.take_modes_cursor().is_some());

    let broken = MemStorage::with(&[(MODES_FILE, "{not json")]);
    let home = load_home(&&broken, T0).expect("a damaged file is set aside");
    assert!(home.modes().is_empty());
    assert_eq!(broken.text("modes.json.bad").as_deref(), Some("{not json"));
}

#[test]
fn a_factory_reset_deletes_the_modes_with_their_events() {
    let mut rig = Rig::new();
    create(&mut rig, "Day");
    create(&mut rig, "Night");
    let now = rig.now;
    let hub = rig.home.live();
    let client = hub.connect().unwrap();
    assert!(hub.subscribe(client, r#"{"type":"subscribe","topics":["modes"]}"#));
    rig.home.factory_reset(now).unwrap();
    assert!(rig.home.modes().is_empty());
    assert!(rig.home.modes_changed());
    let batch: Vec<Value> = serde_json::from_str(&hub.take_batch(client).unwrap()).unwrap();
    assert_eq!(
        batch.iter().filter(|e| e["type"] == "mode.removed").count(),
        2
    );
}

// ---- Groups (Sowel's spec 219) ----

fn grouped(rig: &mut Rig, name: &str, group: &str) -> Value {
    let (status, mode) = rig.post(MODES, json!({"name": name, "group": group}));
    assert_eq!(status, 201, "{mode}");
    mode
}

fn active_names(rig: &mut Rig) -> Vec<String> {
    let (_, list) = rig.get(MODES);
    list.as_array()
        .unwrap()
        .iter()
        .filter(|m| m["active"] == true)
        .map(|m| m["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_group_is_trimmed_blank_means_none_and_too_long_is_refused() {
    let mut rig = Rig::new();
    let mode = grouped(&mut rig, "Day", "  Time of day ");
    assert_eq!(mode["group"], "Time of day");
    assert!(mode.get("activatedAt").is_none(), "never activated");
    let blank = grouped(&mut rig, "Away", "   ");
    assert!(blank.get("group").is_none());
    let long = "x".repeat(51);
    assert_eq!(
        rig.refused(
            "POST",
            MODES,
            &json!({"name": "a", "group": long}).to_string()
        ),
        (400, "Mode group longer than 50 characters".into())
    );
    assert_eq!(
        rig.refused("POST", MODES, r#"{"name":"a","group":3}"#),
        (400, "Mode group must be a string".into())
    );
    let path = format!("{MODES}/{}", id(&mode));
    let (_, left) = rig.put(&path, json!({"group": null}));
    assert!(left.get("group").is_none(), "null leaves the group");
    let (_, back) = rig.put(&path, json!({"group": "Time"}));
    assert_eq!(back["group"], "Time");
    let (_, kept) = rig.put(&path, json!({"name": "Daytime"}));
    assert_eq!(kept["group"], "Time", "absent keeps it");
    let (_, cleared) = rig.put(&path, json!({"group": ""}));
    assert!(cleared.get("group").is_none(), "empty leaves the group");
}

#[test]
fn activating_a_grouped_mode_switches_off_the_others_of_its_group_with_their_events() {
    let mut rig = Rig::new();
    let day = grouped(&mut rig, "Day", "Time");
    let night = grouped(&mut rig, "Night", "Time");
    let away = create(&mut rig, "Away");
    let hub = rig.home.live();
    let client = hub.connect().unwrap();
    assert!(hub.subscribe(client, r#"{"type":"subscribe","topics":["modes"]}"#));
    rig.now += 1_000;
    rig.post(&format!("{MODES}/{}/activate", id(&away)), json!({}));
    rig.post(&format!("{MODES}/{}/activate", id(&day)), json!({}));
    rig.post(&format!("{MODES}/{}/activate", id(&night)), json!({}));
    assert_eq!(
        active_names(&mut rig),
        ["Away", "Night"],
        "Away is outside the group"
    );
    let batch: Vec<Value> = serde_json::from_str(&hub.take_batch(client).unwrap()).unwrap();
    let seen: Vec<_> = batch
        .iter()
        .map(|e| (e["type"].as_str().unwrap(), e["modeName"].as_str().unwrap()))
        .collect();
    assert_eq!(
        seen,
        [
            ("mode.activated", "Away"),
            ("mode.activated", "Day"),
            ("mode.deactivated", "Day"),
            ("mode.activated", "Night"),
        ]
    );
    let (_, one) = rig.get(&format!("{MODES}/{}", id(&night)));
    assert_eq!(one["activatedAt"], "2026-11-21T09:12:04.120Z");
    // A group may have no active mode.
    rig.post(&format!("{MODES}/{}/deactivate", id(&night)), json!({}));
    assert_eq!(active_names(&mut rig), ["Away"]);
}

#[test]
fn an_active_mode_moved_into_a_group_keeps_the_most_recently_activated() {
    let mut rig = Rig::new();
    let day = grouped(&mut rig, "Day", "Time");
    let night = create(&mut rig, "Night");
    rig.now += 1_000;
    rig.post(&format!("{MODES}/{}/activate", id(&day)), json!({}));
    rig.now += 1_000;
    rig.post(&format!("{MODES}/{}/activate", id(&night)), json!({}));
    let hub = rig.home.live();
    let client = hub.connect().unwrap();
    assert!(hub.subscribe(client, r#"{"type":"subscribe","topics":["modes"]}"#));
    // Night, activated last, moves into Day's group: Day goes off.
    rig.put(&format!("{MODES}/{}", id(&night)), json!({"group": "Time"}));
    assert_eq!(active_names(&mut rig), ["Night"]);
    let batch: Vec<Value> = serde_json::from_str(&hub.take_batch(client).unwrap()).unwrap();
    let types: Vec<_> = batch.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["mode.deactivated", "mode.updated"]);
    assert_eq!(batch[0]["modeName"], "Day");
    // An inactive mode moved in changes nothing else.
    let other = create(&mut rig, "Other");
    rig.put(&format!("{MODES}/{}", id(&other)), json!({"group": "Time"}));
    assert_eq!(active_names(&mut rig), ["Night"]);
}
