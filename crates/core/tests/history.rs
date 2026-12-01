//! The 24 hours of history (spec 067): what is recorded, the half-hour buckets, the bounds under a
//! flood of reports, and the three routes against Sowel's shape (`src/api/routes/history.ts`,
//! `HistoryPoint` and `HistoryQueryResult` of `src/shared/types.ts`).

mod support;

use serde_json::{Value, json};
use solite_core::history::{BUCKET_MS, MAX_HISTORY_BUCKETS, MAX_HISTORY_SERIES};
use solite_core::radio::measures::{Measure, Value as MeasureValue};
use solite_core::radio::{MeasureEvent, Sender};
use support::{HOUR, MINUTE, Rig, T0, eui, humidity, temperature};

/// The start of the half hour of `T0`, so that a test knows where its buckets fall.
const START: u64 = T0 / BUCKET_MS * BUCKET_MS;

/// A rig whose clock is at the start of a half hour, with a sensor (device `last`) in an
/// equipment; its id.
fn rig_with_sensor() -> (Rig, String) {
    let mut rig = Rig::new();
    rig.now = START;
    let device = rig.sensor(0x50);
    let zone = rig.zone("Garage");
    let equipment = rig.equipment("Sensor", "sensor", &zone, &[&device]);
    (rig, equipment)
}

fn get(rig: &mut Rig, path: &str) -> (u16, Value) {
    rig.get(path)
}

fn points(body: &Value) -> Vec<(String, f64)> {
    body["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["time"].as_str().unwrap().to_string(),
                p["value"].as_f64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn temperature_and_humidity_are_recorded_and_a_battery_is_not() {
    let (mut rig, equipment) = rig_with_sensor();
    rig.report(&temperature(0x50, 21.4));
    rig.report(&humidity(0x50, 55.0));
    let (status, body) = get(&mut rig, &format!("/api/v1/history/{equipment}"));
    assert_eq!(status, 200, "{body}");
    let mut aliases: Vec<&str> = body["aliases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    aliases.sort_unstable();
    assert_eq!(aliases, ["humidity", "temperature"], "{body}");
}

fn measure(kind: &'static str, value: f64, unit: &'static str) -> Measure {
    Measure {
        kind,
        value: MeasureValue::Number(value),
        unit,
        device_value: None,
    }
}

#[test]
fn a_plug_reporting_everything_for_a_day_has_series_for_power_and_current_only() {
    // Spec 090: `energy` (the Wh delta), `energy_total`, `voltage` and `power_factor` are not
    // recorded; the plug's `power` and `current` are, by their categories.
    let mut rig = Rig::new();
    rig.now = START;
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
    // A first report adds `voltage` and `power_factor`; the equipment then binds every data
    // under its key.
    rig.report(&MeasureEvent {
        sender: Sender::Eui64(eui(0x61)),
        endpoint: 1,
        measures: vec![
            measure("mains_voltage", 230.4, "V"),
            measure("power_factor", 0.98, ""),
        ],
    });
    let device = rig.device(0x61);
    let zone = rig.zone("Cellar");
    let equipment = rig.equipment("Boiler", "water_heater", &zone, &[&device]);
    let bound = rig.get(&format!("/api/v1/equipments/{equipment}")).1["dataBindings"].clone();
    let mut aliases: Vec<&str> = bound
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["alias"].as_str().unwrap())
        .collect();
    aliases.sort_unstable();
    for key in [
        "current",
        "energy",
        "energy_total",
        "power",
        "power_factor",
        "voltage",
    ] {
        assert!(aliases.contains(&key), "{key} is bound: {aliases:?}");
    }
    let report = |rig: &mut Rig, kwh: f64, watts: f64| {
        rig.report(&MeasureEvent {
            sender: Sender::Eui64(eui(0x61)),
            endpoint: 1,
            measures: vec![
                measure("energy_total", kwh, "kWh"),
                measure("power", watts, "W"),
                measure("current", watts / 230.0, "A"),
                measure("mains_voltage", 230.4, "V"),
                measure("power_factor", 0.98, ""),
            ],
        });
    };
    for minute in 1..=(24 * 60) {
        rig.now = START + minute * MINUTE;
        report(
            &mut rig,
            1.0 + minute as f64 / 1000.0,
            100.0 + (minute % 50) as f64,
        );
    }
    let (status, body) = get(&mut rig, &format!("/api/v1/history/{equipment}"));
    assert_eq!(status, 200, "{body}");
    let mut aliases: Vec<&str> = body["aliases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    aliases.sort_unstable();
    assert_eq!(aliases, ["current", "power"], "{body}");
}

#[test]
fn readings_of_a_half_hour_make_one_bucket_with_their_mean() {
    let (mut rig, equipment) = rig_with_sensor();
    for value in [20.0, 21.0, 25.0] {
        rig.report(&temperature(0x50, value));
        rig.now += MINUTE;
    }
    rig.now = START + BUCKET_MS + MINUTE;
    rig.report(&temperature(0x50, 30.0));
    let (status, body) = get(
        &mut rig,
        &format!("/api/v1/history/{equipment}/temperature?aggregation=raw"),
    );
    assert_eq!(status, 200, "{body}");
    let expected = [
        (format!("{}:00.000Z", iso_hm(START)), 22.0),
        (format!("{}:00.000Z", iso_hm(START + BUCKET_MS)), 30.0),
    ];
    assert_eq!(points(&body), expected);
}

/// `2026-11-21T09:00` of a time in milliseconds (the seconds and what follows are left).
fn iso_hm(ms: u64) -> String {
    solite_core::devices::format_iso(ms)[..16].to_string()
}

#[test]
fn an_hour_gives_the_mean_the_min_and_the_max_of_its_buckets() {
    let (mut rig, equipment) = rig_with_sensor();
    // Hour aligned: START may be a half hour past the hour; begin on the hour.
    let hour = START / HOUR * HOUR + HOUR;
    for (offset, value) in [(0, 10.0), (BUCKET_MS, 20.0), (2 * BUCKET_MS, 40.0)] {
        rig.now = hour + offset + MINUTE;
        rig.report(&temperature(0x50, value));
    }
    let (_, body) = get(
        &mut rig,
        &format!("/api/v1/history/{equipment}/temperature?aggregation=1h&from=-24h"),
    );
    assert_eq!(body["resolution"], "1h", "{body}");
    let first = &body["points"][0];
    assert_eq!(first["value"], 15.0, "{body}");
    assert_eq!(first["min"], 10.0);
    assert_eq!(first["max"], 20.0);
    assert_eq!(body["points"][1]["value"], 40.0);
}

#[test]
fn the_answer_has_sowels_shape() {
    let (mut rig, equipment) = rig_with_sensor();
    rig.report(&temperature(0x50, 21.4));
    // Sowel's default is `from=-24h` and `auto`, which is hours: 24 h is over 6 h.
    let (_, default) = get(
        &mut rig,
        &format!("/api/v1/history/{equipment}/temperature"),
    );
    assert_eq!(default["resolution"], "1h");
    assert_eq!(default["points"][0]["min"], 21.4);
    let (status, body) = get(
        &mut rig,
        &format!("/api/v1/history/{equipment}/temperature?from=-3h"),
    );
    assert_eq!(status, 200);
    let keys: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["category", "dataType", "points", "resolution"]);
    assert_eq!(body["resolution"], "raw");
    assert_eq!(body["dataType"], "number");
    assert_eq!(body["category"], "temperature");
    let point = body["points"][0].as_object().unwrap();
    assert_eq!(point.len(), 2, "no min or max on a raw point: {point:?}");
    assert_eq!(point["value"], 21.4);
    assert!(point["time"].as_str().unwrap().ends_with(":00.000Z"));
}

#[test]
fn the_sparkline_is_the_means_of_the_last_day() {
    let (mut rig, equipment) = rig_with_sensor();
    for step in 0..3u64 {
        rig.now = START + step * BUCKET_MS;
        rig.report(&temperature(0x50, 10.0 + step as f64));
    }
    let (status, body) = get(
        &mut rig,
        &format!("/api/v1/history/sparkline/{equipment}/temperature"),
    );
    assert_eq!(status, 200);
    assert_eq!(body, json!({"values": [10.0, 11.0, 12.0]}));
}

#[test]
fn nothing_older_than_a_day_is_kept_or_served() {
    let (mut rig, equipment) = rig_with_sensor();
    for step in 0..60u64 {
        rig.now = START + step * BUCKET_MS;
        rig.report(&temperature(0x50, step as f64));
    }
    let (_, body) = get(
        &mut rig,
        &format!("/api/v1/history/sparkline/{equipment}/temperature"),
    );
    let values = body["values"].as_array().unwrap();
    assert_eq!(values.len(), MAX_HISTORY_BUCKETS);
    assert_eq!(values[0], 12.0, "the 48 last of 60");
    assert_eq!(values[47], 59.0);
}

#[test]
fn a_flood_of_reports_keeps_the_series_and_the_buckets_at_their_bounds() {
    let mut rig = Rig::new();
    rig.now = START;
    let zone = rig.zone("Garage");
    // 12 sensors: 24 series wanted, 8 kept.
    let mut equipments = Vec::new();
    for last in 0x50..0x5C {
        let device = rig.sensor(last);
        equipments.push(rig.equipment(&format!("S{last}"), "sensor", &zone, &[&device]));
    }
    for step in 0..(40 * 60u64) {
        // 40 hours, a report a minute from every sensor.
        rig.now = START + step * MINUTE;
        for last in 0x50..0x5C {
            rig.report(&temperature(last, (step % 50) as f64));
            rig.report(&humidity(last, (step % 90) as f64));
        }
    }
    assert!(rig.home.history().len() <= MAX_HISTORY_SERIES);
    assert_eq!(rig.home.history().len(), MAX_HISTORY_SERIES);
    let mut recorded = 0;
    for equipment in &equipments {
        let (_, body) = get(&mut rig, &format!("/api/v1/history/{equipment}"));
        for alias in body["aliases"].as_array().unwrap() {
            recorded += 1;
            let alias = alias.as_str().unwrap();
            let (_, spark) = get(
                &mut rig,
                &format!("/api/v1/history/sparkline/{equipment}/{alias}"),
            );
            assert!(spark["values"].as_array().unwrap().len() <= MAX_HISTORY_BUCKETS);
        }
    }
    assert_eq!(recorded, MAX_HISTORY_SERIES);
}

#[test]
fn a_series_whose_equipment_is_gone_frees_its_place() {
    let mut rig = Rig::new();
    rig.now = START;
    let zone = rig.zone("Garage");
    let mut ids = Vec::new();
    for last in 0x50..0x54 {
        let device = rig.sensor(last);
        ids.push(rig.equipment(&format!("S{last}"), "sensor", &zone, &[&device]));
        rig.report(&temperature(last, 20.0));
        rig.report(&humidity(last, 50.0));
    }
    assert_eq!(rig.home.history().len(), MAX_HISTORY_SERIES);
    let (status, _) = rig.delete(&format!("/api/v1/equipments/{}", ids[0]));
    assert_eq!(status, 204);
    let device = rig.sensor(0x60);
    let fresh = rig.equipment("Fresh", "sensor", &zone, &[&device]);
    rig.report(&temperature(0x60, 18.0));
    assert_eq!(rig.home.history().len(), MAX_HISTORY_SERIES - 1);
    let (_, body) = get(&mut rig, &format!("/api/v1/history/{fresh}"));
    assert_eq!(body["aliases"], json!(["temperature"]));
}

#[test]
fn a_clock_not_set_records_nothing() {
    let mut rig = Rig::new();
    rig.now = 5_000;
    let device = rig.sensor(0x50);
    let zone = rig.zone("Garage");
    let equipment = rig.equipment("Sensor", "sensor", &zone, &[&device]);
    rig.report(&temperature(0x50, 21.0));
    assert!(rig.home.history().is_empty());
    let (_, body) = get(&mut rig, &format!("/api/v1/history/{equipment}"));
    assert_eq!(body, json!({"aliases": []}));
}

#[test]
fn the_routes_refuse_what_sowels_refuse() {
    let (mut rig, equipment) = rig_with_sensor();
    let unknown = "11111111-1111-4111-8111-111111111111";
    for path in [
        format!("/api/v1/history/{unknown}"),
        format!("/api/v1/history/{unknown}/temperature"),
        format!("/api/v1/history/sparkline/{unknown}/temperature"),
    ] {
        let (status, body) = get(&mut rig, &path);
        assert_eq!(
            (status, body["error"].as_str()),
            (404, Some("Equipment not found")),
            "{path}"
        );
    }
    let (status, body) = get(
        &mut rig,
        &format!("/api/v1/history/{equipment}/temperature?aggregation=2h"),
    );
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body["error"],
        "Invalid aggregation. Must be: raw, 1h, 1d, or auto"
    );
    let (status, _) = get(
        &mut rig,
        &format!("/api/v1/history/{equipment}/temperature?from=yesterday"),
    );
    assert_eq!(status, 400);
    // An alias bound to nothing: no points, a number.
    let (status, body) = get(&mut rig, &format!("/api/v1/history/{equipment}/nothing"));
    assert_eq!(
        (status, &body["points"], &body["dataType"]),
        (200, &json!([]), &json!("number"))
    );
    // Sowel's other history routes are not the box's.
    for path in ["/api/v1/history/status", "/api/v1/history/retention"] {
        let (status, _) = get(&mut rig, path);
        assert_eq!(status, 404, "{path}");
    }
    let (status, _) = rig.put(
        &format!("/api/v1/history/{equipment}/temperature"),
        json!({}),
    );
    assert_eq!(status, 405);
}

#[test]
fn an_iso_range_selects_the_buckets_inside_it() {
    let (mut rig, equipment) = rig_with_sensor();
    for step in 0..4u64 {
        rig.now = START + step * BUCKET_MS;
        rig.report(&temperature(0x50, step as f64));
    }
    let from = solite_core::devices::format_iso(START + BUCKET_MS).replace(':', "%3A");
    let to = solite_core::devices::format_iso(START + 2 * BUCKET_MS).replace(':', "%3A");
    let (status, body) = get(
        &mut rig,
        &format!("/api/v1/history/{equipment}/temperature?from={from}&to={to}&aggregation=raw"),
    );
    assert_eq!(status, 200, "{body}");
    let values: Vec<f64> = points(&body).iter().map(|p| p.1).collect();
    assert_eq!(values, [1.0, 2.0]);
}

#[test]
fn a_clock_that_was_ahead_then_corrected_starts_the_series_again() {
    let (mut rig, equipment) = rig_with_sensor();
    rig.now = START + 2 * 24 * HOUR;
    rig.report(&temperature(0x50, 10.0));
    rig.now = START + HOUR;
    rig.report(&temperature(0x50, 20.0));
    let (_, body) = get(
        &mut rig,
        &format!("/api/v1/history/sparkline/{equipment}/temperature"),
    );
    assert_eq!(body, json!({"values": [20.0]}), "the future is gone");
    rig.now += BUCKET_MS;
    rig.report(&temperature(0x50, 22.0));
    let (_, body) = get(
        &mut rig,
        &format!("/api/v1/history/sparkline/{equipment}/temperature"),
    );
    assert_eq!(body, json!({"values": [20.0, 22.0]}));
}
