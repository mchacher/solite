//! The history's log lines (spec 116, R6), captured: start, making, a failed write, a lost hour,
//! a closed day and the full store. One test in a binary of its own: the logger is global.

mod ring_mem;
mod support;

use std::sync::{Arc, Mutex};

use ring_mem::RingMem;
use solite_core::engine::Saver;
use solite_core::home::Home;
use solite_core::radio::measures::{Measure, Value};
use solite_core::radio::{MeasureEvent, Sender};
use support::{Rig, T0, eui, temperature};

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        LINES
            .lock()
            .unwrap()
            .push(format!("{}: {}", record.level(), record.args()));
    }
    fn flush(&self) {}
}

fn lines() -> Vec<String> {
    LINES.lock().unwrap().clone()
}

fn seen(text: &str) -> bool {
    lines().iter().any(|l| l.contains(text))
}

const HOUR: u64 = 3_600_000;
const MIN: u64 = 60_000;
const DAY: u64 = 86_400_000;
const DAY0: u64 = T0 / DAY * DAY;

#[test]
fn the_lines_of_the_history_are_logged() {
    log::set_logger(&Capture).unwrap();
    log::set_max_level(log::LevelFilter::Debug);
    let mut rig = Rig::new();
    rig.now = DAY0;
    let zone = rig.zone("Rooms");
    let mut devices = Vec::new();
    for last in 0x50..0x5B {
        let device = rig.sensor(last);
        devices.push(rig.equipment(&format!("S{last}"), "sensor", &zone, &[&device]));
    }
    let ring = RingMem::new();
    rig.home.set_impact_storage(Arc::new(ring.clone()));
    let mut saver = Saver::new(ring.clone(), DAY0);
    let tick = |rig: &mut Rig, saver: &mut Saver<RingMem>| {
        let home = Mutex::new(std::mem::replace(&mut rig.home, Home::new(0)));
        saver.tick(&home, rig.now, false).unwrap();
        rig.home = home.into_inner().unwrap();
    };
    tick(&mut rig, &mut saver);
    assert!(seen("INFO: history: no ring yet"), "{:?}", lines());
    let read = |rig: &mut Rig, last: u8, value: f64| {
        let number = |kind: &'static str| Measure {
            kind,
            value: Value::Number(value),
            unit: "",
            device_value: None,
        };
        let event = MeasureEvent {
            sender: Sender::Eui64(eui(last)),
            endpoint: 1,
            measures: vec![number("temperature"), number("humidity"), number("battery")],
        };
        rig.home
            .measures(&event, rig.now, &mut *rig.random)
            .unwrap();
    };
    // 11 sensors x 3 aliases = 33 series wanted: the 33rd is the one logged.
    for last in 0x50..0x5B {
        read(&mut rig, last, 20.0);
    }
    assert!(
        lines()
            .iter()
            .any(|l| l.starts_with("WARN: history: 32 series taken, ")
                && l.ends_with("not recorded")),
        "{:?}",
        lines()
    );
    let full_warnings = lines()
        .iter()
        .filter(|l| l.starts_with("WARN: history: 32 series"))
        .count();
    for last in 0x50..0x5B {
        read(&mut rig, last, 21.0);
    }
    assert_eq!(
        lines()
            .iter()
            .filter(|l| l.starts_with("WARN: history: 32 series"))
            .count(),
        full_warnings,
        "one warning per run"
    );
    // The first hour ends: the ring is made.
    rig.now = DAY0 + HOUR + MIN;
    read(&mut rig, 0x50, 22.0);
    tick(&mut rig, &mut saver);
    assert!(
        lines()
            .iter()
            .any(|l| l.starts_with("INFO: history: ring made in ")),
        "{:?}",
        lines()
    );
    // A write fails, then the hour after it is lost: both lines.
    ring.fail_writes(true);
    rig.now = DAY0 + 2 * HOUR + MIN;
    read(&mut rig, 0x50, 23.0);
    tick(&mut rig, &mut saver);
    assert!(seen("WARN: history: cannot write hour "), "{:?}", lines());
    rig.now = DAY0 + 3 * HOUR + MIN;
    read(&mut rig, 0x50, 24.0);
    assert!(seen("WARN: history: hour "), "{:?}", lines());
    assert!(lines().iter().any(|l| l.contains(" lost: ")));
    ring.fail_writes(false);
    // A day closed, at debug.
    for h in 4..25u64 {
        rig.now = DAY0 + h * HOUR + MIN;
        read(&mut rig, 0x50, 20.0);
        rig.now += 60_000;
        tick(&mut rig, &mut saver);
        rig.now += 1_000_000;
        tick(&mut rig, &mut saver);
    }
    assert!(
        lines()
            .iter()
            .any(|l| l.starts_with("DEBUG: history: day 2026-11-21 closed (")),
        "{:?}",
        lines()
            .iter()
            .filter(|l| l.contains("history"))
            .collect::<Vec<_>>()
    );
    // A start on that ring reads the directory: `<n> series, ring <file id>`.
    let mut again = Saver::new(ring.fork(), rig.now);
    let home = Mutex::new(Home::new(DAY0));
    again.tick(&home, rig.now, false).unwrap();
    assert!(
        lines()
            .iter()
            .any(|l| l.starts_with("INFO: history: ") && l.contains(" series, ring ")),
        "{:?}",
        lines()
    );
    let _ = (devices, temperature(0x50, 1.0));
}
