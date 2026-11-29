//! The state and the log of the recipe instances kept across a restart (spec 066): what a restart
//! gives back, the bounds, a file that is missing or wrong, the schedule of the writes (D39).

mod mem_storage;
mod support;

use std::sync::{Arc, Mutex};

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::devices::lock;
use solite_core::engine::{RECIPE_STATE_FILE, RECIPES_FILE, Saver, load_home};
use solite_core::home::Home;
use solite_core::recipes::script::SystemRuntimes;
use solite_core::recipes::{MAX_LOG_ENTRIES, ScriptClock};
use support::*;

/// Reads what it kept at `start` (`kept=<n>`), keeps `n + 1`, and logs each change of motion.
const KEEPER: &str = r#"
recipe({
  api: 1,
  id: "keeper",
  name: "Keeper",
  description: "Keeps a counter",
  icon: "Settings",
  slots: { zone: { type: "zone", name: "Zone", required: true } },
  start: function (api) {
    var n = api.state.get("n");
    api.log("kept=" + n);
    api.state.set("n", (n || 0) + 1);
    api.onZone("motion", function (on) { api.log("motion " + on); });
  },
});
"#;

fn clock() -> ScriptClock {
    Arc::new(|| 0)
}

fn load_keeper(rig: &mut Rig) {
    rig.home
        .load_script_recipe(KEEPER, Arc::new(SystemRuntimes), clock())
        .unwrap();
}

/// A garage with one instance of the keeper, and its first start's state and log.
fn first_run() -> (Rig, Garage, String) {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_keeper(&mut rig);
    let (status, body) = rig.post(
        "/api/v1/recipe-instances",
        json!({"recipeId": "keeper", "params": {"zone": g.zone}}),
    );
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_str().unwrap().to_string();
    (rig, g, id)
}

/// Writes the home as a stop does, into a fresh storage.
fn stopped(rig: &mut Rig) -> MemStorage {
    let storage = MemStorage::default();
    let home = Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0)));
    Saver::new(&storage, T0).tick(&home, T0, true).unwrap();
    storage
}

/// A new home read from the storage, the script loaded, the instances started.
fn restarted(storage: &MemStorage) -> Rig {
    let mut rig = Rig::new();
    rig.home = load_home(&storage, T0).unwrap();
    load_keeper(&mut rig);
    rig.home.start_recipes(rig.now, rig.now);
    rig
}

fn state(rig: &mut Rig, id: &str) -> Value {
    let (_, list) = rig.get("/api/v1/recipe-instances");
    list.as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id)
        .unwrap()["state"]
        .clone()
}

fn log(rig: &mut Rig, id: &str) -> Vec<Value> {
    let (_, log) = rig.get(&format!("/api/v1/recipe-instances/{id}/log"));
    log.as_array().unwrap().clone()
}

#[test]
fn a_restart_keeps_the_state_and_the_log_and_the_script_reads_its_state() {
    let (mut rig, _g, id) = first_run();
    assert_eq!(state(&mut rig, &id), json!({"n": 1}));
    let before = log(&mut rig, &id);
    let storage = stopped(&mut rig);
    assert!(storage.files.borrow().contains_key(RECIPE_STATE_FILE));

    let mut rig = restarted(&storage);
    // The script read `n` = 1 at its start and kept 2.
    assert_eq!(state(&mut rig, &id), json!({"n": 2}));
    let after = log(&mut rig, &id);
    let messages = rig.messages(&id);
    assert_eq!(messages, ["Instance created", "kept=undefined", "kept=1"]);
    // The entries read are the ones written, ids and dates as they were; new ids go on after.
    for entry in &before {
        assert!(after.contains(entry), "{entry} lost");
    }
    let max_before = before
        .iter()
        .map(|e| e["id"].as_u64().unwrap())
        .max()
        .unwrap();
    // The log is newest first: the new line is the first and its id is past the old ones.
    assert!(after[0]["id"].as_u64().unwrap() > max_before);
}

#[test]
fn a_file_with_more_than_the_bounds_is_cut_to_them() {
    let (mut rig, _g, id) = first_run();
    let storage = stopped(&mut rig);
    let entries: Vec<Value> = (1..=40)
        .map(|n| {
            json!({"id": n, "instanceId": id, "timestamp": "2026-11-21T09:12:03.120Z",
                   "message": format!("{n}-{}", "x".repeat(300)), "level": "info"})
        })
        .collect();
    let big = json!([{"id": id, "state": {"n": 5, "pad": "y".repeat(600)}, "log": entries}]);
    storage
        .files
        .borrow_mut()
        .insert(RECIPE_STATE_FILE.into(), big.to_string());
    let mut rig = restarted(&storage);
    // The state over 512 bytes is dropped whole: the script finds no `n`.
    assert_eq!(state(&mut rig, &id), json!({"n": 1}));
    let entries = log(&mut rig, &id);
    assert!(entries.len() <= MAX_LOG_ENTRIES);
    // The last 19 read (22 to 40), then the new start's line, newest first.
    assert_eq!(entries[0]["message"], "kept=undefined");
    assert!(entries[1]["message"].as_str().unwrap().starts_with("40-"));
    let oldest = entries.last().unwrap()["message"].as_str().unwrap();
    assert!(oldest.starts_with("22-") && oldest.len() <= 200, "{oldest}");
}

#[test]
fn a_missing_or_wrong_file_never_stops_the_start() {
    let (mut rig, _g, id) = first_run();
    let storage = stopped(&mut rig);
    let huge = format!("[{}]", "0,".repeat(100_000) + "0");
    let wrong = [
        None,
        Some(String::new()),
        Some("not json".to_string()),
        Some("{}".to_string()),
        Some("[1,2]".to_string()),
        Some(r#"[{"id":"nope","state":{"n":9}}]"#.to_string()),
        Some(format!(r#"[{{"id":"{id}","state":[1],"log":"x"}}]"#)),
        Some(format!(r#"[{{"id":"{id}","state":{{"n":"#)),
        Some(huge),
    ];
    let without_state = |storage: &MemStorage| {
        let copy = MemStorage::default();
        for name in [
            "devices.json",
            "zones.json",
            "equipments.json",
            RECIPES_FILE,
        ] {
            if let Some(text) = storage.files.borrow().get(name) {
                copy.files.borrow_mut().insert(name.into(), text.clone());
            }
        }
        copy
    };
    for file in wrong {
        let copy = without_state(&storage);
        if let Some(text) = file {
            copy.files
                .borrow_mut()
                .insert(RECIPE_STATE_FILE.into(), text);
        }
        let mut rig = restarted(&copy);
        assert!(
            rig.home
                .recipes()
                .is_running(&solite_core::devices::Id::parse(&id).unwrap())
        );
        assert_eq!(state(&mut rig, &id), json!({"n": 1}));
    }
    // A file that cannot be read at all.
    let copy = without_state(&storage);
    *copy.unreadable.borrow_mut() = Some(RECIPE_STATE_FILE.to_string());
    let mut rig = restarted(&copy);
    assert_eq!(state(&mut rig, &id), json!({"n": 1}));
}

#[test]
fn recipes_json_is_the_same_with_and_without_the_state_file() {
    let (mut rig, _g, _id) = first_run();
    let storage = stopped(&mut rig);
    let text = storage.files.borrow().get(RECIPES_FILE).cloned().unwrap();
    // An older release reads this file: instances only, none of the new data in it.
    let list: Vec<Value> = serde_json::from_str(&text).unwrap();
    let keys: Vec<&String> = list[0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["createdAt", "enabled", "id", "params", "recipeId"]);
}

#[test]
fn an_hour_of_log_lines_is_at_most_six_writes_and_a_quiet_hour_none() {
    let (mut rig, g, id) = first_run();
    let home = Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0)));
    let storage = MemStorage::default();
    let mut saver = Saver::new(&storage, T0);
    saver.tick(&home, T0, true).unwrap();
    storage.per_file.borrow_mut().clear();
    let mut on = false;
    let _ = &g;
    for second in 1..=3600u64 {
        let at = T0 + second * 1_000;
        std::mem::swap(&mut rig.home, &mut *lock(&home));
        rig.now = at;
        on = !on;
        rig.report(&motion(PIR, on));
        std::mem::swap(&mut rig.home, &mut *lock(&home));
        saver.tick(&home, at, false).unwrap();
    }
    let writes = *storage
        .per_file
        .borrow()
        .get(RECIPE_STATE_FILE)
        .unwrap_or(&0);
    assert!((1..=6).contains(&writes), "{writes} writes in an hour");
    assert_eq!(
        storage.per_file.borrow().get(RECIPES_FILE),
        None,
        "no definition changed"
    );
    // Nothing changes for two hours: no write.
    let after = T0 + 3600 * 1_000;
    for step in 1..=120u64 {
        saver.tick(&home, after + step * 60_000, false).unwrap();
    }
    let quiet = *storage
        .per_file
        .borrow()
        .get(RECIPE_STATE_FILE)
        .unwrap_or(&0);
    assert_eq!(quiet, writes, "a quiet stretch writes nothing");
    // A stop writes what is left at once, and the file holds the log of the instance.
    std::mem::swap(&mut rig.home, &mut *lock(&home));
    rig.now = after + 7_200_000;
    on = !on;
    rig.report(&motion(PIR, on));
    std::mem::swap(&mut rig.home, &mut *lock(&home));
    let before = *storage
        .per_file
        .borrow()
        .get(RECIPE_STATE_FILE)
        .unwrap_or(&0);
    saver.tick(&home, after + 7_200_000 + 1_000, true).unwrap();
    assert_eq!(
        *storage.per_file.borrow().get(RECIPE_STATE_FILE).unwrap(),
        before + 1
    );
    let text = storage
        .files
        .borrow()
        .get(RECIPE_STATE_FILE)
        .cloned()
        .unwrap();
    let file: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(file[0]["id"], id);
    assert_eq!(file[0]["log"].as_array().unwrap().len(), MAX_LOG_ENTRIES);
}

#[test]
fn a_deleted_instance_is_gone_from_the_file() {
    let (mut rig, _g, id) = first_run();
    let (status, _) = rig.delete(&format!("/api/v1/recipe-instances/{id}"));
    assert_eq!(status, 204);
    let storage = stopped(&mut rig);
    let text = storage
        .files
        .borrow()
        .get(RECIPE_STATE_FILE)
        .cloned()
        .unwrap_or("[]".into());
    assert!(!text.contains(&id), "{text}");
}

/// Logs, at each change of motion, a line of 100 quotes and newlines (200 bytes, 400 once escaped
/// as JSON) and keeps a counter; `ID` is replaced by the recipe's id.
const HOSTILE: &str = r#"
recipe({
  api: 1,
  id: "ID",
  name: "Hostile",
  description: "Logs quotes and newlines",
  icon: "Settings",
  slots: { zone: { type: "zone", name: "Zone", required: true } },
  start: function (api) {
    var n = api.state.get("n");
    api.state.set("n", (n || 0) + 1);
    api.onZone("motion", function (on) { api.log('"\n'.repeat(100)); });
  },
});
"#;

fn load_hostile(rig: &mut Rig) {
    for k in 0..4 {
        rig.home
            .load_script_recipe(
                &HOSTILE.replace("ID", &format!("hostile{k}")),
                Arc::new(SystemRuntimes),
                clock(),
            )
            .unwrap();
    }
}

#[test]
fn sixteen_instances_of_quotes_and_newlines_never_write_a_file_over_the_cap() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_hostile(&mut rig);
    let mut ids = Vec::new();
    for k in 0..4 {
        for _ in 0..4 {
            let (status, body) = rig.post(
                "/api/v1/recipe-instances",
                json!({"recipeId": format!("hostile{k}"), "params": {"zone": g.zone}}),
            );
            assert_eq!(status, 201, "{body}");
            ids.push(body["id"].as_str().unwrap().to_string());
        }
    }
    let mut on = false;
    for _ in 0..30 {
        on = !on;
        rig.report(&motion(PIR, on));
    }
    // Every log is full: 20 lines of 200 bytes, 400 once escaped: over the cap as it stands.
    let full = log(&mut rig, &ids[0]);
    assert_eq!(full.len(), MAX_LOG_ENTRIES);
    let storage = stopped(&mut rig);
    let text = storage
        .files
        .borrow()
        .get(RECIPE_STATE_FILE)
        .cloned()
        .unwrap();
    assert!(
        text.len() <= solite_core::recipes::MAX_KEPT_FILE_BYTES,
        "{} bytes",
        text.len()
    );
    // The file is read again whole: no instance lost its state for the file's size.
    let mut rig = Rig::new();
    rig.home = load_home(&&storage, T0).unwrap();
    load_hostile(&mut rig);
    rig.home.start_recipes(rig.now, rig.now);
    for id in &ids {
        assert_eq!(state(&mut rig, id), json!({"n": 2}), "{id}");
        assert!(log(&mut rig, id).len() > 1);
    }
}

#[test]
fn an_id_twice_in_the_file_keeps_the_last_entry_and_the_log_bound_holds() {
    let (mut rig, _g, id) = first_run();
    let storage = stopped(&mut rig);
    let entry = |n: u64, state: Value| {
        let log: Vec<Value> = (1..=20)
            .map(|k| {
                json!({"id": n * 100 + k, "instanceId": id, "timestamp": "2026-11-21T09:12:03.120Z",
                       "message": format!("e{n}-{k}"), "level": "info"})
            })
            .collect();
        json!({"id": id, "state": state, "log": log})
    };
    let file = json!([entry(1, json!({"n": 7})), entry(2, json!({"n": 8}))]);
    storage
        .files
        .borrow_mut()
        .insert(RECIPE_STATE_FILE.into(), file.to_string());
    let mut rig = restarted(&storage);
    assert_eq!(state(&mut rig, &id), json!({"n": 9}));
    let messages = rig.messages(&id);
    assert!(messages.len() <= MAX_LOG_ENTRIES, "{}", messages.len());
    assert_eq!(messages[0], "e2-2");
    assert!(!messages.iter().any(|m| m.starts_with("e1-")));
    // Many more lines never push the log past its bound.
    let mut on = false;
    for _ in 0..30 {
        on = !on;
        rig.report(&motion(PIR, on));
    }
    assert_eq!(log(&mut rig, &id).len(), MAX_LOG_ENTRIES);
}

#[test]
fn the_kept_state_is_given_once_a_disable_and_enable_starts_empty() {
    let (mut rig, _g, id) = first_run();
    let storage = stopped(&mut rig);
    let mut rig = restarted(&storage);
    assert_eq!(state(&mut rig, &id), json!({"n": 2}));
    let base = format!("/api/v1/recipe-instances/{id}");
    assert_eq!(rig.post(&format!("{base}/disable"), json!({})).0, 200);
    assert_eq!(rig.post(&format!("{base}/enable"), json!({})).0, 200);
    assert_eq!(state(&mut rig, &id), json!({"n": 1}));
}

/// Refuses to start while the state holds `poison`.
const POISONED: &str = r#"
recipe({
  api: 1,
  id: "poisoned",
  name: "Poisoned",
  description: "Throws at start when poisoned",
  icon: "Settings",
  slots: { zone: { type: "zone", name: "Zone", required: true } },
  start: function (api) {
    if (api.state.get("poison")) throw new Error("poisoned");
    api.state.set("n", 1);
  },
});
"#;

#[test]
fn a_start_that_throws_leaves_the_kept_state_for_the_next_try() {
    let mut rig = Rig::new();
    let g = rig.garage();
    rig.home
        .load_script_recipe(POISONED, Arc::new(SystemRuntimes), clock())
        .unwrap();
    let (status, body) = rig.post(
        "/api/v1/recipe-instances",
        json!({"recipeId": "poisoned", "params": {"zone": g.zone}}),
    );
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_str().unwrap().to_string();
    let storage = stopped(&mut rig);
    let kept = json!([{"id": id, "state": {"poison": true, "n": 4}, "log": []}]);
    storage
        .files
        .borrow_mut()
        .insert(RECIPE_STATE_FILE.into(), kept.to_string());
    let mut rig = Rig::new();
    rig.home = load_home(&&storage, T0).unwrap();
    rig.home
        .load_script_recipe(POISONED, Arc::new(SystemRuntimes), clock())
        .unwrap();
    rig.home.start_recipes(rig.now, rig.now);
    assert!(
        !rig.home
            .recipes()
            .is_running(&solite_core::devices::Id::parse(&id).unwrap())
    );
    // The failed start is logged, and what is written next still holds the state.
    let again = stopped(&mut rig);
    let text = again
        .files
        .borrow()
        .get(RECIPE_STATE_FILE)
        .cloned()
        .unwrap();
    let file: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(file[0]["state"], json!({"poison": true, "n": 4}));
}
