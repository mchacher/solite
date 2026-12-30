//! `schedule-on-off`, Sowel's recipe 2.0.3 (served as 2.0.4) as the script `recipes/scripts/schedule-on-off.js`
//! (spec 055): its info (pinned from Sowel's source), Sowel's validation texts, the windows in the
//! home's time zone (one across midnight), a boundary that follows the sun and its re-arm the next
//! day, a sun that is not known, and the memory of 4 instances.
//!
//! These tests need the `script-recipes` feature (the host program turns it on, so
//! `cargo test --workspace` runs them).

mod mem_storage;
mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use solite_core::devices::Id;
use solite_core::engine::{RECIPE_STATE_FILE, Saver, load_home};
use solite_core::home::Home;
use solite_core::radio::zcl::Command;
use solite_core::recipes::locked_host::Exclusive;
use solite_core::recipes::native::{NativeHost, RecipeName};
use solite_core::recipes::script::{
    NewRuntime, SCRIPT_MEMORY_LIMIT, ScriptRecipe, ScriptRuntimes, SystemRuntimes,
};
use solite_core::recipes::{MAX_INSTANCES_PER_SCRIPT, ScriptClock};
use solite_recipe_sdk::{Clock, Recipe};
use support::*;

const SCRIPT: &str = include_str!("../../../recipes/scripts/schedule-on-off.js");
const SECOND: u64 = 1000;
const BASE: &str = "/api/v1/recipe-instances";
const GHOST: &str = "11111111-2222-4333-8444-555555555555";
/// 2026-11-21 00:00:00 UTC.
const MIDNIGHT: u64 = T0 - (9 * HOUR + 12 * MINUTE + 3 * SECOND + 120);

/// The instant of a Paris time of the day (an hour ahead of UTC in November), on the 21st; hours
/// from 1 to 23.
fn paris(hour: u64, minute: u64) -> u64 {
    MIDNIGHT + (hour - 1) * HOUR + minute * MINUTE
}

struct World {
    rig: Rig,
    g: Garage,
}

impl World {
    /// The garage, the script loaded, the home in Paris; `located` gives it its coordinates (so
    /// that the sun is known).
    fn new(now: u64, located: bool) -> World {
        let mut rig = Rig::new();
        rig.now = now;
        let g = rig.garage();
        let clock: ScriptClock = Arc::new(|| 0);
        rig.load_script(SCRIPT, Arc::new(SystemRuntimes), clock)
            .unwrap();
        let mut settings = json!({"home.timezone": "Europe/Paris"});
        if located {
            settings["home.latitude"] = json!("48.8566");
            settings["home.longitude"] = json!("2.3522");
        }
        let (status, _) = rig.put("/api/v1/settings", settings);
        assert_eq!(status, 200);
        rig.sent();
        World { rig, g }
    }

    fn create(&mut self, params: Value) -> (u16, Value) {
        self.rig.post(
            BASE,
            json!({"recipeId": "schedule-on-off", "params": params}),
        )
    }

    fn start(&mut self, extra: Value) -> String {
        let mut params = json!({"zone": self.g.zone, "equipments": [self.g.light]});
        for (key, value) in extra.as_object().unwrap() {
            params[key] = value.clone();
        }
        let (status, body) = self.create(params);
        assert_eq!(status, 201, "{body}");
        body["id"].as_str().unwrap().to_string()
    }

    /// Time moves to `at` (a turn at the end, a second after).
    fn go(&mut self, at: u64) {
        self.rig.now = at;
        self.rig.advance(SECOND);
    }

    fn sent(&mut self) -> Vec<Command> {
        self.rig.sent()
    }

    fn state(&mut self, id: &str) -> Value {
        self.rig.state(id)
    }

    fn log(&mut self, id: &str) -> String {
        self.rig.messages(id).join("\n")
    }
}

fn refused(w: &mut World, params: Value) -> (u16, String) {
    let (status, body) = w.create(params);
    (status, body["error"].as_str().unwrap_or("").to_string())
}

fn invalid(message: &str) -> (u16, String) {
    (400, format!("Invalid params: {message}"))
}

// ---- info ----

#[test]
fn the_recipe_is_served_with_sowels_info_byte_for_byte() {
    let mut w = World::new(T0, false);
    let response = w.rig.raw("GET", "/api/v1/recipes/schedule-on-off", "");
    assert_eq!(response.status, 200);
    assert_eq!(
        response.body.unwrap(),
        include_str!("pinned/recipe_schedule_on_off.json")
    );
}

#[test]
fn the_list_of_recipes_holds_the_same_info_as_the_single_answer() {
    let mut w = World::new(T0, false);
    let (status, list) = w.rig.get("/api/v1/recipes");
    assert_eq!(status, 200);
    let pinned: Value =
        serde_json::from_str(include_str!("pinned/recipe_schedule_on_off.json")).unwrap();
    let entry = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "schedule-on-off")
        .unwrap();
    assert_eq!(entry, &pinned);
}

// ---- validation ----

#[test]
fn every_refused_setting_answers_sowels_text_in_sowels_order() {
    let mut w = World::new(T0, false);
    let (zone, light) = (w.g.zone.clone(), w.g.light.clone());
    let ok = json!({"zone": zone, "equipments": [light], "slot1_start_time": "08:00", "slot1_end_time": "09:00"});
    let with = |extra: Value| {
        let mut params = ok.clone();
        for (key, value) in extra.as_object().unwrap() {
            params[key] = value.clone();
        }
        params
    };
    let cases: Vec<(Value, String)> = vec![
        (json!({}), "Zone is required".into()),
        (
            json!({"zone": zone}),
            "At least one equipment is required".into(),
        ),
        (
            json!({"zone": zone, "equipments": []}),
            "At least one equipment is required".into(),
        ),
        (
            json!({"zone": zone, "equipments": [light]}),
            "Slot 1 start and end are required (a fixed time, or sunrise/sunset)".into(),
        ),
        (
            with(json!({"slot1_end_time": "9h"})),
            "Slot 1 start and end are required (a fixed time, or sunrise/sunset)".into(),
        ),
        (
            with(json!({"slot1_start_time": "24:00"})),
            "Slot 1 start and end are required (a fixed time, or sunrise/sunset)".into(),
        ),
        (
            with(json!({"slot2_start_time": "10:00"})),
            "Slot 2 start and end must both be set".into(),
        ),
        (
            with(json!({"slot3_end_kind": "sunset"})),
            "Slot 3 start and end must both be set".into(),
        ),
    ];
    for (params, message) in cases {
        assert_eq!(
            refused(&mut w, params.clone()),
            invalid(&message),
            "{params}"
        );
    }
    // A slot 2 with both ends, and a sun window in slot 1, are accepted.
    let (status, body) = w.create(with(
        json!({"slot2_start_time": "10:00", "slot2_end_time": "11:00"}),
    ));
    assert_eq!(status, 201, "{body}");
    let (status, body) = w.create(json!({
        "zone": zone, "equipments": [light],
        "slot1_start_kind": "sunrise", "slot1_start_offset": -30,
        "slot1_end_kind": "sunset",
    }));
    assert_eq!(status, 201, "{body}");
    // The host's own checks of the slots: an offset beyond 180, an unknown kind, an unknown id.
    assert_eq!(
        refused(
            &mut w,
            with(json!({"slot1_start_kind": "sunrise", "slot1_start_offset": 181}))
        ),
        invalid("slot1_start_offset must be a number between -180 and 180")
    );
    assert_eq!(
        refused(&mut w, with(json!({"slot1_start_kind": "noon"}))),
        invalid("slot1_start_kind must be one of time, sunrise, sunset")
    );
    assert_eq!(refused(&mut w, with(json!({"equipments": [GHOST]}))).0, 400);
}

// ---- behaviour ----

#[test]
fn a_window_switches_on_and_off_at_the_homes_local_times() {
    // 08:00 to 09:30 in Paris is 07:00 to 08:30 UTC.
    let mut w = World::new(MIDNIGHT + 5 * HOUR, false);
    let id = w.start(json!({"slot1_start_time": "08:00", "slot1_end_time": "09:30"}));
    let state = w.state(&id);
    assert_eq!(state["status"], "idle");
    assert_eq!(state["nextStart"], "08:00");
    assert_eq!(state["nextEnd"], "09:30");
    assert!(
        w.log(&id)
            .contains("Recette démarrée : 1 équipement(s), 1 créneau(x) [08:00 → 09:30]")
    );
    w.go(paris(7, 59));
    assert_eq!(w.sent(), vec![]);
    w.go(paris(8, 0));
    assert_eq!(w.sent(), vec![Command::On]);
    let state = w.state(&id);
    assert_eq!(state["status"], "running");
    assert_eq!(state["currentSlot"], "08:00 → 09:30");
    assert!(w.log(&id).contains("Marche créneau 08:00 → 09:30"));
    w.go(paris(9, 30));
    assert_eq!(w.sent(), vec![Command::Off]);
    let state = w.state(&id);
    assert_eq!(state["status"], "idle");
    assert_eq!(state["currentSlot"], Value::Null);
    assert!(w.log(&id).contains("Arrêt créneau 08:00 → 09:30"));
    // The next day, the same.
    w.go(paris(8, 0) + 24 * HOUR);
    assert_eq!(w.sent(), vec![Command::On]);
}

#[test]
fn a_window_across_midnight_switches_on_in_the_evening_and_off_in_the_morning() {
    let mut w = World::new(MIDNIGHT + 12 * HOUR, false);
    let id = w.start(json!({"slot1_start_time": "22:00", "slot1_end_time": "06:00"}));
    w.go(paris(22, 0));
    assert_eq!(w.sent(), vec![Command::On]);
    // Next day, 06:00 Paris is 05:00 UTC.
    w.go(MIDNIGHT + 24 * HOUR + 5 * HOUR);
    assert_eq!(w.sent(), vec![Command::Off]);
    assert!(w.log(&id).contains("Arrêt créneau 22:00 → 06:00"));
}

#[test]
fn a_boundary_that_follows_the_sun_fires_at_the_sun_time_with_its_offset_and_the_next_day() {
    let mut w = World::new(MIDNIGHT + 12 * HOUR, true);
    let id = w.start(json!({
        "slot1_start_kind": "sunset", "slot1_start_offset": -15,
        "slot1_end_time": "23:00",
    }));
    let state = w.state(&id);
    let next = state["nextStart"].as_str().unwrap().to_string();
    // Sunset in Paris on the 21st of November is about 16:56: minus 15 minutes.
    assert!(next.starts_with("16:") || next.starts_with("17:"), "{next}");
    assert!(w.log(&id).contains("coucher -15min → 23:00"));
    let at = |day: u64, time: &str| {
        let h: u64 = time[..2].parse().unwrap();
        let m: u64 = time[3..].parse().unwrap();
        paris(h, m) + day * 24 * HOUR
    };
    w.go(at(0, &next) - 2 * MINUTE);
    assert_eq!(w.sent(), vec![]);
    w.go(at(0, &next));
    assert_eq!(w.sent(), vec![Command::On]);
    // After midnight the sun's time of the new day is read again.
    w.go(MIDNIGHT + 23 * HOUR + MINUTE); // 00:01 on the 22nd in Paris
    assert_eq!(w.sent(), vec![Command::Off], "23:00");
    let next2 = w.state(&id)["nextStart"].as_str().unwrap().to_string();
    w.go(at(1, &next2));
    assert_eq!(
        w.sent(),
        vec![Command::On],
        "the sun's time of the next day"
    );
}

#[test]
fn without_the_sun_a_sun_boundary_is_skipped_with_a_warning() {
    let mut w = World::new(MIDNIGHT + 12 * HOUR, false);
    let id = w.start(json!({"slot1_start_kind": "sunrise", "slot1_end_time": "23:00"}));
    assert_eq!(w.state(&id)["nextStart"], Value::Null);
    assert!(
        w.log(&id)
            .contains("Créneau 1 : lever indisponible aujourd'hui, borne ignorée")
    );
    w.go(paris(23, 0));
    assert_eq!(w.sent(), vec![Command::Off]);
}

// ---- a restart, a power cut, a stop ----

/// Saves the home as a saver does (`stopping`: a clean stop, else a plain turn of the loop, after
/// the definitions' delay).
fn save(w: &mut World, saver: &mut Saver<&mem_storage::MemStorage>, at: u64, stopping: bool) {
    let home = std::sync::Mutex::new(std::mem::replace(&mut w.rig.home, Home::new(T0)));
    saver.tick(&home, at, stopping).unwrap();
    w.rig.home = home.into_inner().unwrap();
}

/// The box restarted at `at` from what `storage` holds.
fn restarted(w: World, storage: &mem_storage::MemStorage, at: u64) -> World {
    let mut rig = Rig::new();
    rig.now = at;
    rig.home = load_home(&storage, at).unwrap();
    let clock: ScriptClock = Arc::new(|| 0);
    rig.load_script(SCRIPT, Arc::new(SystemRuntimes), clock)
        .unwrap();
    rig.start_recipes();
    World { rig, g: w.g }
}

/// A clean stop now, then the box back at `at`. One `storage` per box: what a stop does not
/// change stays on it.
fn stopped_and_back(mut w: World, storage: &mem_storage::MemStorage, at: u64) -> World {
    let now = w.rig.now;
    save(&mut w, &mut Saver::new(storage, T0), now, true);
    restarted(w, storage, at)
}

/// A window from 08:00 to 09:30, open, its ON sent.
fn running() -> (World, String) {
    let mut w = World::new(MIDNIGHT + 5 * HOUR, false);
    let id = w.start(json!({"slot1_start_time": "08:00", "slot1_end_time": "09:30"}));
    w.go(paris(8, 0));
    assert_eq!(w.sent(), vec![Command::On]);
    (w, id)
}

#[test]
fn a_window_whose_end_passed_while_the_box_was_off_is_switched_off_once_at_start() {
    let storage = mem_storage::MemStorage::default();
    let (w, id) = running();
    let mut w = stopped_and_back(w, &storage, paris(10, 0));
    w.rig.advance(SECOND);
    assert_eq!(w.sent(), vec![Command::Off]);
    assert_eq!(w.state(&id)["status"], "idle");
    assert!(w.log(&id).contains("Fin de créneau manquée : arrêt"));
    // Once: the next restart says nothing.
    let mut w = stopped_and_back(w, &storage, paris(11, 0));
    assert_eq!(w.sent(), vec![]);
}

#[test]
fn a_restart_inside_the_window_changes_nothing_and_the_window_stays_running() {
    let storage = mem_storage::MemStorage::default();
    let (w, id) = running();
    let mut w = stopped_and_back(w, &storage, paris(8, 30));
    assert_eq!(w.sent(), vec![]);
    assert_eq!(w.state(&id)["status"], "running");
    assert_eq!(w.state(&id)["currentSlot"], "08:00 → 09:30");
    // A second cut, past the end this time.
    let mut w = stopped_and_back(w, &storage, paris(10, 0));
    assert_eq!(w.sent(), vec![Command::Off]);
}

#[test]
fn a_window_across_midnight_is_in_progress_after_midnight_and_over_after_its_end() {
    let storage = mem_storage::MemStorage::default();
    let mut w = World::new(MIDNIGHT + 12 * HOUR, false);
    w.start(json!({"slot1_start_time": "22:00", "slot1_end_time": "06:00"}));
    w.go(paris(22, 0));
    assert_eq!(w.sent(), vec![Command::On]);
    // 01:00 in Paris on the 22nd.
    let mut w = stopped_and_back(w, &storage, MIDNIGHT + 24 * HOUR);
    assert_eq!(w.sent(), vec![]);
    let mut w = stopped_and_back(w, &storage, paris(7, 0) + 24 * HOUR);
    assert_eq!(w.sent(), vec![Command::Off]);
}

#[test]
fn without_a_clock_the_window_is_judged_when_the_clock_comes() {
    for (at, sent) in [(paris(10, 0), vec![Command::Off]), (paris(8, 30), vec![])] {
        let storage = mem_storage::MemStorage::default();
        let (w, id) = running();
        let mut w = stopped_and_back(w, &storage, 1000);
        for _ in 0..10 {
            w.rig.advance(MINUTE);
        }
        assert_eq!(w.sent(), vec![], "no clock, no order");
        assert_eq!(w.state(&id)["status"], "running", "nothing is lost");
        // Cut again before the clock ever came: still not lost.
        let mut w = stopped_and_back(w, &storage, 1000);
        assert_eq!(w.state(&id)["status"], "running");
        w.rig.now = at;
        w.rig.advance(SECOND);
        w.rig.advance(10 * SECOND);
        assert_eq!(w.sent(), sent, "{at}");
    }
}

#[test]
fn a_sun_boundary_of_a_box_started_without_a_clock_fires_once_the_clock_comes() {
    let storage = mem_storage::MemStorage::default();
    let mut w = World::new(MIDNIGHT + 12 * HOUR, true);
    let id = w.start(json!({"slot1_start_kind": "sunset", "slot1_end_time": "23:00"}));
    let mut w = stopped_and_back(w, &storage, 1000);
    assert!(!w.log(&id).contains("indisponible"), "{}", w.log(&id));
    w.rig.now = MIDNIGHT + 13 * HOUR;
    w.rig.advance(SECOND);
    w.rig.advance(10 * SECOND);
    assert_ne!(w.state(&id)["nextStart"], Value::Null);
    w.go(MIDNIGHT + 19 * HOUR);
    assert_eq!(w.sent(), vec![Command::On]);
}

#[test]
fn an_end_moved_to_a_time_already_past_switches_off() {
    let (mut w, id) = running();
    w.go(paris(8, 30));
    let params = json!({
        "zone": w.g.zone, "equipments": [w.g.light],
        "slot1_start_time": "08:00", "slot1_end_time": "08:15",
    });
    let (status, body) = w
        .rig
        .put(&format!("{BASE}/{id}"), json!({"params": params}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(w.sent(), vec![Command::Off]);
}

/// A window from 10:00 to 11:00, open, its ON sent.
fn running_at_ten(w: &mut World) -> String {
    let id = w.start(json!({"slot1_start_time": "10:00", "slot1_end_time": "11:00"}));
    w.go(paris(10, 0));
    assert_eq!(w.sent(), vec![Command::On]);
    id
}

#[test]
fn a_mode_that_stops_the_instance_and_one_that_enables_it_hours_later_send_nothing_of_its_own() {
    let mut w = World::new(MIDNIGHT + 5 * HOUR, false);
    w.rig
        .home
        .set_impact_storage(Arc::new(SharedFiles::default()));
    let id = running_at_ten(&mut w);
    let mut modes = Vec::new();
    for (name, on) in [("Away", false), ("Evening", true)] {
        let (status, body) = w.rig.post("/api/v1/modes", json!({"name": name}));
        assert_eq!(status, 201, "{body}");
        let mode = body["id"].as_str().unwrap().to_string();
        let (status, body) = w.rig.put(
            &format!("/api/v1/modes/{mode}/impacts/{}", w.g.zone),
            json!({"actions": [
                {"type": "order", "equipmentId": w.g.light, "orderAlias": "state", "value": on},
                {"type": "recipe_toggle", "instanceId": id, "enabled": on},
            ]}),
        );
        assert_eq!(status, 200, "{body}");
        modes.push(mode);
    }
    let activate = |w: &mut World, mode: &str, at: u64| {
        w.go(at);
        let (status, _) = w
            .rig
            .post(&format!("/api/v1/modes/{mode}/activate"), json!({}));
        assert_eq!(status, 200);
        w.rig.advance(SECOND);
        w.sent()
    };
    assert_eq!(
        activate(&mut w, &modes[0], paris(10, 22)),
        vec![Command::Off]
    );
    assert_eq!(
        activate(&mut w, &modes[1], paris(18, 22)),
        vec![Command::On]
    );
}

#[test]
fn a_person_who_enables_a_stopped_instance_days_later_gets_no_order() {
    for stopped_cleanly in [true, false] {
        let storage = mem_storage::MemStorage::default();
        let mut w = World::new(MIDNIGHT + 5 * HOUR, false);
        let id = running_at_ten(&mut w);
        let mut saver = Saver::new(&storage, w.rig.now);
        let now = w.rig.now;
        for s in 0..5 {
            save(&mut w, &mut saver, now + s * SECOND, false);
        }
        w.go(paris(10, 30));
        let (status, _) = w.rig.post(&format!("{BASE}/{id}/disable"), json!({}));
        assert_eq!(status, 200);
        let now = w.rig.now;
        for s in 0..5 {
            save(
                &mut w,
                &mut saver,
                now + s * SECOND,
                stopped_cleanly && s == 4,
            );
        }
        let mut w = restarted(w, &storage, paris(20, 0) + 10 * 24 * HOUR);
        let (status, _) = w.rig.post(&format!("{BASE}/{id}/enable"), json!({}));
        assert_eq!(status, 200);
        assert_eq!(w.sent(), vec![], "clean stop: {stopped_cleanly}");
        assert_eq!(w.state(&id)["status"], "idle");
    }
}

#[test]
fn a_power_cut_right_after_a_disable_leaves_no_running_window_in_the_file() {
    let storage = mem_storage::MemStorage::default();
    let mut w = World::new(MIDNIGHT + 5 * HOUR, false);
    let id = running_at_ten(&mut w);
    let now = w.rig.now;
    save(&mut w, &mut Saver::new(&storage, T0), now, true);
    let before = storage.text(RECIPE_STATE_FILE).unwrap();
    assert!(before.contains("running"));
    let (status, _) = w.rig.post(&format!("{BASE}/{id}/disable"), json!({}));
    assert_eq!(status, 200);
    save(&mut w, &mut Saver::new(&storage, T0), now, true);
    // The disable reached the definitions, not yet the state file.
    storage
        .files
        .borrow_mut()
        .insert(RECIPE_STATE_FILE.into(), before);
    let mut w = restarted(w, &storage, now + HOUR);
    assert!(w.rig.home.recipe_state_unsaved(), "to write again");
    let now = w.rig.now;
    save(&mut w, &mut Saver::new(&storage, T0), now, true);
    let after = storage.text(RECIPE_STATE_FILE).unwrap();
    assert!(!after.contains("running"), "{after}");
}

#[test]
fn a_clock_that_comes_just_before_a_start_keeps_the_sunset_end_of_the_day() {
    let storage = mem_storage::MemStorage::default();
    let mut w = World::new(MIDNIGHT + 5 * HOUR, true);
    w.start(json!({"slot1_start_time": "08:00", "slot1_end_kind": "sunset"}));
    let mut w = stopped_and_back(w, &storage, 1000);
    // The clock comes 2 s before the start, between two of the waits for it.
    w.rig.step_all_at(2000, paris(8, 0) - 2 * SECOND);
    w.rig.step_all_at(4000, paris(8, 0));
    assert_eq!(w.sent(), vec![Command::On]);
    w.go(MIDNIGHT + 19 * HOUR);
    assert_eq!(w.sent(), vec![Command::Off]);
}

/// A second on/off equipment of the garage.
fn second(w: &mut World) -> String {
    let device = w.rig.relay(0x7A);
    let zone = w.g.zone.clone();
    w.rig.equipment("Pump", "switch", &zone, &[&device])
}

/// The ids of the equipments ordered since the last call.
fn ordered(w: &mut World) -> Vec<String> {
    let mut ids = Vec::new();
    while let Some(order) = w.rig.home.orders().take(w.rig.now) {
        ids.push(order.request.equipment.to_string());
    }
    ids
}

#[test]
fn the_missed_end_reaches_only_what_the_window_switched_on_and_is_still_listed() {
    // (switched on, listed after the edit, what gets the OFF): indexes of light and pump.
    for (before, after, off) in [
        (vec![0], vec![1], vec![]),
        (vec![0, 1], vec![0], vec![0]),
        (vec![0], vec![0, 1], vec![0]),
    ] {
        let mut w = World::new(MIDNIGHT + 5 * HOUR, false);
        let all = [w.g.light.clone(), second(&mut w)];
        let pick = |list: &[usize]| list.iter().map(|i| all[*i].clone()).collect::<Vec<_>>();
        let id = w.start(json!({
            "equipments": pick(&before),
            "slot1_start_time": "08:00", "slot1_end_time": "09:30",
        }));
        w.go(paris(8, 0));
        assert_eq!(ordered(&mut w), pick(&before));
        w.go(paris(8, 30));
        let params = json!({
            "zone": w.g.zone, "equipments": pick(&after),
            "slot1_start_time": "08:00", "slot1_end_time": "08:15",
        });
        let (status, body) = w
            .rig
            .put(&format!("{BASE}/{id}"), json!({"params": params}));
        assert_eq!(status, 200, "{body}");
        assert_eq!(ordered(&mut w), pick(&off), "{before:?} then {after:?}");
        assert_eq!(w.state(&id)["status"], "idle");
    }
}

#[test]
fn a_state_of_the_older_script_names_no_equipment_and_the_listed_ones_get_the_off() {
    let storage = mem_storage::MemStorage::default();
    let (mut w, _) = running();
    let now = w.rig.now;
    save(&mut w, &mut Saver::new(&storage, T0), now, true);
    let text = storage.text(RECIPE_STATE_FILE).unwrap();
    let older = text.replace(&format!(r#","switched":"{}""#, &w.g.light[..8]), "");
    assert_ne!(older, text);
    storage
        .files
        .borrow_mut()
        .insert(RECIPE_STATE_FILE.to_string(), older);
    let mut w = restarted(w, &storage, paris(10, 0));
    assert_eq!(w.sent(), vec![Command::Off]);
}

#[test]
fn a_power_cut_just_after_the_window_opens_does_not_lose_it() {
    let storage = mem_storage::MemStorage::default();
    let mut w = World::new(MIDNIGHT + 5 * HOUR, false);
    w.start(json!({"slot1_start_time": "08:00", "slot1_end_time": "09:30"}));
    let mut saver = Saver::new(&storage, w.rig.now);
    // The state file was written 20 minutes before the window opens.
    let before = paris(7, 40);
    w.go(before);
    for s in 0..5 {
        save(&mut w, &mut saver, before + s * SECOND, false);
    }
    w.go(paris(8, 0));
    assert_eq!(w.sent(), vec![Command::On]);
    for s in 0..5 {
        save(&mut w, &mut saver, paris(8, 0) + s * SECOND, false);
    }
    let mut w = restarted(w, &storage, paris(10, 0));
    assert_eq!(w.sent(), vec![Command::Off]);
}

// ---- no clock (no Internet) ----

#[test]
fn an_instance_with_times_of_day_says_once_that_the_clock_is_not_set_and_when_it_comes() {
    let mut w = World::new(1000, false);
    let id = w.start(json!({"slot1_start_time": "08:00", "slot1_end_time": "09:30"}));
    let unset = "The clock is not set: times of day wait for it";
    let set = "The clock is set: times of day are followed again";
    assert_eq!(w.log(&id).matches(unset).count(), 1, "{}", w.log(&id));
    // A restart of the instance says nothing more.
    let params = json!({
        "zone": w.g.zone, "equipments": [w.g.light],
        "slot1_start_time": "08:00", "slot1_end_time": "09:45",
    });
    let (status, body) = w
        .rig
        .put(&format!("{BASE}/{id}"), json!({"params": params}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(w.log(&id).matches(unset).count(), 1);
    assert_eq!(w.log(&id).matches(set).count(), 0);
    for at in [paris(7, 0), paris(7, 1)] {
        w.rig.home.observe_wall(at);
        w.go(at);
    }
    assert_eq!(w.log(&id).matches(set).count(), 1, "{}", w.log(&id));
}

// ---- limits ----

/// A roomy limit: the Mac counts with 64-bit pointers, the box's figure is measured in QEMU.
struct Roomy;

impl ScriptRuntimes for Roomy {
    fn new_runtime(&self) -> Result<NewRuntime, String> {
        SystemRuntimes.new_runtime()
    }

    fn memory_limit(&self) -> usize {
        1024 * 1024
    }
}

#[test]
fn four_instances_of_the_script_stay_within_its_memory() {
    let w = World::new(MIDNIGHT + 12 * HOUR, true);
    let runtimes: Arc<dyn ScriptRuntimes> = Arc::new(Roomy);
    let clock: ScriptClock = Arc::new(|| 0);
    let (mut recipe, _) = ScriptRecipe::load(SCRIPT, &runtimes, &clock).unwrap();
    let names = RecipeName {
        id: "schedule-on-off".into(),
        name: "Schedule On/Off".into(),
    };
    let clock = Clock {
        mono: w.rig.now,
        wall: w.rig.now,
    };
    // Three windows, six boundaries, all settings used.
    let params = json!({
        "zone": w.g.zone, "equipments": [w.g.light],
        "slot1_start_kind": "sunrise", "slot1_start_offset": -30, "slot1_end_kind": "sunset", "slot1_end_offset": 15,
        "slot2_start_kind": "time", "slot2_start_time": "12:00", "slot2_end_kind": "time", "slot2_end_time": "13:00",
        "slot3_start_kind": "time", "slot3_start_time": "20:00", "slot3_end_kind": "time", "slot3_end_time": "23:30",
    });
    let empty = recipe.held_bytes();
    let host = NativeHost::new(&w.rig.home, Id::ROOT_ZONE, &names, clock.mono, clock.wall);
    for handle in 0..MAX_INSTANCES_PER_SCRIPT as u32 {
        recipe.start(&host, handle, &params, clock).unwrap();
    }
    assert_eq!(recipe.instance_count(), MAX_INSTANCES_PER_SCRIPT);
    // Every boundary fires once over a day.
    for step in 1..=4u64 {
        let clock = Clock {
            mono: clock.mono + step * 7 * HOUR,
            wall: clock.wall + step * 7 * HOUR,
        };
        let host = NativeHost::new(&w.rig.home, Id::ROOT_ZONE, &names, clock.mono, clock.wall);
        for handle in 0..MAX_INSTANCES_PER_SCRIPT as u32 {
            recipe.tick(&host, handle, clock).unwrap();
        }
    }
    let held = recipe.held_bytes();
    println!(
        "schedule-on-off: {} bytes of source, {empty} bytes loaded, {held} bytes with {MAX_INSTANCES_PER_SCRIPT} instances (the box's limit is {SCRIPT_MEMORY_LIMIT})",
        SCRIPT.len()
    );
    assert!(SCRIPT.len() < 32 * 1024, "{}", SCRIPT.len());
    assert!(held < SCRIPT_MEMORY_LIMIT, "{held}");
}

#[test]
fn a_recipe_uninstalled_during_its_window_and_installed_days_later_sends_nothing() {
    let (mut w, id) = running();
    assert!(
        w.rig
            .home
            .unload_script_recipe(w.rig.task.runners_mut(), "schedule-on-off")
    );
    w.go(paris(20, 0) + 10 * 24 * HOUR);
    let clock: ScriptClock = Arc::new(|| 0);
    w.rig
        .load_script(SCRIPT, Arc::new(SystemRuntimes), clock)
        .unwrap();
    // The install's last step starts the enabled instances it finds.
    let now = w.rig.now;
    let home = Exclusive::new(&mut w.rig.home);
    w.rig.task.install_commit(&home, "schedule-on-off", now);
    w.rig.settle();
    assert_eq!(w.state(&id)["status"], "idle");
    assert_eq!(w.sent(), vec![]);
}
