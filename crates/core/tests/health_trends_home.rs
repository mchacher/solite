//! The health over time in the home (spec 112): the sample read from the home's probe, the box's
//! feed and its link; `health.json` written by the saver once a day and at a stop, read back at the
//! start; `GET /api/v1/system/health` through the gate; the load meter's minute window.

mod mem_storage;
mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, handle_guarded};
use solite_core::auth::{Account, Language, PasswordHash};
use solite_core::devices::{Id, parse_iso};
use solite_core::engine::{HEALTH_FILE, LoadMeter, Saver, load_home};
use solite_core::home::Home;
use solite_core::network::Link;
use solite_core::recipes::install::RecipeInstalls;
use solite_core::supervisor::{Mode, Status};
use solite_core::trends::HealthFeed;
use solite_core::{MemoryProbe, MemoryReading, MemoryStats, NetworkResources, PsramStats};
use support::{HOST, PORT, counter};

const MINUTE: u64 = 60_000;

#[derive(Debug)]
struct Probe;

impl MemoryProbe for Probe {
    fn read(&self) -> Option<MemoryReading> {
        Some(MemoryReading {
            stats: MemoryStats {
                internal_free: 75 * 1024,
                internal_largest: 40 * 1024,
                psram: Some(PsramStats {
                    free: 1600 * 1024,
                    total: 2048 * 1024,
                }),
            },
            internal_min: 70 * 1024,
            psram_min: 1500 * 1024,
            internal_total: Some(300 * 1024),
        })
    }
}

#[derive(Debug)]
struct Feed;

impl HealthFeed for Feed {
    fn flash_writes(&self) -> Option<u32> {
        Some(7)
    }

    fn rssi(&self) -> Option<i16> {
        Some(-68)
    }
}

fn at(iso: &str) -> u64 {
    parse_iso(iso).unwrap()
}

fn boxed_home(now: u64) -> Home {
    let mut home = Home::new(now);
    let (installs, _) = RecipeInstalls::from_key_text(None, Arc::new(Probe));
    home.set_recipe_installs(installs);
    home.set_health_feed(Arc::new(Feed));
    home.set_network(NetworkResources::of(Link::Wifi, None));
    home
}

#[test]
fn a_sample_reads_the_probe_the_feed_and_the_link() {
    let now = at("2026-12-06T10:00:00.000Z");
    let mut home = boxed_home(now);
    home.sample_health(now, MINUTE, Some(1_200));
    let body: Value = serde_json::from_str(&home.health_answer(now)).unwrap();
    assert_eq!(body["series"]["internalKb"][47], json!(75));
    assert_eq!(body["series"]["psramKb"][47], json!(1600));
    assert_eq!(body["series"]["lockMs"][47], json!(1.2));
    assert_eq!(body["series"]["link"][47], json!(-68));
    assert_eq!(body["linkKind"], "wifi");
    assert_eq!(body["days"][0]["flashWrites"], json!(7));
    assert_eq!(
        body["days"][0]["restarts"],
        json!([{"reason": "power-on", "count": 1}])
    );
    // The PSRAM's limits come from the probe's total.
    assert_eq!(
        body["limits"]["psramKb"],
        json!({"warning": 615, "error": 307})
    );
}

#[test]
fn an_ethernet_link_without_a_speed_counts_as_down() {
    let now = at("2026-12-06T10:00:00.000Z");
    let mut home = boxed_home(now);
    home.set_network(NetworkResources::of(Link::Ethernet, None));
    home.sample_health(now, MINUTE, None);
    home.set_network(NetworkResources::of(Link::Ethernet, Some(100)));
    home.sample_health(now + MINUTE, 2 * MINUTE, None);
    let body: Value = serde_json::from_str(&home.health_answer(now + MINUTE)).unwrap();
    assert_eq!(
        body["days"][0]["link"],
        json!({"kind": "ethernet", "downMin": 1})
    );
}

#[test]
fn the_boot_cause_is_the_restart_of_the_first_sample() {
    let now = at("2026-12-06T10:00:00.000Z");
    let mut home = boxed_home(now);
    home.set_supervision(Status {
        mode: Mode::Normal,
        boot_cause: "watchdog",
        last_incident: Some("watchdog"),
        restarts_last_hour: 1,
        restarts_last_day: 1,
    });
    home.sample_health(now, MINUTE, None);
    home.sample_health(now + MINUTE, 2 * MINUTE, None);
    let today = home.health_trends().today().unwrap();
    assert_eq!(today.restarts(), vec![("watchdog", 1)]);
}

#[test]
fn the_saver_writes_the_file_once_at_the_close_and_a_stop_keeps_the_day() {
    let start = at("2026-12-06T23:58:00.000Z");
    let home = Mutex::new(boxed_home(start));
    let storage = MemStorage::default();
    let mut saver = Saver::new(&storage, start);
    let mut mono = MINUTE;
    let mut wall = start;
    for _ in 0..2 {
        home.lock().unwrap().sample_health(wall, mono, Some(100));
        saver.tick(&home, wall, false).unwrap();
        wall += MINUTE;
        mono += MINUTE;
    }
    assert_eq!(
        storage.writes(HEALTH_FILE),
        0,
        "no write before the day closes"
    );
    // Midnight UTC: the 6th closes, written once.
    for _ in 0..30 {
        home.lock().unwrap().sample_health(wall, mono, Some(100));
        saver.tick(&home, wall, false).unwrap();
        wall += MINUTE;
        mono += MINUTE;
    }
    assert_eq!(storage.writes(HEALTH_FILE), 1);
    let file: Value = serde_json::from_str(&storage.text(HEALTH_FILE).unwrap()).unwrap();
    assert_eq!(file["days"].as_array().unwrap().len(), 1);
    assert_eq!(file["days"][0][0], "2026-12-06");
    // A stop writes the day so far; the next start reads both days and continues the 7th.
    saver.tick(&home, wall, true).unwrap();
    assert_eq!(storage.writes(HEALTH_FILE), 2);
    let mut again = load_home(&&storage, wall).unwrap();
    let (installs, _) = RecipeInstalls::from_key_text(None, Arc::new(Probe));
    again.set_recipe_installs(installs);
    again.sample_health(wall + MINUTE, MINUTE, Some(100));
    let days: Vec<String> = again
        .health_trends()
        .days()
        .map(|d| d.date_text())
        .collect();
    assert_eq!(days, ["2026-12-06"]);
    let today = again.health_trends().today().unwrap();
    assert_eq!(today.date_text(), "2026-12-07");
    assert_eq!(
        today.restart_count(),
        1,
        "the 7th has the new start's restart only"
    );
    assert_eq!(today.uptime_min, 30 + 1);
}

#[test]
fn a_failed_write_is_tried_again_a_minute_later() {
    let start = at("2026-12-06T23:59:00.000Z");
    let home = Mutex::new(boxed_home(start));
    let storage = MemStorage::default();
    let mut saver = Saver::new(&storage, start).with_sink(|_| {});
    home.lock().unwrap().sample_health(start, MINUTE, None);
    home.lock()
        .unwrap()
        .sample_health(start + MINUTE, 2 * MINUTE, None);
    storage.fail_writes.set(true);
    saver.tick(&home, start + MINUTE, false).unwrap();
    let tried = storage.attempts.get();
    storage.fail_writes.set(false);
    saver.tick(&home, start + MINUTE + 1_000, false).unwrap();
    assert_eq!(storage.attempts.get(), tried, "not at the next turn");
    saver
        .tick(&home, start + 2 * MINUTE + 1_000, false)
        .unwrap();
    assert!(storage.text(HEALTH_FILE).is_some());
}

#[test]
fn a_corrupt_file_starts_an_empty_history() {
    let storage = MemStorage::with(&[(HEALTH_FILE, "{not json")]);
    let home = load_home(&&storage, 0).unwrap();
    assert_eq!(home.health_trends().days().count(), 0);
}

#[test]
fn the_load_meter_window_is_the_longest_wait_since_it_was_taken() {
    let meter = LoadMeter::new();
    meter.record_lock_wait(Duration::from_micros(300));
    meter.record_lock_wait(Duration::from_micros(900));
    meter.record_lock_wait(Duration::from_micros(100));
    assert_eq!(meter.take_lock_wait_window(), 900);
    assert_eq!(meter.take_lock_wait_window(), 0);
    meter.record_lock_wait(Duration::from_micros(50));
    assert_eq!(meter.take_lock_wait_window(), 50);
    // The maximum since boot is untouched.
    assert_eq!(meter.snapshot().lock_wait_us, 900);
}

// ---- The route ----

fn send(home: &Mutex<Home>, method: &str, path: &str, token: Option<&str>) -> (u16, Value) {
    let mut random = counter();
    let authorization = token.map(|t| format!("Bearer {t}"));
    let reply = handle_guarded(
        home,
        &Request {
            method,
            path,
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: authorization.as_deref(),
            content_length: Some(0),
            body: b"",
        },
        at("2026-12-06T10:05:00.000Z"),
        &mut |buffer: &mut [u8]| random(buffer),
    );
    match reply {
        Reply::Whole(response) => (
            response.status,
            response
                .body
                .map_or(Value::Null, |t| serde_json::from_str(&t).unwrap()),
        ),
        other => panic!("not a whole answer: {other:?}"),
    }
}

#[test]
fn the_route_answers_an_administrator_and_refuses_no_token_and_other_methods() {
    let now = at("2026-12-06T10:00:00.000Z");
    let mut home = boxed_home(now);
    home.load_auth(Some(Account {
        id: Id::parse("11111111-1111-4111-8111-111111111111").unwrap(),
        username: "admin".into(),
        display_name: "Owner".into(),
        language: Language::En,
        created_at: now,
        password: PasswordHash::new("correct horse battery", [7; 16]),
    }));
    home.sample_health(now, MINUTE, Some(500));
    let home = Mutex::new(home);
    let mut random = counter();
    let body = br#"{"username":"admin","password":"correct horse battery"}"#;
    let login = handle_guarded(
        &home,
        &Request {
            method: "POST",
            path: "/api/v1/auth/login",
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: Some(body.len() as u64),
            body,
        },
        now,
        &mut |buffer: &mut [u8]| random(buffer),
    );
    let Reply::Whole(login) = login else {
        panic!("login")
    };
    let login: Value = serde_json::from_str(&login.body.unwrap()).unwrap();
    let token = login["accessToken"].as_str().unwrap().to_string();

    let (status, body) = send(&home, "GET", "/api/v1/system/health", Some(&token));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["step"], "PT30M");
    assert_eq!(body["series"]["internalKb"][47], json!(75));
    assert_eq!(body["days"][0]["today"], true);
    let (status, _) = send(&home, "GET", "/api/v1/system/health", None);
    assert_eq!(status, 401);
    for method in ["POST", "PUT", "DELETE"] {
        let (status, _) = send(&home, method, "/api/v1/system/health", Some(&token));
        assert_eq!(status, 405, "{method}");
    }
}
