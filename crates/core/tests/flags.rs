//! The boot marker and the home witness, kept outside the data partition (`solite_core::flags`).

mod mem_storage;
mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::api::{Reach, Request, handle};
use solite_core::auth::AlwaysConfirmed;
use solite_core::devices::lock;
use solite_core::engine::{AUTH_FILE, DEVICES_FILE, Saver, load_home};
use solite_core::flags::{Flag, Flags, MARKER_FILE, boot_pairing, check_home};
use solite_core::home::Home;
use solite_core::radio::PairingEvent;
use solite_core::radio::serial::{BootPairing, ResetReason};
use support::{T0, counter};

#[derive(Debug, Default)]
struct Kept {
    values: BTreeMap<&'static str, bool>,
    writes: usize,
    broken: bool,
}

#[derive(Debug, Default)]
struct FakeFlags(Mutex<Kept>);

fn key(flag: Flag) -> &'static str {
    match flag {
        Flag::Booting => "booting",
        Flag::Home => "home",
        Flag::Lost => "lost",
    }
}

impl FakeFlags {
    fn value(&self, flag: Flag) -> bool {
        self.0.lock().unwrap().values.get(key(flag)) == Some(&true)
    }
    fn writes(&self) -> usize {
        self.0.lock().unwrap().writes
    }
    fn with_home() -> Arc<FakeFlags> {
        let flags = FakeFlags::default();
        flags.0.lock().unwrap().values.insert("home", true);
        Arc::new(flags)
    }
    fn break_it(&self) {
        self.0.lock().unwrap().broken = true;
    }
}

impl Flags for FakeFlags {
    fn get(&self, flag: Flag) -> Result<bool, String> {
        if self.0.lock().unwrap().broken {
            return Err("nvs: boom".to_string());
        }
        Ok(self.value(flag))
    }
    fn set(&self, flag: Flag, on: bool) -> Result<(), String> {
        let mut kept = self.0.lock().unwrap();
        if kept.broken {
            return Err("nvs: boom".to_string());
        }
        kept.writes += 1;
        kept.values.insert(key(flag), on);
        Ok(())
    }
}

fn opens(boot: &BootPairing) -> bool {
    matches!(boot, BootPairing::Open { .. })
}

// ---- The boot marker ----

#[test]
fn the_boot_marker_writes_no_file() {
    let (flags, storage) = (FakeFlags::default(), MemStorage::default());
    let boot = boot_pairing(&flags, &&storage, ResetReason::PowerOn);
    assert!(opens(&boot));
    assert_eq!(storage.attempts.get(), 0, "no write of the data partition");
    assert!(flags.value(Flag::Booting));
}

#[test]
fn a_boot_within_ten_minutes_or_not_a_power_on_opens_nothing() {
    let (flags, storage) = (FakeFlags::default(), MemStorage::default());
    assert!(opens(&boot_pairing(
        &flags,
        &&storage,
        ResetReason::PowerOn
    )));
    assert!(!opens(&boot_pairing(
        &flags,
        &&storage,
        ResetReason::PowerOn
    )));
    // Ten minutes of running cleared the marker.
    flags.set(Flag::Booting, false).unwrap();
    assert!(!opens(&boot_pairing(
        &flags,
        &&storage,
        ResetReason::Software
    )));
}

#[test]
fn flags_that_cannot_be_read_open_nothing() {
    let (flags, storage) = (FakeFlags::default(), MemStorage::default());
    flags.break_it();
    assert!(!opens(&boot_pairing(
        &flags,
        &&storage,
        ResetReason::PowerOn
    )));
}

#[test]
fn the_marker_file_of_an_older_release_is_removed_and_ignored() {
    let (flags, storage) = (FakeFlags::default(), MemStorage::default());
    storage.put(MARKER_FILE, b"");
    assert!(opens(&boot_pairing(
        &flags,
        &&storage,
        ResetReason::PowerOn
    )));
    assert_eq!(storage.file(MARKER_FILE), None);
}

// ---- The home witness ----

struct Box_ {
    home: Arc<Mutex<Home>>,
    random: support::Random,
}

impl Box_ {
    /// A start: the home loaded, the witness looked at.
    fn start(storage: &MemStorage, flags: &Arc<FakeFlags>) -> Box_ {
        let mut home = load_home(&storage, T0).unwrap();
        home.set_presence(AlwaysConfirmed);
        check_home(&storage, &mut home, flags.clone());
        Box_ {
            home: Arc::new(Mutex::new(home)),
            random: counter(),
        }
    }

    fn request(
        &mut self,
        method: &str,
        path: &str,
        body: &Value,
        token: Option<&str>,
    ) -> (u16, Value) {
        let body = if body.is_null() {
            Vec::new()
        } else {
            body.to_string().into_bytes()
        };
        let authorization = token.map(|t| format!("Bearer {t}"));
        let request = Request {
            method,
            path,
            body: &body,
            host: Some(support::HOST),
            port: support::PORT,
            reach: Reach::Loopback,
            content_type: (!body.is_empty()).then_some("application/json"),
            authorization: authorization.as_deref(),
            content_length: None,
        };
        let response = handle(&mut lock(&self.home), &request, T0, &mut self.random);
        let body = response
            .body
            .map_or(Value::Null, |b| serde_json::from_str(&b).unwrap());
        (response.status, body)
    }

    fn status(&mut self) -> Value {
        self.request("GET", "/api/v1/auth/status", &Value::Null, None)
            .1
    }

    fn set_up(&mut self) {
        let body = json!({"username": "admin", "password": "correct horse", "displayName": "A"});
        assert_eq!(
            self.request("POST", "/api/v1/auth/setup", &body, None).0,
            201
        );
    }

    /// A device joins, as the radio's events say.
    fn join(&mut self) {
        let event = PairingEvent::Identified {
            eui64: [0, 0x12, 0x4b, 0, 0x2a, 0x12, 0x56, 0x78],
            manufacturer: Some("SONOFF".into()),
            model: Some("SNZB-02".into()),
        };
        let mut home = lock(&self.home);
        home.devices.apply(&event, T0, &mut self.random).unwrap();
    }

    fn save(&mut self, storage: &MemStorage) {
        Saver::new(storage, T0).tick(&self.home, T0, true).unwrap();
    }
}

#[test]
fn a_blank_box_says_nothing_and_writes_no_flag() {
    let (flags, storage) = (Arc::new(FakeFlags::default()), MemStorage::default());
    let mut start = Box_::start(&storage, &flags);
    assert_eq!(start.status(), json!({"setupRequired": true}));
    assert_eq!(flags.writes(), 0);
}

#[test]
fn a_setup_sets_the_witness_once() {
    let (flags, storage) = (Arc::new(FakeFlags::default()), MemStorage::default());
    let mut start = Box_::start(&storage, &flags);
    start.set_up();
    start.save(&storage);
    assert!(flags.value(Flag::Home));
    assert_eq!(flags.writes(), 1);
    Box_::start(&storage, &flags);
    assert_eq!(flags.writes(), 1, "unchanged: not written again");
}

#[test]
fn files_gone_with_the_witness_kept_say_the_home_was_lost() {
    let (flags, storage) = (FakeFlags::with_home(), MemStorage::default());
    for _ in 0..2 {
        let mut start = Box_::start(&storage, &flags);
        assert_eq!(
            start.status(),
            json!({"setupRequired": true, "homeLost": true})
        );
        start.save(&storage);
        assert!(flags.value(Flag::Home), "kept until a new home is set up");
    }
    // The first install stays possible, and ends the warning.
    let mut start = Box_::start(&storage, &flags);
    start.set_up();
    start.save(&storage);
    assert_eq!(start.status(), json!({"setupRequired": false}));
    assert!(flags.value(Flag::Home));
    let mut next = Box_::start(&storage, &flags);
    assert_eq!(next.status(), json!({"setupRequired": false}));
}

#[test]
fn empty_files_are_not_a_lost_home() {
    let flags = FakeFlags::with_home();
    let storage = MemStorage::with(&[(AUTH_FILE, r#"{"version":1}"#), (DEVICES_FILE, "[]")]);
    let mut start = Box_::start(&storage, &flags);
    assert_eq!(start.status(), json!({"setupRequired": true}));
    assert!(!flags.value(Flag::Home), "no home any more");
}

#[test]
fn a_factory_reset_clears_the_witness() {
    let (flags, storage) = (Arc::new(FakeFlags::default()), MemStorage::default());
    let mut start = Box_::start(&storage, &flags);
    let body = json!({"username": "admin", "password": "correct horse", "displayName": "A"});
    let tokens = start.request("POST", "/api/v1/auth/setup", &body, None).1;
    start.save(&storage);
    let token = tokens["accessToken"].as_str().unwrap();
    let reset = start.request(
        "POST",
        "/api/v1/system/factory-reset",
        &json!({}),
        Some(token),
    );
    assert_eq!(reset.0, 204);
    start.save(&storage);
    assert!(!flags.value(Flag::Home));
    let mut next = Box_::start(&storage, &flags);
    assert_eq!(next.status(), json!({"setupRequired": true}));
}

#[test]
fn flags_that_cannot_be_read_claim_no_loss() {
    let (flags, storage) = (FakeFlags::with_home(), MemStorage::default());
    flags.break_it();
    let mut start = Box_::start(&storage, &flags);
    assert_eq!(start.status(), json!({"setupRequired": true}));
}

#[test]
fn a_lost_home_is_still_said_after_a_device_came_back() {
    let (flags, storage) = (FakeFlags::with_home(), MemStorage::default());
    let mut start = Box_::start(&storage, &flags);
    start.join();
    start.save(&storage);
    assert!(storage.text(DEVICES_FILE).is_some());
    let mut next = Box_::start(&storage, &flags);
    assert_eq!(
        next.status(),
        json!({"setupRequired": true, "homeLost": true})
    );
    // A setup ends it for good.
    next.set_up();
    next.save(&storage);
    let mut after = Box_::start(&storage, &flags);
    assert_eq!(after.status(), json!({"setupRequired": false}));
    lock(&after.home).factory_reset(T0).unwrap();
    after.save(&storage);
    assert_eq!(after.status(), json!({"setupRequired": true}));
}

#[test]
fn a_device_alone_is_a_home() {
    let (flags, storage) = (Arc::new(FakeFlags::default()), MemStorage::default());
    let mut start = Box_::start(&storage, &flags);
    start.join();
    start.save(&storage);
    assert!(flags.value(Flag::Home));
    // The same home loaded again keeps it.
    Box_::start(&storage, &flags);
    assert!(flags.value(Flag::Home));
}
