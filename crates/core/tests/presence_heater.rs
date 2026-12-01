//! `presence-heater`, Sowel's recipe 1.0.1 as the script `recipes/scripts/presence-heater.js`
//! (spec 084): its info (pinned from Sowel's source), Sowel's validation texts, the heaters' relay
//! by the zone's presence (fil pilote: relay off = comfort, on = eco), the eco timeout, the night
//! window across midnight, the maximum comfort duration, the manual override, the clock not set,
//! and the memory of 4 instances.
//!
//! These tests need the `script-recipes` feature (the host program turns it on, so
//! `cargo test --workspace` runs them).

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use solite_core::devices::Id;
use solite_core::radio::zcl::Command;
use solite_core::recipes::native::{NativeHost, RecipeName};
use solite_core::recipes::script::{
    NewRuntime, SCRIPT_MEMORY_LIMIT, ScriptRecipe, ScriptRuntimes, SystemRuntimes,
};
use solite_core::recipes::{MAX_INSTANCES_PER_SCRIPT, ScriptClock};
use solite_recipe_sdk::{Clock, Event, EventValue, Recipe};
use support::*;

const SCRIPT: &str = include_str!("../../../recipes/scripts/presence-heater.js");
const SECOND: u64 = 1000;
const BASE: &str = "/api/v1/recipe-instances";
const GHOST: &str = "11111111-2222-4333-8444-555555555555";
const HEATER_A: u8 = 0x61;
const HEATER_B: u8 = 0x62;
/// 2026-11-21 00:00:00 UTC, a Saturday.
const MIDNIGHT: u64 = T0 - (9 * HOUR + 12 * MINUTE + 3 * SECOND + 120);

/// The instant of a Paris time of the day (an hour ahead of UTC in November), `day` days after
/// Saturday the 21st; hours from 1 to 23.
fn paris(day: u64, hour: u64, minute: u64) -> u64 {
    MIDNIGHT + day * 24 * HOUR + (hour - 1) * HOUR + minute * MINUTE
}

struct World {
    rig: Rig,
    g: Garage,
    heater: String,
    second: String,
}

impl World {
    /// The garage with two relays in `heater` equipments beside its motion sensor; the script
    /// loaded; the home in Paris.
    fn new(now: u64) -> World {
        let mut rig = Rig::new();
        rig.now = now;
        let g = rig.garage();
        let clock: ScriptClock = Arc::new(|| 0);
        rig.home
            .load_script_recipe(SCRIPT, Arc::new(SystemRuntimes), clock)
            .unwrap();
        let (status, _) = rig.put("/api/v1/settings", json!({"home.timezone": "Europe/Paris"}));
        assert_eq!(status, 200);
        let a = rig.relay(HEATER_A);
        let heater = rig.equipment("Heater", "heater", &g.zone, &[&a]);
        let b = rig.relay(HEATER_B);
        let second = rig.equipment("Second heater", "heater", &g.zone, &[&b]);
        rig.report(&state(HEATER_A, true));
        rig.report(&state(HEATER_B, true));
        rig.sent();
        World {
            rig,
            g,
            heater,
            second,
        }
    }

    fn create(&mut self, params: Value) -> (u16, Value) {
        self.rig.post(
            BASE,
            json!({"recipeId": "presence-heater", "params": params}),
        )
    }

    fn start(&mut self, extra: Value) -> String {
        let mut params = json!({
            "zone": self.g.zone,
            "heaters": [self.heater],
            "timeout": "10m",
        });
        for (key, value) in extra.as_object().unwrap() {
            params[key] = value.clone();
        }
        let (status, body) = self.create(params);
        assert_eq!(status, 201, "{body}");
        body["id"].as_str().unwrap().to_string()
    }

    fn motion(&mut self, on: bool) {
        self.rig.report(&motion(PIR, on));
    }

    /// Time moves to `at` (a turn at the end, a second after).
    fn go(&mut self, at: u64) {
        self.rig.now = at;
        self.rig.advance(SECOND);
    }

    fn sent(&mut self) -> Vec<Command> {
        self.rig.sent()
    }

    /// The commands sent while a minute passes, in steps of 15 s (the night check runs every
    /// minute, and a queued order is not kept for long).
    fn minute(&mut self) -> Vec<Command> {
        let mut sent = Vec::new();
        for _ in 0..4 {
            self.rig.advance(15 * SECOND);
            sent.extend(self.sent());
        }
        sent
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

const COMFORT: [Command; 1] = [Command::Off];
const ECO: [Command; 1] = [Command::On];

// ---- info ----

#[test]
fn the_recipe_is_served_with_sowels_info_byte_for_byte() {
    let mut w = World::new(T0);
    let response = w.rig.raw("GET", "/api/v1/recipes/presence-heater", "");
    assert_eq!(response.status, 200);
    assert_eq!(
        response.body.unwrap(),
        include_str!("pinned/recipe_presence_heater.json")
    );
}

// ---- validation ----

#[test]
fn every_refused_setting_answers_sowels_text_in_sowels_order() {
    let mut w = World::new(T0);
    let (zone, heater) = (w.g.zone.clone(), w.heater.clone());
    let bare = w.rig.equipment("Bare", "heater", &zone, &[]);
    let light = w.g.light.clone();
    let ok = json!({"zone": zone, "heaters": [heater]});
    let with = |extra: Value| {
        let mut params = ok.clone();
        for (key, value) in extra.as_object().unwrap() {
            params[key] = value.clone();
        }
        params
    };
    let cases: Vec<(Value, String)> = vec![
        (json!({}), "Zone parameter is required".into()),
        (json!({"zone": GHOST}), format!("Zone not found: {GHOST}")),
        (
            json!({"zone": zone}),
            "At least one heater is required".into(),
        ),
        (
            json!({"zone": zone, "heaters": []}),
            "At least one heater is required".into(),
        ),
        (
            json!({"zone": zone, "heaters": [GHOST]}),
            format!("Heater equipment not found: {GHOST}"),
        ),
        (
            json!({"zone": zone, "heaters": [light]}),
            "Equipment \"Garage light\" is not a heater".into(),
        ),
        (
            json!({"zone": zone, "heaters": [bare]}),
            "Heater \"Bare\" has no \"state\" order binding".into(),
        ),
        (
            with(json!({"timeout": "soon"})),
            "Invalid duration format: soon. Use e.g. \"10m\", \"30s\", \"1h\"".into(),
        ),
        (
            with(json!({"nightStart": "22:00"})),
            "nightStart and nightEnd must both be provided or both omitted".into(),
        ),
        (
            with(json!({"nightEnd": "06:00"})),
            "nightStart and nightEnd must both be provided or both omitted".into(),
        ),
        (
            with(json!({"nightStart": "9:00", "nightEnd": "06:00"})),
            "nightStart must be in HH:MM format".into(),
        ),
        (
            with(json!({"nightStart": "22:00", "nightEnd": "6h"})),
            "nightEnd must be in HH:MM format".into(),
        ),
        (
            with(json!({"maxOnDuration": "long"})),
            "Invalid duration format: long. Use e.g. \"10m\", \"30s\", \"1h\"".into(),
        ),
    ];
    for (params, message) in cases {
        assert_eq!(
            refused(&mut w, params.clone()),
            invalid(&message),
            "{params}"
        );
    }
    // All the options at once are accepted.
    let (status, body) = w.create(with(json!({
        "timeout": "5m", "nightStart": "22:00", "nightEnd": "06:00", "maxOnDuration": "2h",
    })));
    assert_eq!(status, 201, "{body}");
}

/// What the settings form sends: an empty optional slot as `""`.
#[test]
fn the_settings_forms_payload_is_accepted() {
    let mut w = World::new(T0);
    let params = json!({
        "zone": w.g.zone, "heaters": [w.heater], "timeout": "10m",
        "nightStart": "", "nightEnd": "", "maxOnDuration": "",
    });
    let (status, body) = w.create(params);
    assert_eq!(status, 201, "{body}");
}

// ---- behaviour ----

#[test]
fn motion_sets_comfort_the_relay_off_and_the_timeout_sets_eco_the_relay_on() {
    let mut w = World::new(paris(0, 12, 0));
    let id = w.start(json!({"heaters": [w.heater, w.second]}));
    // At the start with no motion: eco, both relays on.
    assert_eq!(w.sent(), [ECO[0], ECO[0]]);
    assert_eq!(w.state(&id)["currentMode"], "eco");
    assert!(
        w.log(&id)
            .contains("Recipe activated — no motion — heaters set to eco")
    );
    w.motion(true);
    assert_eq!(w.sent(), [COMFORT[0], COMFORT[0]]);
    assert_eq!(w.state(&id)["currentMode"], "comfort");
    assert!(
        w.log(&id)
            .contains("Motion detected — heaters set to comfort")
    );
    // No motion: the timer runs, the state shows its end.
    w.motion(false);
    assert_eq!(w.sent(), vec![]);
    assert!(w.state(&id)["timerExpiresAt"].is_string());
    w.rig.advance(9 * MINUTE);
    assert_eq!(w.sent(), vec![]);
    w.rig.advance(MINUTE + SECOND);
    assert_eq!(w.sent(), [ECO[0], ECO[0]]);
    assert_eq!(w.state(&id)["currentMode"], "eco");
    assert!(w.state(&id).get("timerExpiresAt").is_none());
    assert!(
        w.log(&id)
            .contains("No motion for 10min — heaters set to eco")
    );
    // Motion again before the timeout cancels it.
    w.motion(true);
    assert_eq!(w.sent(), COMFORT.to_vec().repeat(2));
    w.motion(false);
    w.rig.advance(5 * MINUTE);
    w.motion(true);
    w.rig.advance(20 * MINUTE);
    assert_eq!(w.sent(), vec![]);
}

#[test]
fn the_night_window_across_midnight_forces_eco_and_holds_it_against_motion() {
    let mut w = World::new(paris(0, 12, 0));
    let id = w.start(json!({"nightStart": "22:00", "nightEnd": "06:00"}));
    assert_eq!(w.sent(), ECO.to_vec());
    // Comfort in the evening, then the window starts: eco.
    w.go(paris(0, 21, 0));
    w.motion(true);
    assert_eq!(w.sent(), COMFORT.to_vec());
    // The edge: 21:59 is outside, 22:00 is inside.
    w.go(paris(0, 21, 59) + 5 * SECOND);
    assert_eq!(w.sent(), vec![]);
    // The check runs every minute: within a minute of 22:00 the relay is on.
    w.go(paris(0, 22, 0));
    let mut sent = w.sent();
    sent.extend(w.minute());
    assert_eq!(sent, ECO.to_vec());
    assert_eq!(w.state(&id)["currentMode"], "eco");
    assert!(w.log(&id).contains("Night window started — forced eco"));
    // Motion inside the window stays eco, after midnight too.
    w.motion(false);
    w.motion(true);
    assert_eq!(w.sent(), vec![]);
    w.go(paris(1, 1, 0));
    w.minute();
    w.motion(false);
    w.motion(true);
    assert_eq!(w.sent(), vec![]);
    assert_eq!(w.state(&id)["currentMode"], "eco");
    // The next morning at 06:00 with the motion still there (the sensor reports again): comfort.
    w.go(paris(1, 5, 58));
    w.motion(false);
    w.motion(true);
    assert_eq!(w.sent(), vec![]);
    w.go(paris(1, 6, 0));
    let mut sent = w.sent();
    sent.extend(w.minute());
    assert_eq!(sent, COMFORT.to_vec());
    assert!(w.log(&id).contains("Night window ended — motion present"));
}

#[test]
fn the_recipe_started_inside_the_night_window_is_eco_whatever_the_motion() {
    let mut w = World::new(paris(0, 23, 0));
    w.motion(true);
    let id = w.start(json!({"nightStart": "22:00", "nightEnd": "06:00"}));
    assert_eq!(w.sent(), ECO.to_vec());
    assert_eq!(w.state(&id)["currentMode"], "eco");
    assert!(
        w.log(&id)
            .contains("Recipe activated — night window active")
    );
}

#[test]
fn the_comfort_longer_than_the_maximum_duration_goes_back_to_eco() {
    let mut w = World::new(paris(0, 12, 0));
    let id = w.start(json!({"maxOnDuration": "1h", "timeout": "30m"}));
    w.sent();
    w.motion(true);
    assert_eq!(w.sent(), COMFORT.to_vec());
    assert!(w.state(&id)["failsafeExpiresAt"].is_string());
    // Continued motion: nothing for 59 minutes, then eco.
    w.rig.advance(59 * MINUTE);
    assert_eq!(w.sent(), vec![]);
    w.rig.advance(MINUTE + SECOND);
    assert_eq!(w.sent(), ECO.to_vec());
    assert_eq!(w.state(&id)["currentMode"], "eco");
    assert!(w.state(&id).get("failsafeExpiresAt").is_none());
    assert!(
        w.log(&id)
            .contains("Failsafe: forced eco after 1h max comfort duration")
    );
}

#[test]
fn a_manual_relay_change_suspends_the_recipe_until_the_room_has_been_still_for_the_timeout() {
    let mut w = World::new(paris(0, 12, 0));
    let id = w.start(json!({}));
    w.motion(true);
    w.sent();
    // Our own echo (within the 5 s window) is not a manual change.
    w.rig.report(&state(HEATER_A, false));
    assert!(w.state(&id).get("overrideMode").is_none());
    w.rig.advance(10 * SECOND);
    w.rig.report(&state(HEATER_A, true));
    assert_eq!(w.state(&id)["overrideMode"], true);
    assert!(
        w.log(&id)
            .contains("Manual relay change detected — entering override mode")
    );
    // The motion going away starts the timer; it ends the override with eco.
    w.motion(false);
    assert_eq!(w.sent(), vec![]);
    w.rig.advance(10 * MINUTE + SECOND);
    assert_eq!(w.sent(), ECO.to_vec());
    assert!(w.state(&id).get("overrideMode").is_none());
    assert!(
        w.log(&id)
            .contains("No motion for 10min — override cleared — heaters set to eco")
    );
}

#[test]
fn before_the_clock_is_set_there_is_no_night_window() {
    // The home's clock is not set (a time before 2020): the window of 00:00 to 23:59 is never in.
    let mut w = World::new(1_000_000);
    let id = w.start(json!({"nightStart": "00:00", "nightEnd": "23:59"}));
    assert_eq!(w.sent(), ECO.to_vec());
    w.motion(true);
    assert_eq!(
        w.sent(),
        COMFORT.to_vec(),
        "no night window: motion gives comfort"
    );
    assert_eq!(w.state(&id)["currentMode"], "comfort");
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
    let w = World::new(paris(0, 5, 30));
    let runtimes: Arc<dyn ScriptRuntimes> = Arc::new(Roomy);
    let clock: ScriptClock = Arc::new(|| 0);
    let (mut recipe, _) = ScriptRecipe::load(SCRIPT, &runtimes, &clock).unwrap();
    let names = RecipeName {
        id: "presence-heater".into(),
        name: "Presence Heater".into(),
    };
    let clock = Clock {
        mono: w.rig.now,
        wall: w.rig.now,
    };
    // Every option used.
    let params = json!({
        "zone": w.g.zone, "heaters": [w.heater, w.second], "timeout": 600_000,
        "nightStart": "22:00", "nightEnd": "06:00", "maxOnDuration": 7_200_000,
    });
    let empty = recipe.held_bytes();
    let host = NativeHost::new(&w.rig.home, Id::ROOT_ZONE, &names, clock.mono, clock.wall);
    for handle in 0..MAX_INSTANCES_PER_SCRIPT as u32 {
        recipe.start(&host, handle, &params, clock).unwrap();
    }
    assert_eq!(recipe.instance_count(), MAX_INSTANCES_PER_SCRIPT);
    let events = [
        Event::Equipment {
            equipment: w.heater.clone(),
            alias: "state".into(),
            value: EventValue::Bool(true),
        },
        Event::Equipment {
            equipment: w.second.clone(),
            alias: "state".into(),
            value: EventValue::Bool(false),
        },
    ];
    for handle in 0..MAX_INSTANCES_PER_SCRIPT as u32 {
        for event in &events {
            recipe.on_event(&host, handle, event, clock).unwrap();
        }
    }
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
        "presence-heater: {} bytes of source, {empty} bytes loaded, {held} bytes with {MAX_INSTANCES_PER_SCRIPT} instances (the box's limit is {SCRIPT_MEMORY_LIMIT})",
        SCRIPT.len()
    );
    assert!(SCRIPT.len() < 32 * 1024, "{}", SCRIPT.len());
    assert!(held < SCRIPT_MEMORY_LIMIT, "{held}");
}
