//! In the safe mode the radio is stopped: no device is heard, so none is `online` with a value
//! that no longer moves (the interface, and the Sowel the box is attached to, read it).

mod support;

use solite_core::devices::Devices;
use solite_core::home::Home;
use solite_core::supervisor::{Mode, Status};
use support::{Rig, T0};

const MINUTE: u64 = 60_000;
const LISTS: [&str; 2] = ["/api/v1/devices", "/api/v1/equipments"];

fn supervised(rig: &mut Rig, mode: Mode) {
    rig.home.set_supervision(Status {
        mode,
        boot_cause: "panic",
        last_incident: Some("panic"),
        restarts_last_hour: 3,
        restarts_last_day: 3,
    });
}

fn statuses(rig: &mut Rig, path: &str) -> Vec<String> {
    let (status, list) = rig.get(path);
    assert_eq!(status, 200, "{path}");
    let list = list.as_array().unwrap();
    assert!(!list.is_empty());
    list.iter()
        .map(|item| item["status"].as_str().unwrap().to_string())
        .collect()
}

/// The garage as the box finds it after a restart: its devices read from the file.
fn restarted(rig: &Rig) -> Rig {
    let mut home = Home::new(T0);
    home.devices = Devices::from_list(rig.home.devices.list().to_vec());
    Rig::of(home)
}

#[test]
fn in_the_safe_mode_every_device_and_its_equipments_are_offline() {
    let mut rig = Rig::new();
    rig.garage();
    for path in LISTS {
        assert!(statuses(&mut rig, path).iter().all(|s| s == "online"));
    }
    for mode in [Mode::Safe, Mode::SafeBare] {
        supervised(&mut rig, mode);
        // One minute after the last message, and much later (a battery device waits 25 h).
        for minutes in [1, 11, 23 * 60] {
            rig.now = T0 + minutes * MINUTE;
            for path in LISTS {
                let list = statuses(&mut rig, path);
                assert!(list.iter().all(|s| s == "offline"), "{path}: {list:?}");
            }
        }
    }
    // One device or one equipment alone says the same.
    let (_, devices) = rig.get("/api/v1/devices");
    let id = devices[0]["id"].as_str().unwrap().to_string();
    let (_, one) = rig.get(&format!("/api/v1/devices/{id}"));
    assert_eq!(one["status"], "offline");
}

#[test]
fn a_device_never_heard_stays_unknown() {
    let mut rig = Rig::new();
    let id = rig.sensor(0x51);
    let mut list = rig.home.devices.list().to_vec();
    for item in &mut list {
        item.device.last_seen = None;
    }
    rig.home.devices = Devices::from_list(list);
    supervised(&mut rig, Mode::Safe);
    let (_, device) = rig.get(&format!("/api/v1/devices/{id}"));
    assert_eq!(device["status"], "unknown");
}

#[test]
fn the_safe_mode_writes_nothing_and_the_normal_boot_after_it_gives_the_real_status() {
    let mut rig = Rig::new();
    rig.garage();
    // The safe boot reads the files, then answers.
    let mut safe = restarted(&rig);
    supervised(&mut safe, Mode::Safe);
    safe.now = T0 + MINUTE;
    let before = safe.home.devices.changes();
    assert_eq!(before, (false, false));
    assert!(statuses(&mut safe, LISTS[0]).iter().all(|s| s == "offline"));
    assert_eq!(
        safe.home.devices.changes(),
        (false, false),
        "nothing to save"
    );
    // The retry's boot: the status of the time, from `lastSeen`.
    let mut normal = restarted(&safe);
    supervised(&mut normal, Mode::Normal);
    normal.now = T0 + 5 * MINUTE;
    let list = statuses(&mut normal, LISTS[0]);
    assert!(list.iter().all(|s| s == "online"), "{list:?}");
}
