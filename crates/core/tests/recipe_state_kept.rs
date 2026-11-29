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
    assert!(quiet <= writes + 1, "{quiet} after {writes}");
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
