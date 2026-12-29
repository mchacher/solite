//! A year of history (spec 116, D145): what is recorded, the hour that ends and the saver's writes,
//! the days closed, a stop, a cut, a reset, and the three routes read back against Sowel's shape
//! (`src/api/routes/history.ts`, `HistoryPoint` and `HistoryQueryResult` of `src/shared/types.ts`).
//! The saver writes to `RingMem`, which counts every `ring_write` (a flash write on the box).

mod ring_mem;
mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ring_mem::RingMem;
use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, handle_stream};
use solite_core::devices::{Devices, Id, format_iso};
use solite_core::engine::{RETRY_MS, Saver};
use solite_core::history::ring::{
    FILE_BYTES, HOUR_USED, SECTOR, decode_directory, decode_hour, dir_offset, encode_directory,
    hour_offset, pick_directory,
};
use solite_core::home::Home;
use solite_core::radio::measures::{Measure, Value as MeasureValue};
use solite_core::radio::{MeasureEvent, Sender};
use support::{HOST, PORT, Rig, T0, eui, humidity, motion, temperature};

const MIN: u64 = 60_000;
const HOUR: u64 = 3_600_000;
const DAY: u64 = 86_400_000;
/// 2026-11-21T00:00:00Z.
const DAY0: u64 = T0 / DAY * DAY;

struct Env {
    rig: Rig,
    ring: RingMem,
    saver: Saver<RingMem>,
    equipment: String,
}

impl Env {
    /// A home with a sensor in an equipment, a saver on an empty ring, the clock at `now`; the
    /// first tick has run: the directory read, the history ready.
    fn at(now: u64) -> Env {
        let mut rig = Rig::new();
        rig.now = now;
        let device = rig.sensor(0x50);
        let zone = rig.zone("Garage");
        let equipment = rig.equipment("Sensor", "sensor", &zone, &[&device]);
        let ring = RingMem::new();
        rig.home.set_impact_storage(Arc::new(ring.clone()));
        let saver = Saver::new(ring.clone(), now);
        let mut env = Env {
            rig,
            ring,
            saver,
            equipment,
        };
        env.tick().unwrap();
        env
    }

    fn tick(&mut self) -> Result<(), String> {
        self.run_tick(false)
    }

    fn stop(&mut self) -> Result<(), String> {
        self.run_tick(true)
    }

    fn run_tick(&mut self, stopping: bool) -> Result<(), String> {
        let home = Mutex::new(std::mem::replace(&mut self.rig.home, Home::new(0)));
        let result = self.saver.tick(&home, self.rig.now, stopping);
        self.rig.home = home.into_inner().unwrap();
        result
    }

    fn at_time(&mut self, now: u64) -> &mut Env {
        self.rig.now = now;
        self
    }

    /// A reading of the sensor's temperature at the rig's time (no loop turn: fast).
    fn temp(&mut self, value: f64) {
        self.read(&temperature(0x50, value));
    }

    fn read(&mut self, event: &MeasureEvent) {
        self.rig
            .home
            .measures(event, self.rig.now, &mut *self.rig.random)
            .unwrap();
    }

    fn get(&mut self, query: &str) -> Value {
        let path = format!("/api/v1/history/{}/temperature?{query}", self.equipment);
        let (status, body) = self.rig.get(&path);
        assert_eq!(status, 200, "{path}: {body}");
        body
    }

    fn values(&mut self, query: &str) -> Vec<f64> {
        let body = self.get(query);
        body["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["value"].as_f64().unwrap())
            .collect()
    }

    /// A box that starts again on `ring` (the same equipments and ids, a new home and saver).
    fn restart(&mut self, ring: RingMem) {
        let devices = self.rig.home.devices.snapshot();
        let (zones, equipments) = (
            self.rig.home.zones().list().to_vec(),
            self.rig.home.equipments().list().to_vec(),
        );
        self.rig.home =
            Home::from_parts(Devices::from_list(devices), zones, equipments, self.rig.now);
        self.rig.home.set_impact_storage(Arc::new(ring.clone()));
        self.saver = Saver::new(ring.clone(), self.rig.now);
        self.ring = ring;
    }

    fn place_count(&self) -> usize {
        self.rig.home.history().len()
    }
}

fn iso(ms: u64) -> String {
    format_iso(ms).replace(':', "%3A")
}

// ---------------------------------------------------------------- what is recorded

#[test]
fn sowels_default_rule_decides_what_is_recorded() {
    use solite_core::history::recorded;
    for (alias, category) in [
        ("temperature", "temperature"),
        ("battery", "battery"),
        ("voltage", "voltage"),
        ("position", "shutter_position"),
        ("state", "on_off_state"),
        ("setpoint", "measure"),
        ("power", "measure"),
        ("co2", "co2"),
        ("humidity", "humidity"),
        ("temperature", "temperature_water"),
        ("temperature", "temperature_soil"),
        ("temperature", "temperature_other"),
        ("humidity", "humidity_soil"),
        ("humidity", "humidity_other"),
    ] {
        assert!(recorded(alias, category), "{alias}/{category}");
    }
    for (alias, category) in [
        ("brightness", "light_brightness"),
        ("color_temp", "light_color_temp"),
        ("power_factor", "power_factor"),
        ("energy", "energy"),
        ("energy_total", "energy"),
        ("energy_total", "power"),
        ("rain_today", "rain"),
        ("sum_rain_1", "rain"),
        ("wind_angle", "wind"),
        ("j1_temperature", "temperature"),
        ("other", "measure"),
    ] {
        assert!(!recorded(alias, category), "{alias}/{category}");
    }
}

#[test]
fn booleans_not_finite_values_and_readings_before_ready_are_not_recorded() {
    let mut rig = Rig::new();
    rig.now = DAY0 + 8 * HOUR;
    let garage = rig.garage();
    let ring = RingMem::new();
    rig.home.set_impact_storage(Arc::new(ring.clone()));
    // Before the first tick (not ready): nothing.
    rig.home
        .measures(
            &support::luminosity(support::PIR, 120.0),
            rig.now,
            &mut *rig.random,
        )
        .unwrap();
    assert!(rig.home.history().is_empty(), "not ready");
    let mut env = Env {
        rig,
        ring: ring.clone(),
        saver: Saver::new(ring, DAY0 + 8 * HOUR),
        equipment: garage.motion_equipment.clone(),
    };
    env.tick().unwrap();
    // A boolean (motion) and a number (luminosity) of the same equipment.
    env.read(&motion(support::PIR, true));
    env.read(&support::luminosity(support::PIR, 120.0));
    env.read(&support::luminosity(support::PIR, f64::NAN));
    let (_, body) = env
        .rig
        .get(&format!("/api/v1/history/{}", garage.motion_equipment));
    assert_eq!(body["aliases"], json!(["illuminance"]), "{body}");
    assert_eq!(env.place_count(), 1);
}

#[test]
fn a_plug_has_series_for_power_current_and_voltage_only() {
    let mut rig = Rig::new();
    rig.now = DAY0 + 8 * HOUR;
    let e = eui(0x61);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("PLG01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0006, 0x0702, 0x0B04], rig.now, &mut *rig.random)
        .unwrap();
    let measure = |kind: &'static str, value: f64, unit: &'static str| Measure {
        kind,
        value: MeasureValue::Number(value),
        unit,
        device_value: None,
    };
    let event = |kwh: f64, watts: f64| MeasureEvent {
        sender: Sender::Eui64(eui(0x61)),
        endpoint: 1,
        measures: vec![
            measure("energy_total", kwh, "kWh"),
            measure("power", watts, "W"),
            measure("current", watts / 230.0, "A"),
            measure("mains_voltage", 230.4, "V"),
            measure("power_factor", 0.98, ""),
        ],
    };
    rig.home
        .measures(&event(1.0, 100.0), rig.now, &mut *rig.random)
        .unwrap();
    let device = rig.device(0x61);
    let zone = rig.zone("Cellar");
    let equipment = rig.equipment("Boiler", "water_heater", &zone, &[&device]);
    let ring = RingMem::new();
    rig.home.set_impact_storage(Arc::new(ring.clone()));
    let mut env = Env {
        rig,
        ring: ring.clone(),
        saver: Saver::new(ring, DAY0 + 8 * HOUR),
        equipment: equipment.clone(),
    };
    env.tick().unwrap();
    env.read(&event(1.1, 120.0));
    let (_, body) = env.rig.get(&format!("/api/v1/history/{equipment}"));
    let mut aliases: Vec<&str> = body["aliases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    aliases.sort_unstable();
    assert_eq!(aliases, ["current", "power", "voltage"], "{body}");
}

#[test]
fn a_clock_not_set_records_nothing_makes_no_file_and_reads_the_directory() {
    let mut rig = Rig::new();
    rig.now = 5_000;
    let device = rig.sensor(0x50);
    let zone = rig.zone("Garage");
    let equipment = rig.equipment("Sensor", "sensor", &zone, &[&device]);
    let ring = RingMem::new();
    rig.home.set_impact_storage(Arc::new(ring.clone()));
    let mut env = Env {
        rig,
        ring: ring.clone(),
        saver: Saver::new(ring.clone(), 5_000),
        equipment: equipment.clone(),
    };
    env.tick().unwrap();
    env.temp(21.0);
    env.rig.now = 5_000 + HOUR;
    env.tick().unwrap();
    assert!(env.rig.home.history().is_empty());
    assert!(!env.rig.home.history_ready());
    assert_eq!(ring.ring_writes() + ring.makes(), 0);
    assert!(ring.ring().is_none());
    // The clock is set: the history is ready.
    env.rig.now = DAY0 + 8 * HOUR;
    env.tick().unwrap();
    assert!(env.rig.home.history_ready());
}

// ---------------------------------------------------------------- the hour

#[test]
fn a_reading_every_minute_for_an_hour_makes_twelve_five_minute_means() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    for minute in 0..60u64 {
        env.at_time(DAY0 + 8 * HOUR + minute * MIN)
            .temp(minute as f64);
    }
    // The hour is in RAM: served from it, no file.
    let values = env.values(&format!(
        "aggregation=raw&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 9 * HOUR - 1)
    ));
    assert_eq!(values.len(), 12);
    for (slot, value) in values.iter().enumerate() {
        assert!(
            (value - (5.0 * slot as f64 + 2.0)).abs() < 1e-3,
            "slot {slot}: {value}"
        );
    }
    assert!(env.ring.ring().is_none(), "nothing written yet");
}

/// A temperature every minute from `DAY0`, `minutes` of them, the saver ticking at every full hour
/// (after that minute's reading); the value of minute `m` is `15 + hour of day + (m % 60) / 100`.
fn week(env: &mut Env, minutes: u64) {
    for m in 0..minutes {
        env.at_time(DAY0 + m * MIN);
        let value = 15.0 + (m / 60 % 24) as f64 + (m % 60) as f64 / 100.0;
        env.temp(value);
        if m % 60 == 0 && m > 0 {
            env.tick().unwrap();
        }
    }
}

#[test]
fn a_week_at_a_reading_a_minute_reads_back_in_five_minutes_hours_and_days_and_costs_one_write_an_hour_and_one_a_day()
 {
    let mut env = Env::at(DAY0);
    let minutes = 7 * 24 * 60;
    week(&mut env, minutes);
    // The last reading is at 23:59 of the 7th day: its hour (167) is in progress, in RAM.
    let now = DAY0 + (minutes - 1) * MIN;
    assert_eq!(env.rig.now, now);
    // 167 hours written and 6 days closed (days 0 to 5); no other write.
    assert_eq!(env.ring.makes(), 1);
    assert_eq!(
        env.ring.ring_writes(),
        167 + 6,
        "{:?}",
        env.ring.sectors().len()
    );
    // Raw: 3 queries of 48 hours and one of 24 give the 2016 points of the 7 days.
    let mut raw = Vec::new();
    for (from, span) in [(0, 48), (48, 48), (96, 48), (144, 24)] {
        let from = DAY0 + from * HOUR;
        let body = env.get(&format!(
            "aggregation=raw&from={}&to={}",
            iso(from),
            iso(from + span * HOUR - 1)
        ));
        assert_eq!(body["resolution"], "raw");
        for p in body["points"].as_array().unwrap() {
            raw.push((
                p["time"].as_str().unwrap().to_string(),
                p["value"].as_f64().unwrap(),
            ));
        }
    }
    assert_eq!(raw.len(), 2016);
    for (i, (time, value)) in raw.iter().enumerate() {
        let (hour, slot) = (i / 12, i % 12);
        assert_eq!(
            *time,
            format_iso(DAY0 + hour as u64 * HOUR + slot as u64 * 5 * MIN)
        );
        let expected = 15.0 + (hour % 24) as f64 + (5.0 * slot as f64 + 2.0) / 100.0;
        assert!(
            (value - expected).abs() < 2e-3,
            "point {i}: {value} vs {expected}"
        );
    }
    // Hourly: 168 points with the mean, min and max of the 5-minute means.
    let body = env.get(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0),
        iso(now)
    ));
    let hours = body["points"].as_array().unwrap();
    assert_eq!(
        (body["resolution"].as_str(), hours.len()),
        (Some("1h"), 168)
    );
    for (i, p) in hours.iter().enumerate() {
        let base = 15.0 + (i % 24) as f64;
        assert!((p["value"].as_f64().unwrap() - (base + 0.295)).abs() < 2e-3);
        assert!((p["min"].as_f64().unwrap() - (base + 0.02)).abs() < 2e-3);
        assert!((p["max"].as_f64().unwrap() - (base + 0.57)).abs() < 2e-3);
    }
    // Daily: 7 points (6 closed days and today from its hours).
    let body = env.get(&format!(
        "aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(now)
    ));
    let days = body["points"].as_array().unwrap();
    assert_eq!((body["resolution"].as_str(), days.len()), (Some("1d"), 7));
    for p in days {
        assert!((p["value"].as_f64().unwrap() - 26.795).abs() < 3e-3, "{p}");
        assert!((p["min"].as_f64().unwrap() - 15.02).abs() < 3e-3, "{p}");
        assert!((p["max"].as_f64().unwrap() - 38.57).abs() < 3e-3, "{p}");
    }
    assert_eq!(days[0]["time"], format_iso(DAY0));
    // Every read stayed within one call of 8 KiB.
    assert!(env.ring.read_calls().iter().all(|n| *n <= 8192));
}

#[test]
fn the_first_hour_makes_the_ring_with_its_directory_in_one_write_and_a_new_hour_is_one_sector() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    assert_eq!((env.ring.makes(), env.ring.ring_writes()), (1, 1));
    let sectors = env.ring.sectors();
    assert_eq!(
        sectors[0],
        [0, SECTOR as u64, hour_offset(hour(DAY0 + 8 * HOUR))],
        "directory A, directory B (the same: no older copy B wins), then the hour"
    );
    let ring = env.ring.ring().unwrap();
    assert_eq!(ring.len() as u64, FILE_BYTES);
    let dir = decode_directory(&ring[..SECTOR]).unwrap();
    assert_eq!(dir.entries.iter().flatten().count(), 1);
    assert_eq!(
        dir.entries.iter().flatten().next().unwrap().alias,
        "temperature"
    );
    // The second hour: the sector of the hour only, no directory.
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    env.tick().unwrap();
    assert_eq!(env.ring.sectors()[1], [hour_offset(hour(DAY0 + 9 * HOUR))]);
    assert_eq!(env.ring.makes(), 1, "made once");
}

fn hour(ms: u64) -> u32 {
    (ms / HOUR) as u32
}

#[test]
fn the_first_hour_of_the_day_closes_the_day_from_its_24_hour_records() {
    let mut env = Env::at(DAY0);
    // Day 0 at 20 degrees in hours 0 to 22, 30 in hour 23, a reading in day 1.
    for h in 0..24u64 {
        env.at_time(DAY0 + h * HOUR + 10 * MIN)
            .temp(if h == 23 { 30.0 } else { 20.0 });
        if h > 0 {
            env.tick().unwrap();
        }
    }
    let writes = env.ring.ring_writes();
    env.at_time(DAY + MIN + DAY0).temp(5.0);
    env.tick().unwrap();
    // The hour 23 write and the day's close.
    assert_eq!(env.ring.ring_writes(), writes + 2);
    let body = env.get(&format!(
        "aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + DAY)
    ));
    let day = &body["points"][0];
    assert_eq!(day["time"], format_iso(DAY0));
    let mean = (23.0 * 20.0 + 30.0) / 24.0;
    assert!(
        (day["value"].as_f64().unwrap() - mean).abs() < 2e-3,
        "{day}"
    );
    assert_eq!(
        (day["min"].as_f64(), day["max"].as_f64()),
        (Some(20.0), Some(30.0))
    );
}

#[test]
fn the_hour_boundary_before_the_saver_took_it_keeps_the_hour_as_the_closed_hour() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    // 9:01 and 10:01: the saver did not run. 8 is lost when 9 ends, 9 waits as the closed hour.
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 10 * HOUR)
    ));
    assert_eq!(values, [20.0, 21.0], "both served from RAM");
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 11 * HOUR)
    ));
    assert_eq!(
        values,
        [21.0, 22.0],
        "hour 8 is lost, 9 is the closed hour, 10 in progress"
    );
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), 1);
    // Hour 9 written; 10 follows at the end of its own hour.
    env.at_time(DAY0 + 11 * HOUR + MIN).temp(23.0);
    env.tick().unwrap();
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 12 * HOUR)
    ));
    assert_eq!(values, [21.0, 22.0, 23.0]);
}

// ---------------------------------------------------------------- series, places, since

#[test]
fn a_renamed_equipment_and_a_rebound_device_keep_their_series_and_a_rebound_alias_its_place() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.temp(20.0);
    assert_eq!(env.place_count(), 1);
    let (status, body) = env.rig.put(
        &format!("/api/v1/equipments/{}", env.equipment),
        json!({"name": "Renamed"}),
    );
    assert_eq!(status, 200, "{body}");
    env.at_time(DAY0 + 8 * HOUR + MIN).temp(22.0);
    assert_eq!(env.place_count(), 1);
    assert_eq!(env.values("aggregation=raw"), [21.0]);
    // The binding removed, then bound again with the same alias: the place was not freed.
    let (_, equipment) = env
        .rig
        .get(&format!("/api/v1/equipments/{}", env.equipment));
    let binding = equipment["dataBindings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["alias"] == "temperature")
        .unwrap()
        .clone();
    let (status, _) = env.rig.delete(&format!(
        "/api/v1/equipments/{}/data-bindings/{}",
        env.equipment,
        binding["id"].as_str().unwrap()
    ));
    assert_eq!(status, 204);
    let (status, body) = env.rig.post(
        &format!("/api/v1/equipments/{}/data-bindings", env.equipment),
        json!({"deviceDataId": binding["deviceDataId"], "alias": "temperature"}),
    );
    assert_eq!(status, 201, "{body}");
    env.at_time(DAY0 + 8 * HOUR + 2 * MIN).temp(24.0);
    assert_eq!(env.place_count(), 1);
    assert_eq!(
        env.values("aggregation=raw"),
        [22.0],
        "the mean of 20, 22 and 24, same place"
    );
}

/// Sensors `0x60..0x60+n` bound each in an equipment, a rig and its saver ready.
fn many(n: u8) -> (Env, Vec<(u8, String)>) {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    let zone = env.rig.zone("Rooms");
    let mut list = Vec::new();
    for last in 0x60..0x60 + n {
        let device = env.rig.sensor(last);
        let eq = env
            .rig
            .equipment(&format!("S{last}"), "sensor", &zone, &[&device]);
        list.push((last, eq));
    }
    (env, list)
}

fn full_event(last: u8, value: f64) -> MeasureEvent {
    let number = |kind: &'static str, value: f64, unit: &'static str| Measure {
        kind,
        value: MeasureValue::Number(value),
        unit,
        device_value: None,
    };
    MeasureEvent {
        sender: Sender::Eui64(eui(last)),
        endpoint: 1,
        measures: vec![
            number("temperature", value, "°C"),
            number("humidity", value, "%"),
            number("battery", value, "%"),
        ],
    }
}

#[test]
fn the_33rd_series_is_not_recorded_while_32_live_and_a_dead_place_is_freed_for_it() {
    // 11 sensors x 3 aliases = 33 series wanted, plus the first sensor's temperature = 34.
    let (mut env, list) = many(11);
    for (last, _) in &list {
        env.read(&full_event(*last, 20.0));
    }
    env.temp(20.0);
    assert_eq!(env.place_count(), 32, "32 places taken");
    // Reading again changes nothing: the check is spared until something is removed.
    for _ in 0..3 {
        for (last, _) in &list {
            env.read(&full_event(*last, 21.0));
        }
    }
    assert_eq!(env.place_count(), 32);
    // One equipment deleted: the next new series frees its places and is recorded.
    let (_, doomed) = &list[0];
    let (status, _) = env.rig.delete(&format!("/api/v1/equipments/{doomed}"));
    assert_eq!(status, 204);
    env.temp(25.0);
    assert!(env.place_count() <= 32);
    let (_, body) = env.rig.get(&format!("/api/v1/history/{}", env.equipment));
    assert_eq!(
        body["aliases"],
        json!(["temperature"]),
        "recorded in a freed place: {body}"
    );
}

#[test]
fn a_freed_place_reused_shows_none_of_the_old_series() {
    let (mut env, list) = many(10);
    for (last, _) in &list {
        env.read(&full_event(*last, 11.0));
    }
    assert_eq!(env.place_count(), 30);
    env.tick().unwrap();
    // Hour after hour: the old series fill the places and the directory.
    env.at_time(DAY0 + 9 * HOUR + MIN);
    for (last, _) in &list {
        env.read(&full_event(*last, 12.0));
    }
    env.tick().unwrap();
    // The first sensor's equipment goes; three more series (the sensor 0x50's) take the rest.
    let (_, first) = list[0].clone();
    let (status, _) = env.rig.delete(&format!("/api/v1/equipments/{first}"));
    assert_eq!(status, 204);
    let device = env.rig.sensor(0x7A);
    let zone = env.rig.zone("New");
    let new = env.rig.equipment("New", "sensor", &zone, &[&device]);
    env.at_time(DAY0 + 9 * HOUR + 10 * MIN);
    env.temp(1.0);
    env.read(&full_event(0x7A, 99.0));
    env.read(&full_event(0x7B, 99.0));
    let (_, body) = env.rig.get(&format!("/api/v1/history/{new}"));
    let aliases = body["aliases"].as_array().unwrap().len();
    assert!(aliases >= 1, "{body}");
    let path = format!("/api/v1/history/{new}/temperature?aggregation=1h&from=-3d");
    let (_, body) = env.rig.get(&path);
    for point in body["points"].as_array().unwrap() {
        assert_eq!(point["value"], 99.0, "only the new series' data: {body}");
    }
    assert_eq!(body["points"].as_array().unwrap().len(), 1, "{body}");
}

#[test]
fn an_alias_of_over_64_bytes_is_not_recorded() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    let long = "é".repeat(33); // 66 bytes
    use solite_core::equipments::Alias;
    let mut history = solite_core::history::History::new();
    history.set_ready(DAY0 + 8 * HOUR, None);
    let id = Id::from_random([5; 16]);
    history.record(&id, &Alias::new(&long), 1.0, DAY0 + 8 * HOUR, &|_, _| true);
    assert!(history.is_empty());
    history.record(&id, &Alias::new("ok"), 1.0, DAY0 + 8 * HOUR, &|_, _| true);
    assert_eq!(history.len(), 1);
    env.temp(1.0);
}

#[test]
fn the_clock_back_a_little_drops_the_reading_and_back_an_hour_restarts_the_hour() {
    let mut env = Env::at(DAY0 + 8 * HOUR + 30 * MIN);
    env.temp(20.0);
    // Back 10 minutes within the hour (a closed 5 minutes): dropped.
    env.at_time(DAY0 + 8 * HOUR + 20 * MIN).temp(99.0);
    env.at_time(DAY0 + 8 * HOUR + 35 * MIN);
    assert_eq!(env.values("aggregation=raw"), [20.0]);
    // Back 3 hours: the hour in progress restarts at the new time.
    env.at_time(DAY0 + 5 * HOUR + 20 * MIN).temp(10.0);
    let from = iso(DAY0 + 5 * HOUR);
    let values = env.values(&format!(
        "aggregation=raw&from={from}&to={}",
        iso(DAY0 + 6 * HOUR)
    ));
    assert_eq!(values, [10.0], "the new time");
    // Nothing of the 8 o'clock hour is served past `now`.
    let values = env.values(&format!(
        "aggregation=raw&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 9 * HOUR)
    ));
    assert!(values.is_empty());
    // Recording goes on, and a tick writes only what is in the new hours.
    env.at_time(DAY0 + 6 * HOUR + MIN).temp(11.0);
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), 1);
}

// ---------------------------------------------------------------- the saver

#[test]
fn a_making_that_fails_waits_for_its_day_and_ram_keeps_the_hours() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.ring.fail_make(true);
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), 0);
    // The medium recovers within the hour; a making tried again only after a day.
    env.ring.fail_make(false);
    env.at_time(DAY0 + 9 * HOUR + 30 * MIN).tick().unwrap();
    assert_eq!(
        env.ring.ring_writes(),
        0,
        "a failed making waits for its day"
    );
    env.at_time(DAY0 + 9 * HOUR + DAY + 30 * MIN);
    env.temp(22.0);
    env.tick().unwrap();
    assert_eq!(env.ring.makes(), 1, "made after the day");
}

#[test]
fn a_failed_hour_write_is_tried_again_and_written_when_the_medium_recovers() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), 1);
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    env.ring.fail_writes(true);
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), 1, "the write failed");
    // Not again before the retry time; then, the medium back, written: nothing lost.
    env.ring.fail_writes(false);
    env.rig.now += 1000;
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), 1, "waits RETRY_MS");
    env.rig.now += RETRY_MS;
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), 2);
    let ring = env.ring.ring().unwrap();
    let dir = pick_directory(
        decode_directory(&ring[..SECTOR]),
        decode_directory(&ring[SECTOR..]),
    )
    .unwrap()
    .0;
    let h = hour(DAY0 + 9 * HOUR);
    let at = hour_offset(h) as usize;
    assert!(decode_hour(&ring[at..at + HOUR_USED], dir.file_id, h).is_some());
}

#[test]
fn a_hold_over_two_hour_ends_loses_the_first_closed_hour_and_writes_the_second_at_release() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    let writes = env.ring.ring_writes();
    // Held (no tick runs): hours 10 and 11 end.
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    env.at_time(DAY0 + 11 * HOUR + MIN).temp(23.0);
    assert_eq!(env.ring.ring_writes(), writes, "nothing written while held");
    env.tick().unwrap();
    // Hour 8 was written; hour 9 (closed first) was lost when 10 ended; 10 is written at the
    // release; 11 is in progress.
    assert_eq!(env.ring.ring_writes(), writes + 1);
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 9 * HOUR),
        iso(DAY0 + 12 * HOUR)
    ));
    assert_eq!(values, [22.0, 23.0]);
}

#[test]
fn a_stop_that_saves_writes_the_hour_in_progress_and_a_start_loads_it_back_even_with_the_clock_set_late()
 {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 2 * MIN).temp(20.0);
    env.at_time(DAY0 + 8 * HOUR + 7 * MIN).temp(30.0);
    env.at_time(DAY0 + 8 * HOUR + 20 * MIN);
    env.stop().unwrap();
    assert_eq!(
        env.ring.ring_writes(),
        1,
        "the partial hour, with the ring made"
    );
    // A start: the clock is set 10 minutes later; a reading arrives at once.
    let ring = env.ring.clone();
    env.at_time(DAY0 + 8 * HOUR + 40 * MIN);
    env.restart(ring);
    env.temp(40.0); // not ready yet: not recorded, nothing overwritten
    assert!(env.rig.home.history().is_empty());
    env.tick().unwrap();
    assert!(env.rig.home.history_ready());
    env.at_time(DAY0 + 8 * HOUR + 41 * MIN).temp(50.0);
    // The earlier means are there and the hour goes on.
    let values = env.values(&format!(
        "aggregation=raw&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 9 * HOUR)
    ));
    assert_eq!(values, [20.0, 30.0, 50.0]);
}

#[test]
fn a_cut_loses_only_the_hour_in_progress() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    env.at_time(DAY0 + 9 * HOUR + 20 * MIN).temp(25.0);
    // No stop: the ring as the cut leaves it.
    let cut = env.ring.fork();
    env.at_time(DAY0 + 9 * HOUR + 30 * MIN);
    env.restart(cut);
    env.tick().unwrap();
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 10 * HOUR)
    ));
    assert_eq!(values, [20.0], "hour 8 is back, hour 9 (in RAM) is lost");
}

#[test]
fn a_cut_during_a_day_sectors_write_loses_no_closed_day() {
    let mut env = Env::at(DAY0);
    // Two days: hours 1 to 23 of each, written; day 0 closed, then day 1 with the write torn.
    for h in 1..24u64 {
        env.at_time(DAY0 + h * HOUR + 5 * MIN).temp(10.0);
        env.tick().unwrap();
    }
    env.at_time(DAY0 + DAY + 5 * MIN).temp(10.0);
    env.tick().unwrap();
    assert_eq!(
        env.get(&format!(
            "aggregation=1d&from={}&to={}",
            iso(DAY0),
            iso(DAY0 + DAY)
        ))["points"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    for h in 1..24u64 {
        env.at_time(DAY0 + DAY + h * HOUR + 5 * MIN).temp(12.0);
        env.tick().unwrap();
    }
    // The first tick of day 2 writes hour 23 (one call), then closes day 1: that second call's
    // day sector is torn by the cut.
    let calls = Arc::new(AtomicUsize::new(0));
    let (ring, seen) = (env.ring.clone(), Arc::clone(&calls));
    env.ring.on_write(move || {
        if seen.fetch_add(1, Ordering::SeqCst) == 1 {
            ring.tear_next(0, 2000);
        }
    });
    env.at_time(DAY0 + 2 * DAY + MIN);
    env.tick().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2, "hour 23, then the day");
    env.ring.on_write(|| {});
    // Day 1's sector (copy B) is torn, copy A holds day 0: the box starts again on that ring.
    let cut = env.ring.fork();
    env.at_time(DAY0 + 2 * DAY + 2 * MIN);
    env.restart(cut);
    env.tick().unwrap();
    let body = env.get(&format!(
        "aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + 2 * DAY)
    ));
    let days = body["points"].as_array().unwrap();
    assert!(!days.is_empty(), "{body}");
    assert_eq!(
        days[0]["time"],
        format_iso(DAY0),
        "the closed day 0 is still there"
    );
    assert!(
        (days[0]["value"].as_f64().unwrap() - 10.0).abs() < 2e-3,
        "{body}"
    );
}

#[test]
fn a_box_off_over_midnight_closes_the_missing_day_at_the_next_start() {
    let mut env = Env::at(DAY0);
    for h in 1..24u64 {
        env.at_time(DAY0 + h * HOUR + 5 * MIN).temp(18.0);
        env.tick().unwrap();
    }
    // The hour 23 is the one in progress: a stop writes it as it is, but never closes the day.
    env.at_time(DAY0 + 23 * HOUR + 40 * MIN);
    env.stop().unwrap();
    let before = env.ring.ring_writes();
    let ring = env.ring.clone();
    // The box is off at midnight and starts the next morning.
    env.at_time(DAY0 + DAY + 8 * HOUR);
    env.restart(ring);
    env.tick().unwrap();
    assert_eq!(
        env.ring.ring_writes(),
        before + 1,
        "the day closed once at the start"
    );
    let body = env.get(&format!(
        "aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + DAY)
    ));
    assert_eq!(body["points"].as_array().unwrap().len(), 1, "{body}");
    assert!((body["points"][0]["value"].as_f64().unwrap() - 18.0).abs() < 2e-3);
    // Once: a second start finds it closed.
    let ring = env.ring.clone();
    env.restart(ring);
    env.tick().unwrap();
    assert_eq!(env.ring.ring_writes(), before + 1);
}

#[test]
fn a_clock_that_jumps_forward_three_days_leaves_no_records_for_the_gap() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 3 * DAY + 8 * HOUR + 10 * MIN).temp(30.0);
    env.tick().unwrap();
    env.at_time(DAY0 + 3 * DAY + 9 * HOUR + MIN).temp(31.0);
    env.tick().unwrap();
    let body = env.get(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + 4 * DAY)
    ));
    let points = body["points"].as_array().unwrap();
    let values: Vec<f64> = points
        .iter()
        .map(|p| p["value"].as_f64().unwrap())
        .collect();
    assert_eq!(values, [20.0, 30.0, 31.0], "nothing for the gap: {body}");
}

#[test]
fn a_directory_write_that_fails_leaves_the_hour_unwritten_and_both_are_written_next() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    // A second series appears in hour 9, so hour 10's write carries a directory change.
    env.read(&humidity(0x50, 55.0));
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    env.ring.fail_writes(true);
    env.tick().unwrap();
    assert_eq!(
        env.ring.ring_writes(),
        1,
        "neither the directory nor the hour"
    );
    env.ring.fail_writes(false);
    env.rig.now += RETRY_MS;
    env.tick().unwrap();
    let sectors = env.ring.sectors();
    assert_eq!(
        sectors[1].len(),
        2,
        "the directory, then the hour: {sectors:?}"
    );
    assert!(sectors[1][0] < 2 * SECTOR as u64);
    let ring = env.ring.ring().unwrap();
    let dir = pick_directory(
        decode_directory(&ring[..SECTOR]),
        decode_directory(&ring[SECTOR..]),
    )
    .unwrap()
    .0;
    assert_eq!(dir.entries.iter().flatten().count(), 2);
}

#[test]
fn a_read_error_retries_and_never_makes_the_file_again() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    let ring = env.ring.ring().unwrap();
    let file_id = decode_directory(&ring[..SECTOR]).unwrap().file_id;
    // A start where the first read of the directory fails: retried, not remade.
    let same = env.ring.clone();
    env.restart(same.clone());
    same.fail_next_read();
    env.tick().unwrap();
    assert!(!env.rig.home.history_ready(), "the read failed");
    env.rig.now += RETRY_MS;
    env.tick().unwrap();
    assert!(env.rig.home.history_ready());
    assert_eq!(same.makes(), 1, "never made again");
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    env.tick().unwrap();
    let ring = same.ring().unwrap();
    assert_eq!(decode_directory(&ring[..SECTOR]).unwrap().file_id, file_id);
    assert_eq!(same.makes(), 1);
}

#[test]
fn a_failure_at_a_stop_is_logged_and_the_stop_is_ok() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.ring.fail_writes(true);
    env.ring.fail_make(true);
    assert_eq!(env.stop(), Ok(()));
}

#[test]
fn a_file_missing_at_start_is_made_at_the_first_write_and_a_wrong_size_is_made_again() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    let first_id = decode_directory(&env.ring.ring().unwrap()[..SECTOR])
        .unwrap()
        .file_id;
    // A file of the wrong size: removed and made again at the next write, with a new file id;
    // the old content is never served.
    let ring = env.ring.clone();
    let mut bytes = ring.ring().unwrap();
    bytes.truncate(10 * SECTOR);
    ring.put_ring(Some(bytes));
    env.at_time(DAY0 + 9 * HOUR + 30 * MIN);
    env.restart(ring.clone());
    env.tick().unwrap();
    assert!(ring.ring().is_none(), "removed");
    env.temp(30.0);
    assert_eq!(env.values("aggregation=raw"), [30.0], "no old data");
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(31.0);
    env.tick().unwrap();
    let bytes = ring.ring().unwrap();
    assert_eq!(bytes.len() as u64, FILE_BYTES);
    let second_id = decode_directory(&bytes[..SECTOR]).unwrap().file_id;
    assert_ne!(first_id, second_id);
    assert_eq!(
        env.values(&format!(
            "aggregation=1h&from={}&to={}",
            iso(DAY0 + 8 * HOUR),
            iso(DAY0 + 11 * HOUR)
        )),
        [30.0, 31.0]
    );
}

#[test]
fn a_partition_too_full_to_make_the_ring_is_tried_again_after_a_day_and_ram_keeps_recording() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.ring.set_free(Some(100_000));
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    assert_eq!(env.ring.attempts(), 0, "the free space is read first");
    // The routes answer the hours in RAM.
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 10 * HOUR)
    ));
    assert_eq!(values, [20.0, 21.0]);
    // A day later, with room: made.
    env.ring.set_free(Some(10_000_000));
    env.at_time(DAY0 + 9 * HOUR + 20 * MIN).tick().unwrap();
    assert_eq!(env.ring.attempts(), 0, "not before the day");
    env.at_time(DAY0 + DAY + 10 * HOUR).temp(22.0);
    env.tick().unwrap();
    assert!(env.ring.makes() == 1);
}

// ---------------------------------------------------------------- the factory reset and the restore

#[test]
fn a_factory_reset_removes_the_ring_and_the_next_file_has_a_new_id_and_none_of_the_old_data() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    let old_id = decode_directory(&env.ring.ring().unwrap()[..SECTOR])
        .unwrap()
        .file_id;
    // An hour taken before the reset by a saver that is slow: simulated by resetting right after
    // the reading that closes hour 9, before the tick.
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    let removals = env.ring.removals();
    env.rig.home.factory_reset(env.rig.now).unwrap();
    assert!(env.ring.removals() > removals);
    assert!(env.ring.ring().is_none(), "history.ring removed");
    assert!(env.rig.home.history().is_empty(), "places emptied");
    env.tick().unwrap();
    assert!(
        env.ring.ring().is_none(),
        "the hour taken before the reset is not written"
    );
    // A new equipment and its readings make a new file.
    let device = env.rig.sensor(0x70);
    let zone = env.rig.zone("Again");
    let equipment = env.rig.equipment("Again", "sensor", &zone, &[&device]);
    env.at_time(DAY0 + 11 * HOUR + 10 * MIN);
    env.read(&temperature(0x70, 5.0));
    env.at_time(DAY0 + 12 * HOUR + MIN);
    env.read(&temperature(0x70, 6.0));
    env.tick().unwrap();
    let bytes = env.ring.ring().unwrap();
    assert_ne!(decode_directory(&bytes[..SECTOR]).unwrap().file_id, old_id);
    let (_, body) = env.rig.get(&format!(
        "/api/v1/history/{equipment}/temperature?aggregation=1h&from=-3d"
    ));
    assert_eq!(body["points"].as_array().unwrap().len(), 2, "{body}");
}

#[test]
fn a_restore_leaves_the_ring_as_it_is() {
    // The ring is not in the backup and not in `engine`'s restored files: a restart on the same
    // storage with the same equipments continues the series.
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    let bytes = env.ring.ring().unwrap();
    let ring = env.ring.clone();
    env.restart(ring.clone());
    env.at_time(DAY0 + 9 * HOUR + 10 * MIN);
    env.tick().unwrap();
    assert_eq!(ring.ring().unwrap(), bytes, "untouched");
    env.temp(25.0);
    assert_eq!(
        env.place_count(),
        1,
        "the series of the kept equipment continues in its place"
    );
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 10 * HOUR)
    ));
    assert_eq!(values, [20.0, 25.0]);
}

// ---------------------------------------------------------------- the routes

#[test]
fn the_aliases_are_read_from_ram_with_no_storage_call() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.temp(20.0);
    env.ring.clear_reads();
    let (status, body) = env.rig.get(&format!("/api/v1/history/{}", env.equipment));
    assert_eq!((status, &body), (200, &json!({"aliases": ["temperature"]})));
    assert!(env.ring.read_calls().is_empty());
}

#[test]
fn the_answer_has_sowels_shape_and_auto_picks_sowels_resolution() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + MIN).temp(21.4);
    let body = env.get("from=-3h");
    let keys: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["category", "dataType", "points", "resolution"]);
    assert_eq!(
        (body["resolution"].as_str(), body["dataType"].as_str()),
        (Some("raw"), Some("number"))
    );
    assert_eq!(body["category"], "temperature");
    let point = body["points"][0].as_object().unwrap();
    assert_eq!(point.len(), 2, "no min or max on a raw point: {point:?}");
    assert_eq!(point["value"], 21.4);
    assert!(point["time"].as_str().unwrap().ends_with(":00.000Z"));
    // `auto`: 6 h raw, 24 h and 7 d hourly, 30 d and a year daily.
    for (from, resolution) in [
        ("-6h", "raw"),
        // Sowel's hours are not rounded down: 6 h 1 min is over 6 hours.
        ("-361m", "1h"),
        ("-7h", "1h"),
        ("-24h", "1h"),
        ("-7d", "1h"),
        ("-30d", "1d"),
        ("-365d", "1d"),
    ] {
        assert_eq!(
            env.get(&format!("from={from}"))["resolution"],
            resolution,
            "{from}"
        );
    }
    // Sowel's default: `from=-24h`, hourly.
    assert_eq!(env.get("")["resolution"], "1h");
    // A 3-day `raw` is answered as `1h`.
    let body = env.get("aggregation=raw&from=-3d");
    assert_eq!(body["resolution"], "1h");
    assert_eq!(body["points"][0]["min"], 21.4);
    assert_eq!(body["points"][0]["max"], 21.4);
}

#[test]
fn power_follows_sowels_auto_rule_raw_up_to_24_hours_then_hourly_whatever_the_length() {
    let plan = solite_core::history::Plan::resolution;
    use solite_core::history::{Aggregation, Resolution};
    let power = Some("power");
    assert_eq!(
        plan(Aggregation::Auto, 0, 24 * HOUR, power),
        Resolution::Raw
    );
    assert_eq!(
        plan(Aggregation::Auto, 0, 24 * HOUR + 1, power),
        Resolution::Hour,
        "Sowel's hours are not rounded down"
    );
    assert_eq!(
        plan(Aggregation::Auto, 0, 25 * HOUR, power),
        Resolution::Hour
    );
    // Sowel's `autoResolution` never gives a power `1d`: `1h`, over a week and a year too.
    for days in [7, 8, 30, 365] {
        assert_eq!(
            plan(Aggregation::Auto, 0, days * DAY, power),
            Resolution::Hour,
            "{days} days"
        );
    }
    // The other categories: raw to 6 hours, hourly to 168, daily beyond.
    let other = Some("temperature");
    assert_eq!(
        plan(Aggregation::Auto, 0, 24 * HOUR, other),
        Resolution::Hour
    );
    assert_eq!(plan(Aggregation::Auto, 0, 6 * HOUR, other), Resolution::Raw);
    assert_eq!(
        plan(Aggregation::Auto, 0, 6 * HOUR + 1, other),
        Resolution::Hour
    );
    assert_eq!(
        plan(Aggregation::Auto, 0, 168 * HOUR, other),
        Resolution::Hour
    );
    assert_eq!(
        plan(Aggregation::Auto, 0, 168 * HOUR + 1, other),
        Resolution::Day
    );
    // The box's own bound: a `raw` over 48 hours is `1h`.
    assert_eq!(plan(Aggregation::Raw, 0, 48 * HOUR, power), Resolution::Raw);
    assert_eq!(
        plan(Aggregation::Raw, 0, 48 * HOUR + 1, power),
        Resolution::Hour
    );
}

#[test]
fn the_sparkline_is_the_means_of_the_last_day_oldest_first_gaps_skipped() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    for (half, value) in [(0u64, 10.0), (1, 11.0), (3, 13.0)] {
        env.at_time(DAY0 + 8 * HOUR + half * 30 * MIN + MIN)
            .temp(value);
    }
    env.rig.now = DAY0 + 8 * HOUR + 3 * 30 * MIN + 2 * MIN;
    let (status, body) = env.rig.get(&format!(
        "/api/v1/history/sparkline/{}/temperature",
        env.equipment
    ));
    assert_eq!(status, 200);
    let values: Vec<f64> = body["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(
        values,
        [10.0, 11.0, 13.0],
        "the half hour with no reading skipped"
    );
    // A day later nothing is left in the 48 half hours.
    env.rig.now = DAY0 + 8 * HOUR + 2 * DAY;
    let (_, body) = env.rig.get(&format!(
        "/api/v1/history/sparkline/{}/temperature",
        env.equipment
    ));
    assert_eq!(body, json!({"values": []}));
}

#[test]
fn the_routes_refuse_what_sowels_refuse() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    let unknown = "11111111-1111-4111-8111-111111111111";
    for path in [
        format!("/api/v1/history/{unknown}"),
        format!("/api/v1/history/{unknown}/temperature"),
        format!("/api/v1/history/sparkline/{unknown}/temperature"),
    ] {
        let (status, body) = env.rig.get(&path);
        assert_eq!(
            (status, body["error"].as_str()),
            (404, Some("Equipment not found")),
            "{path}"
        );
    }
    let equipment = env.equipment.clone();
    let (status, body) = env.rig.get(&format!(
        "/api/v1/history/{equipment}/temperature?aggregation=2h"
    ));
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body["error"],
        "Invalid aggregation. Must be: raw, 1h, 1d, or auto"
    );
    let (status, _) = env.rig.get(&format!(
        "/api/v1/history/{equipment}/temperature?from=yesterday"
    ));
    assert_eq!(status, 400);
    let (status, body) = env.rig.get(&format!("/api/v1/history/{equipment}/nothing"));
    assert_eq!(
        (status, &body["points"], &body["dataType"]),
        (200, &json!([]), &json!("number"))
    );
    for path in ["/api/v1/history/status", "/api/v1/history/retention"] {
        let (status, _) = env.rig.get(path);
        assert_eq!(status, 404, "{path}");
    }
    let (status, _) = env.rig.put(
        &format!("/api/v1/history/{equipment}/temperature"),
        json!({}),
    );
    assert_eq!(status, 405);
}

#[test]
fn a_range_past_the_retention_before_the_series_empty_or_reversed_has_no_points() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + MIN).temp(20.0);
    // Before the series began (it began at hour 8).
    assert!(
        env.values(&format!(
            "aggregation=raw&from={}&to={}",
            iso(DAY0),
            iso(DAY0 + 7 * HOUR)
        ))
        .is_empty()
    );
    // `from` after `to`.
    assert!(
        env.values(&format!(
            "aggregation=raw&from={}&to={}",
            iso(DAY0 + 9 * HOUR),
            iso(DAY0 + 8 * HOUR)
        ))
        .is_empty()
    );
    // An empty range.
    assert!(
        env.values(&format!(
            "aggregation=raw&from={}&to={}",
            iso(DAY0 + 8 * HOUR + 30 * MIN),
            iso(DAY0 + 8 * HOUR + 31 * MIN)
        ))
        .is_empty()
    );
    // A year ago.
    assert!(
        env.values(&format!(
            "aggregation=1d&from={}&to={}",
            iso(DAY0 - 400 * DAY),
            iso(DAY0 - 380 * DAY)
        ))
        .is_empty()
    );
    // A 3-day `raw` is never over 600 points.
    let body = env.get("aggregation=raw&from=-10d");
    assert!(body["points"].as_array().unwrap().len() <= 600);
    assert_eq!(body["resolution"], "1h");
}

#[test]
fn a_ring_that_cannot_be_read_or_is_missing_gives_the_hours_in_ram_with_a_200() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    let path = format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 11 * HOUR)
    );
    assert_eq!(env.values(&path), [20.0, 21.0, 22.0]);
    env.ring.fail_reads(true);
    assert_eq!(
        env.values(&path),
        [21.0, 22.0],
        "only the closed hour and the hour in progress"
    );
    env.ring.fail_reads(false);
    env.ring.put_ring(None);
    assert_eq!(env.values(&path), [21.0, 22.0]);
}

#[test]
fn the_reads_run_with_the_homes_lock_released_and_in_calls_of_at_most_8_kib() {
    let mut env = Env::at(DAY0);
    week(&mut env, 3 * 24 * 60);
    env.ring.clear_reads();
    // Take the home out of the rig into a lock, answer the request as the host does: the lock is
    // let go before the ticket reads the ring.
    let now = env.rig.now;
    let home = Arc::new(Mutex::new(std::mem::replace(
        &mut env.rig.home,
        Home::new(0),
    )));
    env.ring.probe_home(Arc::clone(&home));
    let path = format!(
        "/api/v1/history/{}/temperature?aggregation=1h&from=-3d",
        env.equipment
    );
    let request = Request {
        method: "GET",
        path: &path,
        host: Some(HOST),
        port: PORT,
        reach: Reach::Loopback,
        content_type: None,
        authorization: None,
        content_length: None,
        body: b"",
    };
    let reply = {
        let mut home = home.lock().unwrap();
        handle_stream(&mut home, &request, now, &mut *env.rig.random)
    };
    let Reply::HistoryRead(ticket) = reply else {
        panic!("a ticket");
    };
    let response = ticket.response();
    assert_eq!(response.status, 200);
    let (free, busy) = env.ring.probe_counts();
    assert!(free > 0 && busy == 0, "free {free}, busy {busy}");
    assert!(env.ring.read_calls().iter().all(|n| *n <= 8192));
    let body: Value = serde_json::from_str(&response.body.unwrap()).unwrap();
    assert!(body["points"].as_array().unwrap().len() >= 48);
    env.ring.clear_probe();
    env.rig.home = Arc::try_unwrap(home).ok().unwrap().into_inner().unwrap();
}

#[test]
fn only_the_headers_and_the_places_cells_are_read() {
    let mut env = Env::at(DAY0);
    week(&mut env, 2 * 24 * 60);
    env.ring.clear_reads();
    let _ = env.get("aggregation=1h&from=-48h");
    // 48 hours at 84 bytes (a header and a cell), well under a sector each.
    let total: usize = env.ring.read_calls().iter().sum();
    assert!(total <= 48 * 84 + 84, "{total}");
}

#[test]
fn the_answer_text_is_the_same_json_as_sowels_shapes() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + MIN).temp(21.4);
    env.at_time(DAY0 + 8 * HOUR + 6 * MIN).temp(100.0);
    let path = format!(
        "/api/v1/history/{}/temperature?aggregation=raw&from=-3h",
        env.equipment
    );
    let response = env.rig.raw("GET", &path, "");
    let text = response.body.unwrap();
    assert!(text.starts_with("{\"points\":[{\"time\":\""), "{text}");
    let parsed: Value = serde_json::from_str(&text).unwrap();
    let expected = json!({
        "points": [
            {"time": format_iso(DAY0 + 8 * HOUR), "value": 21.4},
            {"time": format_iso(DAY0 + 8 * HOUR + 5 * MIN), "value": 100.0},
        ],
        "resolution": "raw", "dataType": "number", "category": "temperature",
    });
    assert_eq!(parsed["points"][0], expected["points"][0]);
    assert_eq!(parsed["points"][1]["value"].as_f64(), Some(100.0));
    assert_eq!(
        (
            &parsed["resolution"],
            &parsed["dataType"],
            &parsed["category"]
        ),
        (
            &expected["resolution"],
            &expected["dataType"],
            &expected["category"]
        )
    );
}

#[test]
fn a_big_answer_stays_under_600_points() {
    let mut env = Env::at(DAY0);
    week(&mut env, 3 * 24 * 60);
    let body = env.get("aggregation=raw&from=-48h");
    assert_eq!(body["resolution"], "raw");
    assert!(body["points"].as_array().unwrap().len() <= 600);
    // 48 hours not aligned on the 5 minutes overlap 577 of them.
    assert_eq!(body["points"].as_array().unwrap().len(), 577);
}

#[test]
fn a_write_still_failing_when_the_next_hour_ends_loses_that_hour_and_the_new_one_is_recorded() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    env.ring.fail_writes(true);
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    env.tick().unwrap();
    env.at_time(DAY0 + 11 * HOUR + MIN).temp(23.0);
    env.tick().unwrap();
    env.ring.fail_writes(false);
    env.rig.now += RETRY_MS;
    env.tick().unwrap();
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(DAY0 + 8 * HOUR),
        iso(DAY0 + 12 * HOUR)
    ));
    assert_eq!(
        values,
        [20.0, 22.0, 23.0],
        "hour 9 (21) was lost, the others kept"
    );
}

#[test]
fn a_factory_reset_while_the_saver_writes_drops_the_hour_it_took() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    let now = env.rig.now;
    let home = Arc::new(Mutex::new(std::mem::replace(
        &mut env.rig.home,
        Home::new(0),
    )));
    let during = Arc::clone(&home);
    // The reset comes while the ring is being made, with the home's lock let go.
    env.ring.on_write(move || {
        during.lock().unwrap().factory_reset(now).unwrap();
    });
    env.saver.tick(&home, now, false).unwrap();
    env.ring.on_write(|| {});
    env.rig.home = Arc::try_unwrap(home).ok().unwrap().into_inner().unwrap();
    assert!(env.rig.home.history().is_empty());
    assert_eq!(
        env.rig.home.history().file_id(),
        0,
        "the file made before the reset is not adopted"
    );
    let old_id = decode_directory(&env.ring.ring().unwrap()[..SECTOR])
        .unwrap()
        .file_id;
    // A new equipment, its readings: the stale file is removed and made again, with a new id.
    let device = env.rig.sensor(0x70);
    let zone = env.rig.zone("Again");
    let equipment = env.rig.equipment("Again", "sensor", &zone, &[&device]);
    env.at_time(DAY0 + 10 * HOUR + 10 * MIN);
    env.read(&temperature(0x70, 5.0));
    env.at_time(DAY0 + 11 * HOUR + MIN);
    env.read(&temperature(0x70, 6.0));
    env.tick().unwrap();
    let bytes = env.ring.ring().unwrap();
    assert_ne!(decode_directory(&bytes[..SECTOR]).unwrap().file_id, old_id);
    let (_, body) = env.rig.get(&format!(
        "/api/v1/history/{equipment}/temperature?aggregation=1h&from=-3d"
    ));
    let values: Vec<f64> = body["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["value"].as_f64().unwrap())
        .collect();
    assert_eq!(values, [5.0, 6.0], "nothing of the old file: {body}");
}

#[test]
fn a_place_reused_mid_day_counts_none_of_the_old_series_in_the_day() {
    let mut env = Env::at(DAY0);
    let zone = env.rig.zone("Rooms");
    let mut list = Vec::new();
    for last in 0x60..0x6A {
        let device = env.rig.sensor(last);
        list.push((
            last,
            env.rig
                .equipment(&format!("S{last}"), "sensor", &zone, &[&device]),
        ));
    }
    // 10 sensors x 3 aliases and the first sensor's temperature and humidity: the 32 places.
    let others = |env: &mut Env, value: f64, skip: Option<u8>| {
        for (last, _) in &list {
            if Some(*last) != skip {
                env.read(&full_event(*last, value));
            }
        }
        env.temp(value);
        env.read(&humidity(0x50, value));
    };
    for h in 0..13u64 {
        env.at_time(DAY0 + h * HOUR + 5 * MIN);
        others(&mut env, 100.0, None);
        env.tick().unwrap();
    }
    assert_eq!(env.place_count(), 32);
    // The first of the 10 goes; a new sensor takes places mid-day, from hour 13 on, at 5 degrees.
    let (status, _) = env.rig.delete(&format!("/api/v1/equipments/{}", list[0].1));
    assert_eq!(status, 204);
    let device = env.rig.sensor(0x7A);
    let new = env.rig.equipment("New", "sensor", &zone, &[&device]);
    for h in 13..24u64 {
        env.at_time(DAY0 + h * HOUR + 5 * MIN);
        others(&mut env, 100.0, Some(list[0].0));
        env.read(&full_event(0x7A, 5.0));
        env.tick().unwrap();
    }
    env.at_time(DAY0 + DAY + 5 * MIN);
    env.temp(100.0);
    env.tick().unwrap();
    let (_, body) = env.rig.get(&format!(
        "/api/v1/history/{new}/temperature?aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + DAY)
    ));
    let days = body["points"].as_array().unwrap();
    assert_eq!(days.len(), 1, "{body}");
    assert_eq!(
        (
            days[0]["value"].as_f64(),
            days[0]["min"].as_f64(),
            days[0]["max"].as_f64()
        ),
        (Some(5.0), Some(5.0), Some(5.0)),
        "none of the old series' 100: {body}"
    );
}

#[test]
fn a_year_in_the_file_reads_back_as_days_within_the_retention() {
    // 380 days, a reading an hour whose value is the day's number: the ring comes round.
    let mut env = Env::at(DAY0);
    let days = 380u64;
    for day in 0..days {
        for h in 0..24u64 {
            env.at_time(DAY0 + day * DAY + h * HOUR + 5 * MIN)
                .temp(day as f64);
            env.tick().unwrap();
        }
    }
    let now = DAY0 + (days - 1) * DAY + 23 * HOUR + 5 * MIN;
    env.ring.clear_reads();
    let body = env.get("aggregation=1d&from=-400d");
    let points = body["points"].as_array().unwrap();
    // Today and the 370 days before it, less the oldest group a newer one took the place of.
    assert!(
        points.len() <= 371 && points.len() >= 364,
        "{}",
        points.len()
    );
    let last = points.last().unwrap();
    assert_eq!(last["time"], format_iso(DAY0 + (days - 1) * DAY));
    for p in points {
        let day = (p["time"]
            .as_str()
            .map(|t| solite_core::devices::parse_iso(t).unwrap())
            .unwrap()
            - DAY0)
            / DAY;
        assert_eq!(p["value"].as_f64(), Some(day as f64), "{p}");
    }
    assert!(env.ring.read_calls().iter().all(|n| *n <= 8192));
    let oldest = solite_core::devices::parse_iso(points[0]["time"].as_str().unwrap()).unwrap();
    assert!(now - oldest <= 371 * DAY);
    // A year: 366 days back from today are all there.
    let body = env.get("aggregation=1d&from=-365d");
    assert_eq!(body["points"].as_array().unwrap().len(), 366);
    let _ = now;
}

// ---------------------------------------------------------------- review 116: the days closed

/// The number of `1d` points of day 0.
fn day_points(env: &mut Env) -> usize {
    let body = env.get(&format!(
        "aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + DAY - 1)
    ));
    body["points"].as_array().unwrap().len()
}

/// A reading at :10 of every hour of day 0 but, when asked, hour 23 (the saver ticking), then one
/// every hour of eight more days: day 0's hours are long gone from the ring by the time it is read.
fn day_with_a_silent_hour_23(reading_in_hour_23: bool) -> usize {
    let mut env = Env::at(DAY0);
    for h in 0..24u64 {
        if h == 23 && !reading_in_hour_23 {
            continue;
        }
        env.at_time(DAY0 + h * HOUR + 10 * MIN).temp(20.0);
        if h > 0 {
            env.tick().unwrap();
        }
    }
    for h in 24..(24 * 9) {
        env.at_time(DAY0 + h * HOUR + 10 * MIN).temp(21.0);
        env.tick().unwrap();
    }
    day_points(&mut env)
}

#[test]
fn a_day_with_no_reading_in_its_last_hour_is_closed_all_the_same() {
    assert_eq!(day_with_a_silent_hour_23(true), 1, "the control");
    assert_eq!(
        day_with_a_silent_hour_23(false),
        1,
        "day 0 is in the 1d view with no reading in hour 23"
    );
}

#[test]
fn a_day_with_no_hour_record_needs_no_close() {
    // Readings on day 0 only, then days of silence, then one reading: day 1.. have no hours.
    let mut env = Env::at(DAY0);
    env.at_time(DAY0 + 5 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 6 * HOUR + 10 * MIN).temp(20.0);
    env.tick().unwrap();
    env.at_time(DAY0 + 4 * DAY + 10 * MIN).temp(21.0);
    env.tick().unwrap();
    env.at_time(DAY0 + 4 * DAY + HOUR + 10 * MIN).temp(21.0);
    env.tick().unwrap();
    let body = env.get(&format!(
        "aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + 5 * DAY)
    ));
    let times: Vec<&str> = body["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["time"].as_str().unwrap())
        .collect();
    let (first, last) = (format_iso(DAY0), format_iso(DAY0 + 4 * DAY));
    assert_eq!(times, [first.as_str(), last.as_str()], "{body}");
}

#[test]
fn a_failing_day_close_never_holds_the_hour_writes_and_is_tried_again_apart() {
    let mut env = Env::at(DAY0);
    for h in 0..24u64 {
        env.at_time(DAY0 + h * HOUR + 10 * MIN).temp(20.0);
        if h > 0 {
            env.tick().unwrap();
        }
    }
    // Day 1's first reading: hour 23 ended, written; the day's close fails (reads fail).
    env.at_time(DAY0 + DAY + 10 * MIN).temp(20.0);
    env.ring.fail_reads(true);
    env.tick().unwrap();
    let writes = env.ring.ring_writes();
    // The hours go on being written, one call each, whatever the close does at its own retries.
    for k in 1..=4u64 {
        env.at_time(DAY0 + DAY + k * HOUR + 10 * MIN).temp(20.0);
        env.tick().unwrap();
    }
    assert_eq!(env.ring.ring_writes(), writes + 4, "the hour writes go on");
    // The medium recovers: the close is made at its retry, with the next hour's write.
    env.ring.fail_reads(false);
    env.at_time(DAY0 + DAY + 5 * HOUR + 10 * MIN).temp(20.0);
    env.tick().unwrap();
    assert_eq!(
        env.ring.ring_writes(),
        writes + 4 + 2,
        "the hour, and day 0"
    );
    assert_eq!(day_points(&mut env), 1);
}

/// The control and the case of the review's probe: after a close that failed and a factory reset,
/// the ring of the new home is made all the same.
fn after_a_reset(fail_the_close: bool) -> bool {
    let mut env = Env::at(DAY0);
    for h in 0..24u64 {
        env.at_time(DAY0 + h * HOUR + 10 * MIN).temp(20.0);
        if h > 0 {
            env.tick().unwrap();
        }
    }
    env.at_time(DAY0 + DAY + 10 * MIN).temp(20.0);
    env.ring.fail_reads(fail_the_close);
    env.tick().unwrap();
    env.ring.fail_reads(false);
    env.rig.home.factory_reset(env.rig.now).unwrap();
    let device = env.rig.sensor(0x71);
    let zone = env.rig.zone("Z2");
    env.rig.equipment("E2", "sensor", &zone, &[&device]);
    for h in 25..(24 * 3) {
        env.at_time(DAY0 + h * HOUR + 10 * MIN);
        env.read(&temperature(0x71, 5.0));
        env.tick().unwrap();
        env.at_time(DAY0 + h * HOUR + 40 * MIN);
        env.tick().unwrap();
    }
    env.ring.ring().is_some()
}

#[test]
fn a_day_close_that_failed_before_a_factory_reset_does_not_hold_the_new_ring() {
    assert!(after_a_reset(false), "the control: the ring is made");
    assert!(
        after_a_reset(true),
        "a close pending before the reset starved the hour writes"
    );
}

#[test]
fn the_catch_up_never_closes_a_day_whose_hours_a_later_week_overwrote() {
    let mut env = Env::at(DAY0);
    for h in 0..24u64 {
        env.at_time(DAY0 + h * HOUR + 10 * MIN).temp(20.0);
        if h > 0 {
            env.tick().unwrap();
        }
    }
    // Reads fail for a week: no day is closed, the hours go on being written, and day 7's first
    // ten hours take the place of day 0's.
    env.ring.fail_reads(true);
    for h in 24..(7 * 24 + 10) {
        env.at_time(DAY0 + h * HOUR + 10 * MIN).temp(21.0);
        env.tick().unwrap();
    }
    env.ring.fail_reads(false);
    let ring = env.ring.clone();
    let before = ring.ring_writes();
    env.at_time(DAY0 + 7 * DAY + 10 * HOUR + 30 * MIN);
    env.restart(ring);
    env.tick().unwrap();
    assert_eq!(
        env.ring.ring_writes(),
        before + 6,
        "days 1 to 6 closed, day 0 (partly overwritten) not"
    );
    let body = env.get(&format!(
        "aggregation=1d&from={}&to={}",
        iso(DAY0),
        iso(DAY0 + 7 * DAY)
    ));
    let times: Vec<String> = body["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["time"].as_str().unwrap().to_string())
        .collect();
    let expected: Vec<String> = (1..=7).map(|d| format_iso(DAY0 + d * DAY)).collect();
    assert_eq!(
        times, expected,
        "no record of day 0 made of 14 hours: {body}"
    );
}

// ---------------------------------------------------------------- review 116: safe mode

#[test]
fn a_home_with_no_saver_reads_the_directory_once_and_serves_what_the_file_holds() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    let ring = env.ring.clone();
    // The safe mode: the home is built again, no saver, no tick.
    env.at_time(DAY0 + 12 * HOUR);
    env.restart(ring.clone());
    let path = format!("/api/v1/history/{}", env.equipment);
    assert_eq!(env.rig.get(&path).1, json!({ "aliases": [] }));
    env.rig.home.history_read_directory(&ring);
    assert_eq!(env.rig.get(&path).1, json!({ "aliases": ["temperature"] }));
    assert_eq!(env.values("aggregation=1h&from=-1d"), [20.0]);
    let sparkline = format!("/api/v1/history/sparkline/{}/temperature", env.equipment);
    assert_eq!(env.rig.get(&sparkline).1["values"][0].as_f64(), Some(20.0));
    // Nothing is recorded and nothing written: no saver runs.
    assert!(!env.rig.home.history_ready());
    // No file, a file of another size, a directory that does not read: no series, no panic.
    for bytes in [
        None,
        Some(vec![0u8; 4096]),
        Some(vec![0u8; FILE_BYTES as usize]),
    ] {
        let other = RingMem::new();
        other.put_ring(bytes);
        env.restart(other.clone());
        env.rig.home.history_read_directory(&other);
        assert_eq!(env.rig.get(&path).1, json!({ "aliases": [] }));
    }
}

// ---------------------------------------------------------------- review 116: the making

#[test]
fn days_still_close_after_a_clock_that_ran_far_ahead_is_set_back() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(20.0);
    env.tick().unwrap();
    // A wrong time a hundred days ahead, then the right one, the next day.
    env.at_time(DAY0 + 100 * DAY);
    env.tick().unwrap();
    env.at_time(DAY0 + DAY + 10 * MIN).temp(21.0);
    env.tick().unwrap();
    env.at_time(DAY0 + DAY + 20 * MIN);
    env.tick().unwrap();
    // Nine days on, day 0 is out of the catch-up's reach and of the recent days: its point can only
    // come from its day record, closed on day 1.
    env.at_time(DAY0 + 9 * DAY + 10 * MIN).temp(22.0);
    env.tick().unwrap();
    assert_eq!(
        env.values(&format!(
            "aggregation=1d&from={}&to={}",
            iso(DAY0),
            iso(DAY0 + HOUR)
        )),
        [20.0],
        "the day before closed once the clock was back"
    );
}

#[test]
fn a_ring_made_over_an_older_rings_second_directory_copy_never_takes_it_back() {
    // An older ring whose second directory copy is valid and newer than a fresh file's first.
    let day3 = DAY0 + 3 * DAY;
    let mut old = Env::at(day3);
    for h in 0..3u64 {
        old.at_time(day3 + h * HOUR + 20 * MIN).temp(99.0);
        if h > 0 {
            old.tick().unwrap();
        }
    }
    let mut stale = old.ring.ring().unwrap();
    let mut older = decode_directory(&stale[..SECTOR]).unwrap();
    let old_id = older.file_id;
    older.sequence = 5;
    let copy = dir_offset(1) as usize;
    stale[copy..copy + SECTOR].copy_from_slice(&encode_directory(&older));
    let mut env = Env::at(day3);
    env.ring.make_over_stale(Some(stale));
    env.at_time(day3 + 10 * MIN).temp(20.0);
    env.at_time(day3 + HOUR + 10 * MIN).temp(21.0);
    env.tick().unwrap();
    let bytes = env.ring.ring().unwrap();
    let (directory, _) = pick_directory(
        decode_directory(&bytes[..SECTOR]),
        decode_directory(&bytes[copy..copy + SECTOR]),
    )
    .unwrap();
    assert_ne!(
        directory.file_id, old_id,
        "the directory in force is the new file's"
    );
    // A second series changes the directory: it is not taken for a ring to start again.
    env.at_time(day3 + HOUR + 20 * MIN);
    let humidity_event = humidity(0x50, 55.0);
    env.read(&humidity_event);
    env.at_time(day3 + 2 * HOUR + 10 * MIN).temp(22.0);
    env.tick().unwrap();
    assert_eq!(env.place_count(), 2, "the history was not started again");
    // After a restart, nothing of the old file comes back.
    let ring = env.ring.clone();
    env.restart(ring);
    env.at_time(day3 + 3 * HOUR);
    env.tick().unwrap();
    let values = env.values(&format!(
        "aggregation=1h&from={}&to={}",
        iso(day3),
        iso(day3 + DAY)
    ));
    assert!(
        values.contains(&20.0),
        "the new hours are served: {values:?}"
    );
    assert!(
        !values.contains(&99.0),
        "nothing of the old file: {values:?}"
    );
}

#[test]
fn a_ring_made_over_stale_sectors_serves_none_of_them() {
    // An older ring (another file id) holding 99 degrees in the hours the new one will not write.
    let day3 = DAY0 + 3 * DAY;
    let mut old = Env::at(day3);
    for h in 0..21u64 {
        old.at_time(day3 + h * HOUR + 20 * MIN).temp(99.0);
        if h > 0 {
            old.tick().unwrap();
        }
    }
    let stale = old.ring.ring().unwrap();
    let old_id = decode_directory(&stale[..SECTOR]).unwrap().file_id;
    let mut env = Env::at(day3);
    env.ring.make_over_stale(Some(stale));
    env.at_time(day3 + 10 * MIN).temp(20.0);
    env.at_time(day3 + HOUR + 10 * MIN).temp(21.0);
    env.tick().unwrap();
    let bytes = env.ring.ring().unwrap();
    let id = decode_directory(&bytes[..SECTOR]).unwrap().file_id;
    assert_ne!(id, old_id, "another file id");
    // Hour 0 is written; hours 1 to 20 are the old ring's sectors: no data.
    for h in 1..21u64 {
        let at = hour_offset(hour(day3) + h as u32) as usize;
        assert!(decode_hour(&bytes[at..at + HOUR_USED], id, hour(day3) + h as u32).is_none());
    }
    env.at_time(day3 + 22 * HOUR);
    assert_eq!(
        env.values(&format!(
            "aggregation=1h&from={}&to={}",
            iso(day3),
            iso(day3 + DAY)
        )),
        [20.0, 21.0],
        "nothing of the old file"
    );
    // The days of the old file, beyond.
    assert_eq!(
        env.values(&format!(
            "aggregation=1d&from={}&to={}",
            iso(DAY0),
            iso(day3 + DAY)
        )),
        [20.5]
    );
}

// ---------------------------------------------------------------- review 116: the rest

#[test]
fn a_reading_that_is_not_finite_as_an_f32_is_not_recorded_and_the_answer_stays_json() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + MIN).temp(1e39);
    env.at_time(DAY0 + 8 * HOUR + 2 * MIN).temp(f64::INFINITY);
    assert_eq!(
        env.place_count(),
        0,
        "no place taken for a value that is not an f32"
    );
    env.at_time(DAY0 + 8 * HOUR + 3 * MIN).temp(20.0);
    // Two far apart readings in one five minutes do not overflow the mean.
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(3.0e38);
    env.at_time(DAY0 + 8 * HOUR + 11 * MIN).temp(-3.0e38);
    let (status, text) = {
        let path = format!(
            "/api/v1/history/{}/temperature?aggregation=raw&from=-1h",
            env.equipment
        );
        let (status, body) = env.rig.get(&path);
        (status, body.to_string())
    };
    assert_eq!(status, 200);
    assert!(!text.contains("inf") && !text.contains("NaN"), "{text}");
}

#[test]
fn a_since_clamped_by_a_clock_that_went_back_is_not_a_hidden_series_after_a_restart() {
    let mut env = Env::at(DAY0 + 10 * HOUR);
    env.at_time(DAY0 + 10 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 11 * HOUR + 10 * MIN).temp(21.0);
    env.tick().unwrap();
    // The directory holds a start at hour 10; the clock goes back to 5 o'clock and the box
    // restarts there: the series is not hidden until the clock passes hour 10 again.
    env.stop().unwrap();
    let ring = env.ring.clone();
    env.at_time(DAY0 + 5 * HOUR);
    env.restart(ring);
    env.tick().unwrap();
    env.at_time(DAY0 + 5 * HOUR + 10 * MIN).temp(15.0);
    env.at_time(DAY0 + 5 * HOUR + 40 * MIN);
    assert_eq!(env.values("aggregation=raw&from=-1h"), [15.0]);
}

#[test]
fn a_stale_write_after_a_reset_does_not_start_the_history_again() {
    let mut env = Env::at(DAY0 + 8 * HOUR);
    env.at_time(DAY0 + 8 * HOUR + 10 * MIN).temp(20.0);
    env.at_time(DAY0 + 9 * HOUR + MIN).temp(21.0);
    env.tick().unwrap();
    // The ring exists. The saver takes hour 9; the reset comes with the write under way: the ring
    // is gone for it ("missing"), and the history, already the new home's, is left alone.
    env.at_time(DAY0 + 10 * HOUR + MIN).temp(22.0);
    let generation = env.rig.home.history().generation();
    let now = env.rig.now;
    let home = Arc::new(Mutex::new(std::mem::replace(
        &mut env.rig.home,
        Home::new(0),
    )));
    let during = Arc::clone(&home);
    env.ring.on_write(move || {
        during.lock().unwrap().factory_reset(now).unwrap();
    });
    env.saver.tick(&home, now, false).unwrap();
    env.ring.on_write(|| {});
    env.rig.home = Arc::try_unwrap(home).ok().unwrap().into_inner().unwrap();
    assert_eq!(
        env.rig.home.history().generation(),
        generation + 1,
        "the reset's generation only: the stale write restarted nothing"
    );
}

#[test]
fn a_ring_of_the_wrong_size_that_cannot_be_removed_is_tried_again_once_a_minute() {
    let ring = RingMem::new();
    ring.put_ring(Some(vec![0u8; 8192]));
    ring.fail_removal(true);
    let mut rig = Rig::new();
    rig.now = DAY0;
    rig.home.set_impact_storage(Arc::new(ring.clone()));
    let mut saver = Saver::new(ring.clone(), DAY0);
    let home = Mutex::new(std::mem::replace(&mut rig.home, Home::new(0)));
    for k in 0..20u64 {
        saver.tick(&home, DAY0 + k * 200, false).unwrap();
    }
    assert_eq!(ring.remove_attempts(), 1, "one attempt, not one a tick");
    saver.tick(&home, DAY0 + RETRY_MS + 1, false).unwrap();
    assert_eq!(ring.remove_attempts(), 2);
}
