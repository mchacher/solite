//! Spec 096 (increment 086b): the hour, day, month and year counters of an energy meter, credited
//! from the device's counter, their places, their periods in the home's time zone, `computedData`,
//! `energy.json` and what a restart or a power cut costs. Times are UTC unless a test says; the
//! home's zone is `Europe/Paris` where a test sets it.

mod mem_storage;
mod support;

use std::sync::{Mutex, Once};

use mem_storage::MemStorage;
use serde_json::{Value as Json, json};
use solite_core::devices::{Devices, Id, format_iso, parse_iso};
use solite_core::energy::{MAX_ENERGY_FILE_BYTES, MAX_ENERGY_METERS};
use solite_core::engine::{ENERGY_FILE, Saver, load_home};
use solite_core::home::Home;
use solite_core::radio::measures::{Measure, Value};
use solite_core::radio::{MeasureEvent, Sender};
use support::{Rig, eui};

// ---- What the tests share ----

/// The lines the code logs at info or above, kept so a test can see them. Every line of the energy
/// names its equipment, and each test has its own names, so tests running in parallel do not mix.
struct Capture;
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if let Ok(mut lines) = LINES.lock() {
            lines.push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

fn logging() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = log::set_logger(&Capture);
        log::set_max_level(log::LevelFilter::Info);
    });
}

/// The energy lines that name `what`.
fn lines(what: &str) -> Vec<String> {
    LINES
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.starts_with("energy:") && l.contains(what))
        .cloned()
        .collect()
}

/// `2026-12-01T10:05` (UTC) as milliseconds.
fn at(text: &str) -> u64 {
    parse_iso(&format!("{text}:00.000Z")).expect("a date")
}

/// A far time before the clock is set (1970).
const NO_CLOCK: u64 = 5_000;

fn random_from(start: u8) -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut n = start;
    move |buffer: &mut [u8]| {
        n = n.wrapping_add(1);
        buffer.fill(n);
        Ok(())
    }
}

/// Metering plugs with these last bytes of their address, as a new pairing gives them.
fn plugs(lasts: &[u8]) -> Devices {
    let mut devices = Devices::new();
    let mut random = random_from(0);
    for last in lasts {
        let e = eui(*last);
        devices.announced(e, 0x8C, 1);
        devices
            .identified(e, Some("TEST"), Some("PLG01"), 1, &mut random)
            .unwrap();
        devices
            .reporting_configured(e, &[0x0006, 0x0702, 0x0B04], 1, &mut random)
            .unwrap();
    }
    devices
}

/// A plug paired before spec 090, as `devices.json` kept it: a kWh `energy` (12.34), no counter.
fn old_plug(last: u8) -> Devices {
    let id = |prefix: u8, j: usize| {
        format!("{prefix:02x}{last:02x}{j:02x}00-0000-4000-8000-000000000000")
    };
    let data: Vec<Json> = [
        ("state", "on_off_state", "boolean", json!(true), None),
        ("energy", "energy", "number", json!(12.34), Some("kWh")),
    ]
    .iter()
    .enumerate()
    .map(|(i, (key, category, kind, value, unit))| {
        let mut item = json!({
            "id": id(0xda, i), "deviceId": id(0xd0, 0), "key": key, "type": kind,
            "category": category, "value": value,
            "lastUpdated": format_iso(1), "lastChanged": format_iso(1),
        });
        if let Some(unit) = unit {
            item["unit"] = json!(unit);
        }
        item
    })
    .collect();
    let device = json!({
        "id": id(0xd0, 0), "integrationId": "solite",
        "sourceDeviceId": format!("0x00124b00123456{last:02x}"), "name": "Old plug",
        "zoneId": null, "source": "solite", "status": "online", "powerSource": "mains",
        "lastSeen": format_iso(1), "createdAt": format_iso(1), "updatedAt": format_iso(1),
        "data": data, "orders": [],
    });
    Devices::from_list(
        solite_core::devices::parse_list(&Json::Array(vec![device]).to_string()).unwrap(),
    )
}

fn counter(last: u8, kwh: f64) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64(eui(last)),
        endpoint: 1,
        measures: vec![Measure {
            kind: "energy_total",
            value: Value::Number(kwh),
            unit: "kWh",
            device_value: None,
        }],
    }
}

fn id_of(text: &str) -> Id {
    Id::parse(text).expect("an id")
}

/// A home with metering plugs, a zone and the time the test sets.
struct Bench {
    rig: Rig,
    zone: String,
    storage: &'static MemStorage,
}

impl Bench {
    fn new(lasts: &[u8], start: u64) -> Bench {
        logging();
        let mut rig = Rig::with(plugs(lasts));
        rig.now = start;
        let zone = rig.zone("Annex");
        Bench {
            rig,
            zone,
            storage: Box::leak(Box::new(MemStorage::default())),
        }
    }

    fn zone_is(&mut self, name: &str) {
        let (status, body) = self
            .rig
            .put("/api/v1/settings", json!({"home.timezone": name}));
        assert_eq!(status, 200, "{body}");
    }

    /// One turn of the engine at `now`: the wall clock observed, then the periodic work.
    fn tick(&mut self, now: u64) {
        self.rig.now = now;
        self.rig.home.observe_wall(now);
        self.rig.home.tick(now);
    }

    /// A counter report at `now`, after a turn.
    fn report(&mut self, now: u64, last: u8, kwh: f64) {
        self.tick(now);
        self.rig
            .home
            .measures(&counter(last, kwh), now, &mut *self.rig.random)
            .unwrap();
    }

    /// An equipment bound to a plug; its id.
    fn meter(&mut self, name: &str, kind: &str, last: u8) -> String {
        let device = self.rig.device(last);
        let zone = self.zone.clone();
        self.rig.equipment(name, kind, &zone, &[&device])
    }

    fn values(&self, equipment: &str) -> Option<[u64; 4]> {
        self.rig
            .home
            .energy()
            .get(&id_of(equipment))
            .map(solite_core::energy::Meter::values)
    }

    fn accounted(&self, equipment: &str) -> Option<u64> {
        self.rig
            .home
            .energy()
            .get(&id_of(equipment))
            .and_then(solite_core::energy::Meter::accounted_wh)
    }

    fn tracked(&self) -> Vec<String> {
        self.rig
            .home
            .energy()
            .list()
            .iter()
            .map(|m| m.equipment().to_string())
            .collect()
    }

    /// The equipment as the API gives it.
    fn api(&mut self, equipment: &str) -> Json {
        let (status, body) = self.rig.get(&format!("/api/v1/equipments/{equipment}"));
        assert_eq!(status, 200, "{body}");
        body
    }

    /// A saver writing every file (a stop), as a restart's last act.
    fn save(&mut self, saver: &mut Saver<&MemStorage>, now: u64, stopping: bool) {
        let home = Mutex::new(std::mem::replace(&mut self.rig.home, Home::new(1)));
        saver.tick(&home, now, stopping).unwrap();
        self.rig.home = home.into_inner().unwrap();
    }
}

/// A tracked meter, the plug's counter at 12.340 before it is tracked.
fn nominal(start: &str) -> (Bench, String) {
    let mut bench = Bench::new(&[1], at(start));
    let now = at(start);
    bench.report(now, 1, 12.340);
    let meter = bench.meter("Nominal meter", "energy_meter", 1);
    (bench, meter)
}

// ---- Counting ----

#[test]
fn nominal_a_meter_tracked_at_12_340_counts_180_wh_in_the_four_periods() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    assert_eq!(bench.accounted(&meter), Some(12_340));
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    bench.report(at("2026-12-01T10:20"), 1, 12.520);
    assert_eq!(bench.values(&meter), Some([180; 4]));
    assert_eq!(bench.accounted(&meter), Some(12_520));
}

#[test]
fn counter_steps_of_one_wh_are_credited_each() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    for i in 1..=5u32 {
        let kwh = 12.340 + f64::from(i) * 0.001;
        bench.report(at("2026-12-01T10:01") + u64::from(i) * 1000, 1, kwh);
        assert_eq!(bench.values(&meter), Some([u64::from(i); 4]));
    }
}

#[test]
fn a_meter_on_a_plug_with_no_counter_data_is_tracked_from_the_plugs_first_report() {
    // A plug paired before spec 090: a kWh `energy` and no `energy_total` yet.
    logging();
    let mut rig = Rig::with(old_plug(1));
    rig.now = at("2026-12-01T10:00");
    let zone = rig.zone("Annex");
    let device = rig.device(1);
    let meter = rig.equipment("Early meter", "energy_meter", &zone, &[&device]);
    let mut bench = Bench {
        rig,
        zone,
        storage: Box::leak(Box::new(MemStorage::default())),
    };
    assert!(bench.tracked().is_empty(), "no counter yet: not tracked");
    bench.report(at("2026-12-01T10:05"), 1, 12.340);
    assert_eq!(bench.tracked(), vec![meter.clone()]);
    assert_eq!(bench.accounted(&meter), Some(12_340));
    assert_eq!(bench.values(&meter), Some([0; 4]), "0 credited");
    assert!(
        bench.rig.home.energy_urgent(),
        "the content is due at the next turn"
    );
    bench.report(at("2026-12-01T10:10"), 1, 12.350);
    assert_eq!(bench.values(&meter), Some([10; 4]));
}

#[test]
fn a_meter_on_a_new_plug_before_its_first_report_is_tracked_and_its_first_report_sets_the_start() {
    let mut bench = Bench::new(&[1], at("2026-12-01T10:00"));
    let meter = bench.meter("New plug meter", "energy_meter", 1);
    assert_eq!(bench.tracked(), vec![meter.clone()]);
    assert_eq!(bench.accounted(&meter), None);
    bench.report(at("2026-12-01T10:05"), 1, 12.340);
    assert_eq!(bench.accounted(&meter), Some(12_340));
    assert_eq!(bench.values(&meter), Some([0; 4]), "0 credited");
    assert!(bench.rig.home.energy_urgent());
    bench.report(at("2026-12-01T10:10"), 1, 12.350);
    assert_eq!(bench.values(&meter), Some([10; 4]));
}

#[test]
fn a_meters_device_deleted_frees_the_place_in_the_same_call() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    let device = bench.rig.device(1);
    let (status, _) = bench.rig.delete(&format!("/api/v1/devices/{device}"));
    assert_eq!(status, 204);
    assert!(bench.tracked().is_empty());
    assert_eq!(bench.values(&meter), None);
}

#[test]
fn a_device_without_energy_total_is_not_a_meter() {
    let mut bench = Bench::new(&[], at("2026-12-01T10:00"));
    let sensor = bench.rig.sensor(9);
    let zone = bench.zone.clone();
    bench
        .rig
        .equipment("Sensor only", "sensor", &zone, &[&sensor]);
    assert!(bench.tracked().is_empty());
}

#[test]
fn a_counter_that_goes_back_credits_nothing_then_the_next_report_credits_the_difference() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.520);
    assert_eq!(bench.values(&meter), Some([180; 4]));
    bench.report(at("2026-12-01T10:20"), 1, 0.010);
    assert_eq!(bench.values(&meter), Some([180; 4]));
    assert_eq!(bench.accounted(&meter), Some(10));
    assert!(
        lines("Nominal meter")
            .iter()
            .any(|l| l.contains("went back")),
        "{:?}",
        lines("Nominal meter")
    );
    bench.report(at("2026-12-01T10:30"), 1, 0.030);
    assert_eq!(bench.values(&meter), Some([200; 4]));
}

#[test]
fn a_jump_of_10_001_wh_credits_nothing_and_one_of_exactly_10_000_is_credited() {
    let mut bench = Bench::new(&[1, 2], at("2026-12-01T10:00"));
    bench.report(at("2026-12-01T10:00"), 1, 100.000);
    bench.report(at("2026-12-01T10:00"), 2, 100.000);
    let jump = bench.meter("Jump meter", "energy_meter", 1);
    let exact = bench.meter("Exact meter", "energy_meter", 2);
    bench.report(at("2026-12-01T10:10"), 1, 110.001);
    bench.report(at("2026-12-01T10:10"), 2, 110.000);
    assert_eq!(bench.values(&jump), Some([0; 4]));
    assert_eq!(bench.accounted(&jump), Some(110_001));
    assert!(lines("Jump meter").iter().any(|l| l.contains("jumped")));
    assert_eq!(bench.values(&exact), Some([10_000; 4]));
}

#[test]
fn the_same_counter_twice_credits_nothing_the_second_time_and_leaves_nothing_unsaved() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    let mut cursor = bench.rig.home.take_energy_cursor();
    assert!(cursor.take().is_some());
    bench.report(at("2026-12-01T10:11"), 1, 12.400);
    assert_eq!(bench.values(&meter), Some([60; 4]));
    assert!(!bench.rig.home.energy_unsaved());
}

// ---- The periods ----

#[test]
fn an_hour_boundary_closes_the_hour_at_the_tick_and_the_day_keeps_both_credits() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:50"), 1, 12.400);
    assert_eq!(bench.values(&meter), Some([60; 4]));
    bench.tick(at("2026-12-01T11:00"));
    assert_eq!(bench.values(&meter), Some([0, 60, 60, 60]));
    bench.report(at("2026-12-01T11:10"), 1, 12.450);
    assert_eq!(bench.values(&meter), Some([50, 110, 110, 110]));
}

#[test]
fn midnight_a_month_end_and_a_new_year_start_the_period_again_and_keep_the_longer_ones() {
    // The zone is UTC (unset): the dates are UTC's.
    let (mut bench, meter) = nominal("2026-12-30T23:00");
    bench.report(at("2026-12-30T23:50"), 1, 12.400);
    bench.report(at("2026-12-31T00:10"), 1, 12.450);
    assert_eq!(bench.values(&meter), Some([50, 50, 110, 110]));
    bench.report(at("2026-12-31T23:50"), 1, 12.500);
    bench.report(at("2027-01-01T00:10"), 1, 12.520);
    assert_eq!(bench.values(&meter), Some([20, 20, 20, 20]));
    let (mut bench, meter) = nominal("2026-01-31T23:00");
    bench.report(at("2026-01-31T23:50"), 1, 12.400);
    bench.report(at("2026-02-01T00:10"), 1, 12.410);
    assert_eq!(bench.values(&meter), Some([10, 10, 10, 70]));
}

#[test]
fn the_spring_day_of_23_hours_and_the_autumn_day_of_25_count_every_wh() {
    // 29 March 2026, Europe/Paris: the local day runs 28 March 23:00 UTC to 29 March 22:00 UTC.
    let mut bench = Bench::new(&[1], at("2026-03-28T22:00"));
    bench.zone_is("Europe/Paris");
    bench.report(at("2026-03-28T22:00"), 1, 1.000);
    let meter = bench.meter("Spring meter", "energy_meter", 1);
    let mut t = at("2026-03-28T23:00");
    let mut kwh = 1.000;
    while t < at("2026-03-29T22:00") {
        kwh += 0.010;
        bench.report(t, 1, kwh);
        t += 30 * 60_000;
    }
    assert_eq!(bench.values(&meter).unwrap()[1], 460, "46 reports of 10 Wh");
    // The next local day starts at 22:00 UTC.
    bench.report(at("2026-03-29T22:00"), 1, kwh + 0.010);
    assert_eq!(bench.values(&meter).unwrap()[1], 10);

    // 25 October 2026: the local hour 02:00 happens twice, 00:00 UTC and 01:00 UTC.
    let mut bench = Bench::new(&[1], at("2026-10-24T22:00"));
    bench.zone_is("Europe/Paris");
    bench.report(at("2026-10-24T22:00"), 1, 1.000);
    let meter = bench.meter("Autumn meter", "energy_meter", 1);
    let mut t = at("2026-10-24T22:30");
    let mut kwh = 1.000;
    while t <= at("2026-10-25T22:00") {
        kwh += 0.010;
        bench.report(t, 1, kwh);
        if t == at("2026-10-25T00:30") {
            // 00:00 and 00:30 UTC are the first 02:00 hour.
            assert_eq!(bench.values(&meter).unwrap()[0], 20);
        }
        if t == at("2026-10-25T01:00") {
            // 01:00 UTC is the second 02:00 hour: a new period, this credit only.
            assert_eq!(
                bench.values(&meter).unwrap()[0],
                10,
                "two distinct 02:00 hours"
            );
        }
        if t == at("2026-10-25T01:30") {
            assert_eq!(bench.values(&meter).unwrap()[0], 20);
        }
        t += 30 * 60_000;
    }
    // 48 reports from 22:30 UTC to 22:00 UTC the next day, all in the one local day of 25 hours
    // (22:00 UTC to 23:00 UTC the next day); the next report is the new day's.
    assert_eq!(bench.values(&meter).unwrap()[1], 480);
    bench.report(at("2026-10-25T23:00"), 1, kwh + 0.010);
    assert_eq!(bench.values(&meter).unwrap()[1], 10);
}

#[test]
fn a_zone_changed_from_utc_to_paris_keeps_the_counters_at_10_30_and_the_day_at_not_23_30() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:20"), 1, 12.400);
    bench.zone_is("Europe/Paris");
    bench.tick(at("2026-12-01T10:30"));
    assert_eq!(bench.values(&meter), Some([60; 4]), "kept");

    let (mut bench, meter) = nominal("2026-12-01T23:00");
    bench.report(at("2026-12-01T23:20"), 1, 12.400);
    bench.zone_is("Europe/Paris");
    bench.tick(at("2026-12-01T23:30"));
    // Paris is at 00:30 on the 2nd: the day starts again, the month and year are kept, the hour
    // starts at the same instant.
    assert_eq!(bench.values(&meter), Some([60, 0, 60, 60]));
}

#[test]
fn a_zone_changed_to_kolkata_mid_hour_starts_the_hour_again_and_keeps_the_day() {
    let mut bench = Bench::new(&[1], at("2026-12-01T10:00"));
    bench.zone_is("Europe/Paris");
    bench.report(at("2026-12-01T10:00"), 1, 12.340);
    let meter = bench.meter("Kolkata meter", "energy_meter", 1);
    bench.report(at("2026-12-01T10:20"), 1, 12.400);
    bench.zone_is("Asia/Kolkata");
    bench.tick(at("2026-12-01T10:30"));
    assert_eq!(bench.values(&meter), Some([0, 60, 60, 60]));
}

#[test]
fn the_clock_not_set_credits_nothing_changes_no_period_and_serves_a_null_last_updated() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    bench.report(NO_CLOCK, 1, 12.460);
    bench.report(NO_CLOCK + 1000, 1, 12.520);
    assert_eq!(bench.values(&meter), Some([60; 4]), "as loaded");
    assert_eq!(bench.accounted(&meter), Some(12_400));
    let api = bench.api(&meter);
    // The rig's own API clock is the bench's now: 1970.
    for entry in api["computedData"].as_array().unwrap() {
        assert_eq!(entry["lastUpdated"], Json::Null, "{entry}");
    }
}

#[test]
fn when_the_clock_is_set_the_ended_periods_close_and_the_wait_is_credited_at_once() {
    // The file of 1 December, a boot without network, then the clock at 10:05 on 2 December.
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:00"), true);
    let storage = bench.storage;
    let mut home = load_home(&storage, NO_CLOCK).unwrap();
    home.observe_wall(NO_CLOCK);
    home.tick(NO_CLOCK);
    for (kwh, now) in [(12.400, NO_CLOCK + 1000), (12.520, NO_CLOCK + 2000)] {
        let mut random = random_from(120);
        home.measures(&counter(1, kwh), now, &mut random).unwrap();
    }
    let meter = id_of(&meter);
    assert_eq!(home.energy().get(&meter).unwrap().values(), [0; 4]);
    let set = at("2026-12-02T10:05");
    home.observe_wall(set);
    home.tick(set);
    // The day closed, the month and the year kept, then 180 Wh credited to the current periods.
    assert_eq!(home.energy().get(&meter).unwrap().values(), [180; 4]);
}

#[test]
fn the_clock_going_back_on_the_same_day_starts_the_hour_again_and_credits_nothing_twice() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T11:10"), 1, 12.400);
    assert_eq!(bench.values(&meter), Some([60; 4]));
    bench.report(at("2026-12-01T10:40"), 1, 12.450);
    assert_eq!(bench.values(&meter), Some([50, 110, 110, 110]));
    bench.report(at("2026-12-01T10:41"), 1, 12.450);
    assert_eq!(bench.values(&meter), Some([50, 110, 110, 110]));
}

#[test]
fn a_clock_set_credit_above_10_000_wh_credits_nothing_and_sets_the_accounted_value() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:00"), true);
    let storage = bench.storage;
    let mut home = load_home(&storage, NO_CLOCK).unwrap();
    home.observe_wall(NO_CLOCK);
    let mut random = random_from(120);
    home.measures(&counter(1, 22.341), NO_CLOCK + 1000, &mut random)
        .unwrap();
    let set = at("2026-12-01T10:30");
    home.observe_wall(set);
    home.tick(set);
    let meter = id_of(&meter);
    assert_eq!(home.energy().get(&meter).unwrap().values(), [0; 4]);
    assert_eq!(
        home.energy().get(&meter).unwrap().accounted_wh(),
        Some(22_341)
    );
    assert!(lines("Nominal meter").iter().any(|l| l.contains("jumped")));
}

// ---- Places ----

/// Plugs 1 to 7 reported and six `energy_meter` equipments, named `<prefix> n`; their ids.
fn many(bench: &mut Bench, prefix: &str, n: u8) -> Vec<String> {
    (1..=n)
        .map(|last| {
            bench.report(at("2026-12-01T10:00"), last, 5.000);
            bench.meter(&format!("{prefix} {last}"), "energy_meter", last)
        })
        .collect()
}

#[test]
fn the_first_five_meters_are_tracked_in_order_and_the_sixth_is_logged_once() {
    let mut bench = Bench::new(&[1, 2, 3, 4, 5, 6], at("2026-12-01T10:00"));
    let all = many(&mut bench, "Six", 6);
    assert_eq!(bench.tracked(), all[..MAX_ENERGY_METERS].to_vec());
    let said = lines("Six 6");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("not counted"), "{said:?}");
}

/// Every type an equipment can be given an `energy` on, by itself or by hand.
const COUNTED: [&str; 14] = [
    "light_onoff",
    "light_dimmable",
    "light_color",
    "switch",
    "heater",
    "water_heater",
    "water_valve",
    "pool_pump",
    "vmc",
    "thermostat",
    "energy_meter",
    "main_energy_meter",
    "energy_production_meter",
    "appliance",
];
const METERS: [&str; 3] = [
    "energy_meter",
    "main_energy_meter",
    "energy_production_meter",
];

/// Five equipments of these types that have counted 100 to 500 Wh, as a box of any release holds
/// them (made as meters, then retyped: a place is kept whatever the type), and a sixth, a meter
/// made when the places are taken. With the content of `energy.json` before it was made.
fn full(prefix: &str, kinds: [&str; 5], sixth: &str) -> (Bench, Vec<String>, String) {
    let mut bench = Bench::new(&[1, 2, 3, 4, 5, 6, 7], at("2026-12-01T10:00"));
    let all = many(&mut bench, prefix, 5);
    for (id, kind) in all.iter().zip(kinds) {
        let (status, body) = bench
            .rig
            .put(&format!("/api/v1/equipments/{id}"), json!({"type": kind}));
        assert_eq!(status, 200, "{body}");
    }
    for last in 1..=5u8 {
        bench.report(at("2026-12-01T10:10"), last, 5.0 + 0.1 * f64::from(last));
    }
    bench.report(at("2026-12-01T10:10"), 6, 5.000);
    let content = bench.rig.home.energy_json();
    bench.meter(&format!("{prefix} sixth"), sixth, 6);
    (bench, all, content)
}

fn totals(home: &Home, all: &[String]) -> Vec<Option<[u64; 4]>> {
    all.iter()
        .map(|id| home.energy().get(&id_of(id)).map(|m| m.values()))
        .collect()
}

const HELD: [Option<[u64; 4]>; 5] = [
    Some([100; 4]),
    Some([200; 4]),
    Some([300; 4]),
    Some([400; 4]),
    Some([500; 4]),
];

/// D161: a counter is kept nowhere else, so nothing that starts to count erases one.
#[test]
fn a_meter_made_when_the_places_are_taken_displaces_nothing_nor_does_a_later_change() {
    for sixth in METERS {
        let (mut bench, all, _) = full(
            &format!("Kept {sixth}"),
            [
                "switch",
                "light_onoff",
                "energy_meter",
                "pool_pump",
                "switch",
            ],
            sixth,
        );
        assert_eq!(totals(&bench.rig.home, &all), HELD, "{sixth}: made");
        assert!(
            lines(&format!("Kept {sixth} sixth"))
                .iter()
                .any(|l| l.contains("not counted")),
        );
        let zone = bench.zone.clone();
        bench.rig.equipment("Kept other", "sensor", &zone, &[]);
        let seventh = if sixth == "main_energy_meter" {
            "energy_production_meter"
        } else {
            "main_energy_meter"
        };
        bench.meter("Kept seventh", seventh, 7);
        let (status, _) = bench.rig.put(
            &format!("/api/v1/equipments/{}", all[4]),
            json!({"name": "Kept again"}),
        );
        assert_eq!(status, 200);
        assert_eq!(totals(&bench.rig.home, &all), HELD, "{sixth}: later");
        assert_eq!(bench.tracked(), all);
    }
}

/// The file of an older release, five places taken whatever the types and a meter waiting: the
/// first start of this one changes no counter and has nothing to write.
#[test]
fn the_first_start_on_an_older_file_changes_no_counter_whatever_the_types() {
    for first in 0..COUNTED.len() {
        let kinds: [&str; 5] = std::array::from_fn(|n| COUNTED[(first + n) % COUNTED.len()]);
        // A home has one main meter and one production meter.
        for sixth in METERS
            .into_iter()
            .filter(|m| *m == "energy_meter" || !kinds.contains(m))
        {
            let (mut bench, all, content) = full(&format!("Old {first} {sixth}"), kinds, sixth);
            let mut saver = Saver::new(bench.storage, 1);
            bench.save(&mut saver, at("2026-12-01T10:11"), true);
            // What the older release kept: the five counters, the sixth meter refused.
            bench
                .storage
                .files
                .borrow_mut()
                .insert(ENERGY_FILE.into(), content.clone());
            let storage = bench.storage;
            let home = load_home(&storage, at("2026-12-01T10:12")).unwrap();
            assert_eq!(totals(&home, &all), HELD, "{kinds:?}, then {sixth}");
            assert_eq!(home.energy_json(), content, "{kinds:?}, then {sixth}");
            assert!(!home.energy_unsaved(), "{kinds:?}: nothing to write");
        }
    }
}

/// A box of an older release with four or five plugs counted and no meter of the house: each keeps
/// its counter at the update, at a later change of the equipments and at the next restart.
#[test]
fn the_plugs_an_older_release_counts_are_counted_for_good() {
    for count in [4, 5] {
        let mut bench = Bench::new(&[1, 2, 3, 4, 5, 6, 7], at("2026-12-01T10:00"));
        let all = many(&mut bench, &format!("Held {count} plug"), count);
        for id in &all {
            bench.rig.put(
                &format!("/api/v1/equipments/{id}"),
                json!({"type": "switch"}),
            );
        }
        for last in 1..=count {
            bench.report(at("2026-12-01T10:10"), last, 5.0 + 0.1 * f64::from(last));
        }
        let held = &HELD[..usize::from(count)];
        let mut saver = Saver::new(bench.storage, 1);
        bench.save(&mut saver, at("2026-12-01T10:11"), true);
        let content = bench.storage.text(ENERGY_FILE).unwrap();
        let storage = bench.storage;

        bench.rig.home = load_home(&storage, at("2026-12-01T10:12")).unwrap();
        assert_eq!(totals(&bench.rig.home, &all), held, "{count}: the update");
        assert!(
            !bench.rig.home.energy_unsaved(),
            "{count}: nothing to write"
        );

        // One more plug waits, and nothing it changes touches the others.
        bench.rig.now = at("2026-12-01T10:13");
        let waiting = bench.meter(&format!("Held {count} more"), "switch", 6);
        let (status, _) = bench.rig.put(
            &format!("/api/v1/equipments/{}", all[0]),
            json!({"name": "Held again"}),
        );
        assert_eq!(status, 200);
        assert_eq!(bench.values(&waiting), None, "{count}");
        assert_eq!(totals(&bench.rig.home, &all), held, "{count}: a change");
        assert_eq!(bench.rig.home.energy_json(), content, "{count}");
        assert!(!bench.rig.home.energy_unsaved(), "{count}");

        let mut saver = Saver::new(bench.storage, 1);
        bench.save(&mut saver, at("2026-12-01T10:14"), true);
        let home = load_home(&storage, at("2026-12-01T10:15")).unwrap();
        assert_eq!(totals(&home, &all), held, "{count}: a restart");
        assert_eq!(home.energy_json(), content, "{count}: a restart");
        assert!(!home.energy_unsaved(), "{count}: a restart");
    }
}

/// D161: what measures beside its job leaves two places to the main and the production meter.
#[test]
fn a_type_that_measures_beside_its_job_leaves_two_places_and_the_others_do_not() {
    let start = at("2026-12-01T10:00");
    for kind in COUNTED {
        let beside = !METERS.contains(&kind) && !["water_heater", "appliance"].contains(&kind);
        let mut bench = Bench::new(&[1, 2, 3, 4], start);
        many(&mut bench, &format!("Beside {kind}"), 3);
        bench.report(start, 4, 5.000);
        let zone = bench.zone.clone();
        let made = bench
            .rig
            .equipment(&format!("Beside {kind} last"), kind, &zone, &[]);
        let device = bench.rig.device(4);
        let (_, body) = bench.rig.get(&format!("/api/v1/devices/{device}"));
        let energy = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["key"] == "energy")
            .unwrap()["id"]
            .clone();
        let (status, body) = bench.rig.post(
            &format!("/api/v1/equipments/{made}/data-bindings"),
            json!({"deviceDataId": energy, "alias": "energy"}),
        );
        assert_eq!(status, 201, "{body}");
        assert_eq!(bench.values(&made).is_none(), beside, "{kind}");
    }
}

#[test]
fn a_plug_or_a_light_takes_a_place_the_meters_of_the_house_do_not_wait_for() {
    for (name, kind) in [("Lamp", "light_onoff"), ("Plug", "switch")] {
        places_left(name, kind);
    }
}

fn places_left(name: &str, kind: &str) {
    let start = at("2026-12-01T10:00");
    let mut bench = Bench::new(&[1, 2, 3, 4, 5, 6], start);
    for last in 1..=6u8 {
        bench.report(start, last, 5.000);
    }
    let lights: Vec<String> = (1..=4)
        .map(|n| bench.meter(&format!("{name} {n}"), kind, n))
        .collect();
    assert_eq!(bench.tracked(), lights[..3]);
    let said = lines(&format!("{name} 4"));
    assert!(
        said.len() == 1 && said[0].contains("2 left for the meters of the house"),
        "{said:?}"
    );
    // The light without a place keeps its bindings.
    let body = bench.api(&lights[3]);
    assert!(body.to_string().contains("\"alias\":\"energy\""), "{body}");
    let main = bench.meter(&format!("{name} main"), "main_energy_meter", 5);
    let production = bench.meter(&format!("{name} sun"), "energy_production_meter", 6);
    let mut wanted = lights[..3].to_vec();
    wanted.extend([main, production]);
    assert_eq!(bench.tracked(), wanted);
    // Both have theirs: the place of a light that goes is for the light that waits.
    bench
        .rig
        .delete(&format!("/api/v1/equipments/{}", lights[0]));
    assert_eq!(bench.values(&lights[3]), Some([0; 4]));
    assert_eq!(bench.tracked().len(), MAX_ENERGY_METERS);
}

#[test]
fn a_meter_removed_by_any_way_frees_its_place_and_a_waiting_one_starts_at_zero() {
    for way in ["delete", "unbind", "unpair"] {
        let mut bench = Bench::new(&[1, 2, 3, 4, 5, 6], at("2026-12-01T10:00"));
        let all = many(&mut bench, &format!("Way {way}"), 6);
        bench.report(at("2026-12-01T10:10"), 1, 5.100);
        assert_eq!(bench.values(&all[0]), Some([100; 4]));
        match way {
            "delete" => {
                bench.rig.delete(&format!("/api/v1/equipments/{}", all[0]));
            }
            "unbind" => {
                let body = bench.api(&all[0]);
                let binding = body["dataBindings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|b| b["alias"] == "energy")
                    .unwrap()["id"]
                    .as_str()
                    .unwrap()
                    .to_string();
                bench.rig.delete(&format!(
                    "/api/v1/equipments/{}/data-bindings/{binding}",
                    all[0]
                ));
            }
            _ => {
                let device = bench.rig.device(1);
                bench.rig.delete(&format!("/api/v1/devices/{device}"));
            }
        }
        assert_eq!(bench.values(&all[0]), None, "{way}");
        assert_eq!(
            bench.values(&all[5]),
            Some([0; 4]),
            "{way}: the sixth waits no more"
        );
        assert!(bench.rig.home.energy_unsaved(), "{way}");
    }
}

#[test]
fn a_bindings_device_changed_takes_the_new_counter_and_keeps_the_counters() {
    let mut bench = Bench::new(&[1, 2], at("2026-12-01T10:00"));
    bench.report(at("2026-12-01T10:00"), 1, 5.000);
    bench.report(at("2026-12-01T10:00"), 2, 80.000);
    let meter = bench.meter("Moved meter", "energy_meter", 1);
    bench.report(at("2026-12-01T10:10"), 1, 5.050);
    assert_eq!(bench.values(&meter), Some([50; 4]));
    // The binding of `energy` now reads the other plug's data (made while the box was off):
    // the equipment and the file are what a start finds.
    let other = bench.meter("Other meter", "energy_meter", 2);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:11"), true);
    let mut file: Json = serde_json::from_str(&bench.storage.text(ENERGY_FILE).unwrap()).unwrap();
    let other_device = file["meters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["equipmentId"] == other.as_str())
        .unwrap()["deviceId"]
        .clone();
    for entry in file["meters"].as_array_mut().unwrap() {
        if entry["equipmentId"] == meter.as_str() {
            entry["deviceId"] = other_device.clone();
        }
    }
    bench
        .storage
        .files
        .borrow_mut()
        .insert(ENERGY_FILE.into(), file.to_string());
    let home = load_home(&bench.storage, at("2026-12-01T10:12")).unwrap();
    let kept = home.energy().get(&id_of(&meter)).unwrap();
    assert_eq!(
        kept.accounted_wh(),
        None,
        "the plug the binding reads: from its first report"
    );
    assert_eq!(kept.values(), [50; 4], "counters kept");
}

#[test]
fn an_equipment_retyped_keeps_its_place_and_counters_and_a_disabled_one_keeps_counting() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    let (status, body) = bench.rig.put(
        &format!("/api/v1/equipments/{meter}"),
        json!({"type": "switch"}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(bench.values(&meter), Some([60; 4]));
    let (status, body) = bench.rig.put(
        &format!("/api/v1/equipments/{meter}"),
        json!({"enabled": false}),
    );
    assert_eq!(status, 200, "{body}");
    bench.report(at("2026-12-01T10:20"), 1, 12.450);
    assert_eq!(bench.values(&meter), Some([110; 4]));
}

#[test]
fn two_equipments_on_one_plug_are_two_meters_with_the_same_credits() {
    let mut bench = Bench::new(&[1], at("2026-12-01T10:00"));
    bench.report(at("2026-12-01T10:00"), 1, 12.340);
    let first = bench.meter("Twin A", "energy_meter", 1);
    let second = bench.meter("Twin B", "energy_meter", 1);
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    assert_eq!(bench.values(&first), Some([60; 4]));
    assert_eq!(bench.values(&second), Some([60; 4]));
}

// ---- The content, `energy.json` ----

#[test]
fn the_content_round_trips_five_meters_under_the_caps() {
    let mut bench = Bench::new(&[1, 2, 3, 4, 5], at("2026-12-01T10:00"));
    let all = many(&mut bench, "Round", 5);
    for (i, last) in (1..=5u8).enumerate() {
        bench.report(
            at("2026-12-01T10:30"),
            last,
            5.000 + 0.123 * (i as f64 + 1.0),
        );
    }
    let before: Vec<_> = all.iter().map(|m| bench.values(m).unwrap()).collect();
    let text = bench.rig.home.energy_json();
    assert!(
        text.len() < 4_032 && text.len() <= MAX_ENERGY_FILE_BYTES,
        "{}",
        text.len()
    );
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:31"), true);
    assert_eq!(bench.storage.text(ENERGY_FILE).unwrap(), text);
    let storage = bench.storage;
    let mut home = load_home(&storage, at("2026-12-01T10:32")).unwrap();
    let after: Vec<_> = all
        .iter()
        .map(|m| home.energy().get(&id_of(m)).unwrap().values())
        .collect();
    assert_eq!(before, after);
    assert_eq!(home.energy_json(), text, "periods and accounted values too");
    let _ = &mut home;
}

#[test]
fn a_file_that_is_missing_unreadable_of_another_version_or_over_its_cap_starts_every_meter_at_zero()
{
    for (case, content) in [
        ("missing", None),
        ("junk", Some("not json".to_string())),
        ("version", Some(r#"{"version":2,"meters":[]}"#.to_string())),
        (
            "big",
            Some(format!(
                r#"{{"version":1,"meters":[],"pad":"{}"}}"#,
                "x".repeat(9_000)
            )),
        ),
    ] {
        let (mut bench, meter) = nominal("2026-12-01T10:00");
        bench.report(at("2026-12-01T10:10"), 1, 12.400);
        let mut saver = Saver::new(bench.storage, 1);
        bench.save(&mut saver, at("2026-12-01T10:11"), true);
        match content {
            Some(text) => {
                bench
                    .storage
                    .files
                    .borrow_mut()
                    .insert(ENERGY_FILE.into(), text);
            }
            None => {
                bench.storage.files.borrow_mut().remove(ENERGY_FILE);
            }
        }
        let storage = bench.storage;
        let home = load_home(&storage, at("2026-12-01T10:12")).expect(case);
        let m = home.energy().get(&id_of(&meter)).expect(case);
        assert_eq!(m.values(), [0; 4], "{case}");
        assert_eq!(m.accounted_wh(), None, "{case}: from its first report");
    }
}

#[test]
fn an_entry_of_a_missing_equipment_a_sixth_entry_and_a_twin_are_skipped_and_the_rest_loaded() {
    let mut bench = Bench::new(&[1, 2], at("2026-12-01T10:00"));
    bench.report(at("2026-12-01T10:00"), 1, 1.000);
    bench.report(at("2026-12-01T10:00"), 2, 2.000);
    let a = bench.meter("Skip a", "energy_meter", 1);
    let b = bench.meter("Skip b", "energy_meter", 2);
    bench.report(at("2026-12-01T10:10"), 1, 1.010);
    bench.report(at("2026-12-01T10:10"), 2, 2.020);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:11"), true);
    let mut file: Json = serde_json::from_str(&bench.storage.text(ENERGY_FILE).unwrap()).unwrap();
    let meters = file["meters"].as_array_mut().unwrap();
    let mut ghost = meters[0].clone();
    ghost["equipmentId"] = json!("99999999-9999-4999-8999-999999999999");
    let twin = meters[0].clone();
    meters.push(ghost);
    meters.push(twin);
    bench
        .storage
        .files
        .borrow_mut()
        .insert(ENERGY_FILE.into(), file.to_string());
    let storage = bench.storage;
    let home = load_home(&storage, at("2026-12-01T10:12")).unwrap();
    assert_eq!(home.energy().list().len(), 2);
    assert_eq!(home.energy().get(&id_of(&a)).unwrap().values(), [10; 4]);
    assert_eq!(home.energy().get(&id_of(&b)).unwrap().values(), [20; 4]);
}

// ---- A restart, a power cut ----

#[test]
fn a_restart_brings_the_counters_to_the_devices_difference_and_counts_nothing_twice() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:20"), true);
    bench.report(at("2026-12-01T10:40"), 1, 12.460);
    bench.save(&mut saver, at("2026-12-01T10:41"), true);
    let storage = bench.storage;
    let mut home = load_home(&storage, at("2026-12-01T10:45")).unwrap();
    home.observe_wall(at("2026-12-01T10:45"));
    home.tick(at("2026-12-01T10:45"));
    let mut random = random_from(120);
    home.measures(&counter(1, 12.500), at("2026-12-01T10:50"), &mut random)
        .unwrap();
    assert_eq!(
        home.energy().get(&id_of(&meter)).unwrap().values(),
        [160; 4]
    );
}

#[test]
fn a_power_cut_after_a_write_credits_the_wh_since_it_once_to_the_wh() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:20"), true);
    let written = bench.storage.text(ENERGY_FILE).unwrap();
    assert!(written.contains("\"accountedWh\":12400"), "{written}");
    bench.report(at("2026-12-01T10:30"), 1, 12.460);
    // The cut: whatever was not written is gone; the files are those of 10:20.
    let storage = bench.storage;
    let mut home = load_home(&storage, at("2026-12-01T10:45")).unwrap();
    home.observe_wall(at("2026-12-01T10:45"));
    home.tick(at("2026-12-01T10:45"));
    let mut random = random_from(120);
    home.measures(&counter(1, 12.500), at("2026-12-01T10:50"), &mut random)
        .unwrap();
    assert_eq!(
        home.energy().get(&id_of(&meter)).unwrap().values(),
        [160; 4]
    );
}

#[test]
fn a_power_cut_across_midnight_moves_the_lump_into_the_new_day_and_keeps_the_month() {
    let (mut bench, meter) = nominal("2026-12-01T23:00");
    bench.report(at("2026-12-01T23:30"), 1, 12.400);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T23:40"), true);
    bench.report(at("2026-12-01T23:55"), 1, 12.460);
    let storage = bench.storage;
    let mut home = load_home(&storage, at("2026-12-02T00:15")).unwrap();
    home.observe_wall(at("2026-12-02T00:15"));
    home.tick(at("2026-12-02T00:15"));
    let mut random = random_from(120);
    home.measures(&counter(1, 12.500), at("2026-12-02T00:20"), &mut random)
        .unwrap();
    let values = home.energy().get(&id_of(&meter)).unwrap().values();
    // Written at 23:40: 60 Wh; the lump since (100 Wh) is today's; the month and year have 160.
    assert_eq!(values, [100, 100, 160, 160]);
}

// ---- computedData ----

#[test]
fn a_tracked_meters_answer_has_four_computed_data_entries_in_sowels_shape_and_a_light_has_none() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    bench.report(at("2026-12-01T10:20"), 1, 12.520);
    let relay = bench.rig.relay(7);
    let zone = bench.zone.clone();
    let light = bench
        .rig
        .equipment("Plain switch", "switch", &zone, &[&relay]);
    let body = bench.api(&meter);
    let entries = body["computedData"].as_array().expect("computedData");
    let aliases: Vec<&str> = entries
        .iter()
        .map(|e| e["alias"].as_str().unwrap())
        .collect();
    assert_eq!(
        aliases,
        ["energy_hour", "energy_day", "energy_month", "energy_year"]
    );
    for entry in entries {
        assert_eq!(entry["value"], 180);
        assert_eq!(entry["unit"], "Wh");
        assert_eq!(entry["category"], "energy");
        assert_eq!(entry["lastUpdated"], format_iso(at("2026-12-01T10:20")));
        assert_eq!(entry.as_object().unwrap().len(), 5, "{entry}");
    }
    let (status, list) = bench.rig.get("/api/v1/equipments");
    assert_eq!(status, 200);
    for item in list.as_array().unwrap() {
        if item["id"] == meter.as_str() {
            assert!(item["computedData"].is_array());
        }
        if item["id"] == light.as_str() {
            assert!(item.get("computedData").is_none(), "{item}");
        }
    }
}

// ---- The events (live) ----

/// A client of the hub listening to the equipments; the events of the four counters it is sent
/// since its last batch: `(equipmentId, alias, value, previous)`.
struct Listener {
    hub: solite_core::live::LiveHandle,
    id: u64,
}

impl Listener {
    fn new(home: &Home) -> Listener {
        let hub = home.live();
        let id = hub.connect().expect("a free slot");
        assert!(hub.subscribe(id, r#"{"type":"subscribe","topics":["equipments"]}"#));
        Listener { hub, id }
    }

    fn batch(&self) -> Vec<(String, String, Json, Json)> {
        let Some(text) = self.hub.take_batch(self.id) else {
            return Vec::new();
        };
        let events: Vec<Json> = serde_json::from_str(&text).unwrap();
        events
            .into_iter()
            .filter(|e| {
                e["type"] == "equipment.data.changed"
                    && e["alias"].as_str().is_some_and(|a| ALIASES.contains(&a))
            })
            .map(|e| {
                // `previous` is present and null: Sowel's aggregator sends `previous: null`.
                assert!(e.as_object().unwrap().contains_key("previous"), "{e}");
                (
                    e["equipmentId"].as_str().unwrap().to_string(),
                    e["alias"].as_str().unwrap().to_string(),
                    e["value"].clone(),
                    e["previous"].clone(),
                )
            })
            .collect()
    }
}

const ALIASES: [&str; 4] = ["energy_hour", "energy_day", "energy_month", "energy_year"];

#[test]
fn a_meter_reporting_every_10_s_sends_one_group_of_four_events_a_minute_in_order() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    let listener = Listener::new(&bench.rig.home);
    let start = at("2026-12-01T10:00");
    let mut groups: Vec<Vec<(String, String, Json, Json)>> = Vec::new();
    for step in 1..=18u64 {
        bench.report(start + step * 10_000, 1, 12.340 + 0.001 * step as f64);
        let events = listener.batch();
        if !events.is_empty() {
            groups.push(events);
        }
    }
    // At 10:01, 10:02 and 10:03 (the end of each minute): the credit of the minute so far.
    assert_eq!(groups.len(), 3, "{groups:?}");
    for (i, group) in groups.iter().enumerate() {
        let aliases: Vec<&str> = group.iter().map(|e| e.1.as_str()).collect();
        assert_eq!(aliases, ALIASES, "in order");
        assert!(group.iter().all(|e| e.0 == meter && e.3 == Json::Null));
        // The tick of the report at 10:01:00 sends what the reports up to 10:00:50 credited.
        assert_eq!(group[0].2, json!(6 * (i as u64 + 1) - 1), "{i}");
    }
}

#[test]
fn the_hour_boundary_sends_four_events_for_every_meter_the_idle_one_too_with_the_hour_at_zero() {
    let mut bench = Bench::new(&[1, 2], at("2026-12-01T10:00"));
    let all = many(&mut bench, "Hourly", 2);
    bench.report(at("2026-12-01T10:30"), 1, 5.040);
    let listener = Listener::new(&bench.rig.home);
    bench.tick(at("2026-12-01T10:59"));
    assert!(listener.batch().is_empty());
    bench.tick(at("2026-12-01T11:00"));
    let events = listener.batch();
    assert_eq!(events.len(), 8, "{events:?}");
    for meter in &all {
        let mine: Vec<_> = events.iter().filter(|e| e.0 == *meter).collect();
        let aliases: Vec<&str> = mine.iter().map(|e| e.1.as_str()).collect();
        assert_eq!(aliases, ALIASES);
        assert_eq!(mine[0].2, json!(0), "the hour starts again");
    }
}

#[test]
fn with_no_client_listening_no_event_is_built() {
    let (mut bench, _meter) = nominal("2026-12-01T10:00");
    let built = bench.rig.home.live().events_built();
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    bench.tick(at("2026-12-01T11:00"));
    bench.tick(at("2026-12-01T11:01"));
    assert_eq!(bench.rig.home.live().events_built(), built);
}

#[test]
fn a_start_at_11_05_from_a_content_of_10_40_sends_the_first_group_at_the_first_turn_then_at_12() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:30"), 1, 12.400);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:40"), true);
    let mut home = load_home(&bench.storage, at("2026-12-01T11:05")).unwrap();
    let listener = Listener::new(&home);
    home.observe_wall(at("2026-12-01T11:05"));
    home.tick(at("2026-12-01T11:05"));
    let events = listener.batch();
    let aliases: Vec<&str> = events.iter().map(|e| e.1.as_str()).collect();
    assert_eq!(aliases, ALIASES, "{events:?}");
    assert_eq!(events[0].2, json!(0), "the hour was closed");
    assert_eq!(events[1].2, json!(60), "the day kept");
    assert!(events.iter().all(|e| e.0 == meter));
    home.tick(at("2026-12-01T11:30"));
    assert!(listener.batch().is_empty());
    home.tick(at("2026-12-01T11:59"));
    assert!(listener.batch().is_empty());
    home.tick(at("2026-12-01T12:00"));
    assert_eq!(listener.batch().len(), 4);
}

#[test]
fn the_clock_not_set_across_an_hour_sends_no_hourly_event_and_the_setting_sends_one_group() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:40"), true);
    let mut home = load_home(&bench.storage, NO_CLOCK).unwrap();
    let listener = Listener::new(&home);
    let mut now = NO_CLOCK;
    for _ in 0..3 {
        now += 3_600_000;
        home.observe_wall(now);
        home.tick(now);
    }
    assert!(
        listener.batch().is_empty(),
        "no hourly event without a clock"
    );
    let set = at("2026-12-01T12:05");
    home.observe_wall(set);
    home.tick(set);
    assert_eq!(
        listener.batch().len(),
        4,
        "one group at the clock's setting"
    );
    let _ = meter;
}

// ---- The saver (`energy.json`) ----

fn writes(bench: &Bench) -> usize {
    bench.storage.writes(ENERGY_FILE)
}

/// A bench whose place write is done: a tracked meter, the saver started at 10:00.
fn saved_meter() -> (Bench, String, Saver<&'static MemStorage>) {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    let mut saver = Saver::new(bench.storage, at("2026-12-01T10:00"));
    bench.save(&mut saver, at("2026-12-01T10:00"), false);
    assert_eq!(writes(&bench), 1, "the place is written at the next turn");
    (bench, meter, saver)
}

#[test]
fn a_credit_is_written_at_30_minutes_not_before_and_one_write_is_one_at_30() {
    let (mut bench, _meter, mut saver) = saved_meter();
    bench.report(at("2026-12-01T10:05"), 1, 12.400);
    for minute in [6, 10, 29] {
        bench.save(&mut saver, at("2026-12-01T10:00") + minute * 60_000, false);
        assert_eq!(writes(&bench), 1, "{minute} min");
    }
    bench.save(&mut saver, at("2026-12-01T10:29") + 59_999, false);
    assert_eq!(writes(&bench), 1);
    bench.save(&mut saver, at("2026-12-01T10:30"), false);
    assert_eq!(writes(&bench), 2);
    assert!(
        bench
            .storage
            .text(ENERGY_FILE)
            .unwrap()
            .contains("\"accountedWh\":12400")
    );
}

#[test]
fn thirty_minutes_with_no_change_write_nothing() {
    let (mut bench, _meter, mut saver) = saved_meter();
    for minute in [10, 30, 31, 61] {
        bench.save(&mut saver, at("2026-12-01T10:00") + minute * 60_000, false);
    }
    assert_eq!(writes(&bench), 1);
}

#[test]
fn a_stop_and_a_flush_write_at_once_and_a_hold_stops_everything_but_the_stop() {
    use solite_core::engine::SaveControl;
    let (mut bench, _meter) = nominal("2026-12-01T10:00");
    let control: &'static SaveControl = Box::leak(Box::new(SaveControl::new()));
    let mut saver = Saver::new(bench.storage, at("2026-12-01T10:00")).with_control(control);
    bench.save(&mut saver, at("2026-12-01T10:00"), false);
    assert_eq!(writes(&bench), 1);
    control.hold();
    bench.report(at("2026-12-01T10:05"), 1, 12.400);
    bench.save(&mut saver, at("2026-12-01T10:40"), false);
    assert_eq!(writes(&bench), 1, "held");
    control.ask_flush();
    bench.save(&mut saver, at("2026-12-01T10:41"), false);
    assert_eq!(writes(&bench), 2, "flushed at once");
    control.hold();
    bench.report(at("2026-12-01T10:42"), 1, 12.450);
    bench.save(&mut saver, at("2026-12-01T10:43"), false);
    assert_eq!(writes(&bench), 2);
    bench.save(&mut saver, at("2026-12-01T10:44"), true);
    assert_eq!(writes(&bench), 3, "a stop writes whatever the hold");
}

#[test]
fn a_meter_taking_its_place_is_written_at_the_next_turn_then_not_before_30_minutes() {
    let mut bench = Bench::new(&[1, 2], at("2026-12-01T10:00"));
    bench.report(at("2026-12-01T10:00"), 1, 1.000);
    bench.report(at("2026-12-01T10:00"), 2, 2.000);
    let _first = bench.meter("Placed 1", "energy_meter", 1);
    let mut saver = Saver::new(bench.storage, at("2026-12-01T10:00"));
    bench.save(&mut saver, at("2026-12-01T10:00"), false);
    assert_eq!(writes(&bench), 1);
    bench.tick(at("2026-12-01T10:10"));
    let _second = bench.meter("Placed 2", "energy_meter", 2);
    bench.save(&mut saver, at("2026-12-01T10:10"), false);
    assert_eq!(writes(&bench), 2, "at the next turn");
    bench.report(at("2026-12-01T10:15"), 1, 1.010);
    bench.save(&mut saver, at("2026-12-01T10:29"), false);
    assert_eq!(writes(&bench), 2);
    bench.save(&mut saver, at("2026-12-01T10:40"), false);
    assert_eq!(writes(&bench), 3, "30 minutes after the last write");
}

#[test]
fn a_cut_ten_minutes_after_a_meters_first_write_brings_the_counters_to_the_difference_since_the_place()
 {
    let (mut bench, meter, mut saver) = saved_meter();
    bench.report(at("2026-12-01T10:05"), 1, 12.400);
    bench.report(at("2026-12-01T10:10"), 1, 12.450);
    // The cut: no write since the first (accounted 12,340). The start finds that file.
    let mut home = load_home(&bench.storage, at("2026-12-01T10:15")).unwrap();
    home.observe_wall(at("2026-12-01T10:15"));
    home.tick(at("2026-12-01T10:15"));
    let mut random = random_from(120);
    home.measures(&counter(1, 12.500), at("2026-12-01T10:16"), &mut random)
        .unwrap();
    assert_eq!(
        home.energy().get(&id_of(&meter)).unwrap().values(),
        [160; 4]
    );
    let _ = &mut saver;
}

#[test]
fn the_gate_closed_then_opened_writes_nothing_but_at_a_stop_and_counts_30_minutes_from_the_opening()
{
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut bench, _meter) = nominal("2026-12-01T10:00");
    let open = Arc::new(AtomicBool::new(false));
    let gate = Arc::clone(&open);
    let mut saver = Saver::new(bench.storage, at("2026-12-01T10:00"))
        .with_gate(move || gate.load(Ordering::SeqCst));
    bench.save(&mut saver, at("2026-12-01T10:00"), false);
    bench.save(&mut saver, at("2026-12-01T10:40"), false);
    assert_eq!(writes(&bench), 0, "closed");
    open.store(true, Ordering::SeqCst);
    bench.save(&mut saver, at("2026-12-01T10:45"), false);
    assert_eq!(
        writes(&bench),
        1,
        "the place, due at once, written at the opening"
    );
    bench.report(at("2026-12-01T10:50"), 1, 12.400);
    bench.save(&mut saver, at("2026-12-01T11:14"), false);
    assert_eq!(writes(&bench), 1);
    bench.save(&mut saver, at("2026-12-01T11:15"), false);
    assert_eq!(writes(&bench), 2, "30 minutes after the write");
    // A stop writes with the gate closed.
    open.store(false, Ordering::SeqCst);
    bench.report(at("2026-12-01T11:16"), 1, 12.450);
    bench.save(&mut saver, at("2026-12-01T11:17"), false);
    assert_eq!(writes(&bench), 2);
    bench.save(&mut saver, at("2026-12-01T11:18"), true);
    assert_eq!(writes(&bench), 3);
}

#[test]
fn a_write_that_fails_is_shown_once_stays_unsaved_and_is_tried_at_the_next_interval() {
    let (mut bench, _meter) = nominal("2026-12-01T10:00");
    let shown = std::sync::Arc::new(Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&shown);
    let mut saver = Saver::new(bench.storage, at("2026-12-01T10:00"))
        .with_sink(move |m| sink.lock().unwrap().push(m.to_string()));
    bench
        .storage
        .fail_file
        .replace(Some(ENERGY_FILE.to_string()));
    bench.save(&mut saver, at("2026-12-01T10:00"), false);
    assert_eq!(writes(&bench), 1);
    assert_eq!(
        shown.lock().unwrap().len(),
        1,
        "{:?}",
        shown.lock().unwrap()
    );
    assert!(bench.rig.home.energy_unsaved());
    bench.save(&mut saver, at("2026-12-01T10:29"), false);
    assert_eq!(writes(&bench), 1, "not before the next interval");
    bench.storage.fail_file.replace(None);
    bench.save(&mut saver, at("2026-12-01T10:30"), false);
    assert_eq!(writes(&bench), 2);
    assert!(!bench.rig.home.energy_unsaved());
}

#[test]
fn a_backup_reading_the_files_leaves_the_content_due_and_it_is_written_at_the_next_turn_after() {
    let (mut bench, _meter) = nominal("2026-12-01T10:00");
    let mut saver = Saver::new(bench.storage, at("2026-12-01T10:00"));
    let ticket = bench.rig.home.backup_begin(false).unwrap();
    assert!(ticket.hold_for_export());
    bench.save(&mut saver, at("2026-12-01T10:00"), false);
    assert_eq!(writes(&bench), 0, "skipped while the export streams");
    drop(ticket);
    bench.save(&mut saver, at("2026-12-01T10:00") + 1_000, false);
    assert_eq!(writes(&bench), 1);
}

// ---- Reset, restore ----

#[test]
fn a_factory_reset_removes_energy_json_and_empties_the_meters() {
    let (mut bench, _meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    let files = support::SharedFiles::default();
    files.put(ENERGY_FILE, &bench.rig.home.energy_json());
    bench
        .rig
        .home
        .set_impact_storage(std::sync::Arc::new(files.clone()));
    bench
        .rig
        .home
        .factory_reset(at("2026-12-01T10:20"))
        .unwrap();
    assert!(
        files.text(ENERGY_FILE).is_none(),
        "removed through the storage"
    );
    assert!(bench.rig.home.energy().list().is_empty());
    assert!(!bench.rig.home.energy_unsaved(), "nothing to write back");
}

#[test]
fn a_restore_keeps_the_boxs_counters_of_the_equipments_the_home_still_has_and_drops_the_others() {
    let mut bench = Bench::new(&[1, 2], at("2026-12-01T10:00"));
    bench.report(at("2026-12-01T10:00"), 1, 1.000);
    bench.report(at("2026-12-01T10:00"), 2, 2.000);
    let kept = bench.meter("Kept meter", "energy_meter", 1);
    let gone = bench.meter("Gone meter", "energy_meter", 2);
    bench.report(at("2026-12-01T10:10"), 1, 1.010);
    bench.report(at("2026-12-01T10:10"), 2, 2.020);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:11"), true);
    // The restored home has only the first equipment (the archive has no `energy.json`).
    let text = bench.storage.text("equipments.json").unwrap();
    let mut list: Json = serde_json::from_str(&text).unwrap();
    list.as_array_mut()
        .unwrap()
        .retain(|e| e["id"] == kept.as_str());
    bench
        .storage
        .files
        .borrow_mut()
        .insert("equipments.json".into(), list.to_string());
    let home = load_home(&bench.storage, at("2026-12-01T10:12")).unwrap();
    assert_eq!(home.energy().get(&id_of(&kept)).unwrap().values(), [10; 4]);
    assert!(home.energy().get(&id_of(&gone)).is_none());
}

#[test]
fn a_restore_onto_a_box_with_no_energy_json_credits_nothing_until_the_next_reports_delta() {
    let (mut bench, meter) = nominal("2026-12-01T10:00");
    bench.report(at("2026-12-01T10:10"), 1, 12.400);
    let mut saver = Saver::new(bench.storage, 1);
    bench.save(&mut saver, at("2026-12-01T10:11"), true);
    bench.storage.files.borrow_mut().remove(ENERGY_FILE);
    // A week later: the stored counter (12.400) is old, the plug reads 19.400.
    let start = at("2026-12-08T10:12");
    let mut home = load_home(&bench.storage, start).unwrap();
    let m = home.energy().get(&id_of(&meter)).unwrap();
    assert_eq!((m.values(), m.accounted_wh()), ([0; 4], None));
    home.observe_wall(start);
    home.tick(start);
    assert_eq!(home.energy().get(&id_of(&meter)).unwrap().values(), [0; 4]);
    let mut random = random_from(120);
    home.measures(&counter(1, 19.400), start + 1_000, &mut random)
        .unwrap();
    let m = home.energy().get(&id_of(&meter)).unwrap();
    assert_eq!((m.values(), m.accounted_wh()), ([0; 4], Some(19_400)));
    home.measures(&counter(1, 19.440), start + 61_000, &mut random)
        .unwrap();
    assert_eq!(home.energy().get(&id_of(&meter)).unwrap().values(), [40; 4]);
}

#[test]
fn the_archive_of_this_release_holds_energy_json_plain_within_its_bound() {
    let file = solite_core::backup::ARCHIVE_FILES
        .iter()
        .find(|f| f.name == ENERGY_FILE)
        .expect("energy.json is in the archive (spec 108)");
    assert!(!file.encrypted);
    assert_eq!(file.max_bytes, solite_core::energy::MAX_ENERGY_FILE_BYTES);
    assert_eq!(
        solite_core::backup::ARCHIVE_FILES.len(),
        solite_core::backup::FIXED_FILES
    );
}

// ---- The slots of `energy.slots` (the in-memory medium, as `power_cut_slots.rs`) ----

/// A medium of the slot file that can lose power at its first write: nothing written, the sector
/// left blank, or half written.
struct Medium {
    bytes: Vec<u8>,
    cut: Option<u8>,
}

impl solite_core::engine::SlotMedium for Medium {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        let at = usize::try_from(offset).unwrap();
        buf.copy_from_slice(&self.bytes[at..at + buf.len()]);
        Ok(())
    }

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> std::io::Result<()> {
        let at = usize::try_from(offset).unwrap();
        if let Some(kind) = self.cut {
            match kind {
                0 => {}
                1 => self.bytes[at..at + bytes.len()].fill(0xFF),
                _ => {
                    let half = bytes.len() / 2;
                    self.bytes[at..at + half].copy_from_slice(&bytes[..half]);
                    self.bytes[at + half..at + bytes.len()].fill(0xFF);
                }
            }
            return Err(std::io::Error::other("power cut"));
        }
        self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

#[test]
fn an_energy_write_cut_in_its_slot_leaves_the_previous_one_and_a_report_brings_the_difference() {
    use solite_core::engine::{ENERGY_REGIONS, Slots, file_bytes};
    for kind in 0..3u8 {
        let (mut bench, meter) = nominal("2026-12-01T10:00");
        let size = usize::try_from(file_bytes(&ENERGY_REGIONS)).unwrap();
        let mut slots = Slots::new(
            Medium {
                bytes: vec![0; size],
                cut: None,
            },
            &ENERGY_REGIONS,
        );
        bench.report(at("2026-12-01T10:10"), 1, 12.400);
        slots
            .save(ENERGY_FILE, bench.rig.home.energy_json().as_bytes())
            .unwrap();
        bench.report(at("2026-12-01T10:30"), 1, 12.460);
        slots.medium_mut().cut = Some(kind);
        let second = bench.rig.home.energy_json();
        assert!(
            slots.save(ENERGY_FILE, second.as_bytes()).is_err(),
            "{kind}"
        );
        // The power is back: a new reader over the same bytes finds the first write.
        let mut medium = slots.into_medium();
        medium.cut = None;
        let mut slots = Slots::new(medium, &ENERGY_REGIONS);
        let kept = String::from_utf8(slots.load(ENERGY_FILE).unwrap().expect("a slot")).unwrap();
        // A sector left blank or not written reads as the first write; one whose first half
        // landed (all of this payload, under 2 KB) is a whole second write: either is a valid slot.
        assert!(
            kept.contains("\"accountedWh\":12400")
                || (kind == 2 && kept.contains("\"accountedWh\":12460")),
            "{kind}: {kept}"
        );
        let mut saver = Saver::new(bench.storage, 1);
        bench.save(&mut saver, at("2026-12-01T10:31"), true);
        bench
            .storage
            .files
            .borrow_mut()
            .insert(ENERGY_FILE.into(), kept);
        let mut home = load_home(&bench.storage, at("2026-12-01T10:45")).unwrap();
        home.observe_wall(at("2026-12-01T10:45"));
        home.tick(at("2026-12-01T10:45"));
        let mut random = random_from(120);
        home.measures(&counter(1, 12.500), at("2026-12-01T10:50"), &mut random)
            .unwrap();
        assert_eq!(
            home.energy().get(&id_of(&meter)).unwrap().values(),
            [160; 4],
            "{kind}"
        );
    }
}
