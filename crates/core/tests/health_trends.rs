//! The box's health over time (spec 112): the half hours from minute samples, the day's close at
//! the local midnight and at a late clock, a restart merged into its day, the ring of 30 days, the
//! verdict, the file, and the answer of `GET /api/v1/system/health`.

use serde_json::{Value, json};
use solite_core::devices::parse_iso;
use solite_core::home::CLOCK_SET_AFTER_MS;
use solite_core::settings::tz::TimeZone;
use solite_core::trends::{
    BootRun, DayLink, DaySummary, HealthTrends, LinkKind, LinkSample, MAX_HEALTH_DAYS,
    MAX_HEALTH_FILE_BYTES, RowIn, Sample, Signal, Verdict, limits, verdict,
};

const MINUTE: u64 = 60_000;
const KB: usize = 1024;

fn at(iso: &str) -> u64 {
    parse_iso(iso).unwrap()
}

fn paris() -> TimeZone {
    TimeZone::parse("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()
}

fn sample(internal_kb: usize, psram_kb: usize, lock_us: u32) -> Sample {
    Sample {
        internal_free: Some(internal_kb * KB),
        psram_free: Some(psram_kb * KB),
        lock_wait_us: Some(lock_us),
        flash_writes: None,
        link: LinkSample::None,
    }
}

/// A run of samples: one a minute from `wall` (and `mono`), each from `make(i)`.
fn run(
    trends: &mut HealthTrends,
    wall: u64,
    mono: u64,
    minutes: u64,
    zone: &TimeZone,
    cause: &str,
    make: impl Fn(u64) -> Sample,
) {
    for i in 0..minutes {
        trends.record(&make(i), wall + i * MINUTE, mono + i * MINUTE, zone, cause);
    }
}

fn answer(trends: &HealthTrends, now: u64) -> Value {
    serde_json::from_str(&trends.answer(now, (Some(2048 * KB), Some(380 * KB)), 512 * KB)).unwrap()
}

// ---- R1: the half hours ----

#[test]
fn a_half_hour_keeps_the_lowest_memories_and_the_longest_wait_of_its_minutes() {
    let mut trends = HealthTrends::new();
    let start = at("2026-12-06T10:00:00.000Z");
    run(
        &mut trends,
        start,
        MINUTE,
        30,
        &TimeZone::UTC,
        "power-on",
        |i| {
            // The lowest internal RAM at minute 7, the lowest PSRAM at 20, the longest wait at 12.
            let internal = if i == 7 { 70 } else { 90 };
            let psram = if i == 20 { 1500 } else { 1700 };
            let lock = if i == 12 { 25_400 } else { 300 };
            sample(internal, psram, lock)
        },
    );
    let body = answer(&trends, start + 29 * MINUTE);
    let series = &body["series"];
    assert_eq!(series["internalKb"].as_array().unwrap().len(), 48);
    assert_eq!(series["internalKb"][47], json!(70));
    assert_eq!(series["psramKb"][47], json!(1500));
    assert_eq!(series["lockMs"][47], json!(25.4));
    // The 47 half hours before were not measured.
    assert!(
        series["internalKb"].as_array().unwrap()[..47]
            .iter()
            .all(Value::is_null)
    );
    assert_eq!(body["step"], "PT30M");
    assert_eq!(body["from"], "2026-12-05T10:30:00.000Z");
}

#[test]
fn the_next_half_hour_starts_a_new_point_and_a_day_old_point_is_gone() {
    let mut trends = HealthTrends::new();
    let start = at("2026-12-06T10:00:00.000Z");
    run(
        &mut trends,
        start,
        MINUTE,
        60,
        &TimeZone::UTC,
        "power-on",
        |i| sample(if i < 30 { 80 } else { 95 }, 1700, 100),
    );
    let body = answer(&trends, start + 59 * MINUTE);
    assert_eq!(body["series"]["internalKb"][46], json!(80));
    assert_eq!(body["series"]["internalKb"][47], json!(95));
    // 24 hours later, both have left the window.
    let later = answer(&trends, start + 24 * 60 * MINUTE + 31 * MINUTE);
    assert!(
        later["series"]["internalKb"]
            .as_array()
            .unwrap()
            .iter()
            .all(Value::is_null)
    );
}

#[test]
fn the_link_point_is_the_lowest_rssi_on_wifi_and_the_minutes_down_on_ethernet() {
    let mut wifi = HealthTrends::new();
    let start = at("2026-12-06T10:00:00.000Z");
    run(
        &mut wifi,
        start,
        MINUTE,
        30,
        &TimeZone::UTC,
        "power-on",
        |i| Sample {
            link: LinkSample::Wifi {
                rssi: Some(if i == 3 { -78 } else { -60 }),
            },
            ..sample(90, 1700, 0)
        },
    );
    let body = answer(&wifi, start + 29 * MINUTE);
    assert_eq!(body["linkKind"], "wifi");
    assert_eq!(body["series"]["link"][47], json!(-78));

    let mut cable = HealthTrends::new();
    run(
        &mut cable,
        start,
        MINUTE,
        30,
        &TimeZone::UTC,
        "power-on",
        |i| Sample {
            link: LinkSample::Ethernet {
                up: !(10..14).contains(&i),
            },
            ..sample(90, 1700, 0)
        },
    );
    let body = answer(&cable, start + 29 * MINUTE);
    assert_eq!(body["linkKind"], "ethernet");
    assert_eq!(body["series"]["link"][47], json!(4));
    assert_eq!(
        body["days"][0]["link"],
        json!({"kind": "ethernet", "downMin": 4})
    );
}

#[test]
fn the_mac_without_memory_reads_gives_null_memories() {
    let mut trends = HealthTrends::new();
    let start = at("2026-12-06T10:00:00.000Z");
    run(
        &mut trends,
        start,
        MINUTE,
        3,
        &TimeZone::UTC,
        "power-on",
        |_| Sample {
            lock_wait_us: Some(1_000),
            ..Sample::default()
        },
    );
    let body = answer(&trends, start + 2 * MINUTE);
    assert_eq!(body["series"]["internalKb"][47], Value::Null);
    assert_eq!(body["series"]["lockMs"][47], json!(1.0));
    assert_eq!(body["days"][0]["internalMinKb"], Value::Null);
    assert_eq!(body["days"][0]["flashWrites"], Value::Null);
    assert_eq!(body["days"][0]["link"], Value::Null);
}

// ---- R2: the day ----

#[test]
fn the_day_closes_at_the_local_midnight_and_is_to_be_written_once() {
    let mut trends = HealthTrends::new();
    let zone = paris();
    // 22:50 UTC is 23:50 in Paris in December: ten minutes of the 6th, then the 7th.
    let start = at("2026-12-06T22:50:00.000Z");
    run(&mut trends, start, MINUTE, 10, &zone, "power-on", |_| {
        sample(88, 1700, 500)
    });
    assert!(trends.days().next().is_none());
    assert!(!trends.unsaved(false));
    run(
        &mut trends,
        start + 10 * MINUTE,
        11 * MINUTE,
        5,
        &zone,
        "power-on",
        |_| sample(99, 1800, 100),
    );
    let days: Vec<&DaySummary> = trends.days().collect();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].date_text(), "2026-12-06");
    assert_eq!(days[0].internal_min_kb, Some(88));
    assert_eq!(days[0].restarts(), vec![("power-on", 1)]);
    assert!(trends.unsaved(false), "the closed day is to be written");
    let today = trends.today().unwrap();
    assert_eq!(today.date_text(), "2026-12-07");
    assert_eq!(today.internal_min_kb, Some(99));
    assert_eq!(
        today.restart_count(),
        0,
        "the boot counts in its own day only"
    );
    trends.take_unsaved();
    run(
        &mut trends,
        start + 15 * MINUTE,
        16 * MINUTE,
        60,
        &zone,
        "power-on",
        |_| sample(99, 1800, 100),
    );
    assert!(
        !trends.unsaved(false),
        "nothing more to write before the next midnight"
    );
}

#[test]
fn the_day_closes_at_the_new_midnight_after_a_time_zone_change() {
    let mut trends = HealthTrends::new();
    // 23:30 UTC on the 6th: still the 6th in UTC, already the 7th in Paris.
    let start = at("2026-12-06T23:30:00.000Z");
    run(
        &mut trends,
        start,
        MINUTE,
        2,
        &TimeZone::UTC,
        "power-on",
        |_| sample(90, 1700, 0),
    );
    assert_eq!(trends.today().unwrap().date_text(), "2026-12-06");
    run(
        &mut trends,
        start + 2 * MINUTE,
        3 * MINUTE,
        1,
        &paris(),
        "power-on",
        |_| sample(90, 1700, 0),
    );
    assert_eq!(trends.days().next().unwrap().date_text(), "2026-12-06");
    assert_eq!(trends.today().unwrap().date_text(), "2026-12-07");
}

#[test]
fn before_the_clock_is_set_nothing_is_dated_and_the_minutes_join_the_first_half_hour() {
    let mut trends = HealthTrends::new();
    // The box's clock starts at 1970.
    run(
        &mut trends,
        10 * MINUTE,
        MINUTE,
        5,
        &TimeZone::UTC,
        "power-on",
        |i| sample(if i == 2 { 66 } else { 90 }, 1700, 0),
    );
    assert!(trends.today().is_none(), "no day before the clock is set");
    assert!(!trends.unsaved(true), "nothing to write either");
    let set = at("2026-12-06T10:05:00.000Z");
    trends.record(
        &sample(91, 1700, 0),
        set,
        6 * MINUTE,
        &TimeZone::UTC,
        "power-on",
    );
    let body = answer(&trends, set);
    assert_eq!(body["series"]["internalKb"][47], json!(66));
    let today = trends.today().unwrap();
    assert_eq!(today.date_text(), "2026-12-06");
    assert_eq!(today.internal_min_kb, Some(66));
    assert_eq!(today.uptime_min, 6);
}

#[test]
fn a_late_clock_closes_the_day_the_engine_started_in() {
    let mut trends = HealthTrends::new();
    // Started at 23:40 on the 6th (UTC), the clock is set only at 00:20 on the 7th.
    run(
        &mut trends,
        1_000,
        MINUTE,
        39,
        &TimeZone::UTC,
        "watchdog",
        |_| sample(85, 1700, 0),
    );
    let set = at("2026-12-07T00:20:00.000Z");
    trends.record(
        &sample(95, 1700, 0),
        set,
        40 * MINUTE,
        &TimeZone::UTC,
        "watchdog",
    );
    let days: Vec<&DaySummary> = trends.days().collect();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].date_text(), "2026-12-06");
    assert_eq!(days[0].restarts(), vec![("watchdog", 1)]);
    assert_eq!(days[0].internal_min_kb, Some(85));
    assert!(trends.unsaved(false));
    assert_eq!(trends.today().unwrap().date_text(), "2026-12-07");
    assert!(set >= CLOCK_SET_AFTER_MS);
}

#[test]
fn a_restart_mid_day_continues_the_day_written_at_the_stop() {
    let zone = TimeZone::UTC;
    let mut before = HealthTrends::new();
    let start = at("2026-12-06T08:00:00.000Z");
    run(&mut before, start, MINUTE, 120, &zone, "power-on", |i| {
        Sample {
            flash_writes: Some(2 + u32::try_from(i / 30).unwrap()),
            link: LinkSample::Wifi { rssi: Some(-65) },
            ..sample(80, 1600, 3_000)
        }
    });
    assert!(before.unsaved(true), "a stop writes the day so far");
    assert!(!before.unsaved(false), "the day is not closed");
    let file = before.file_json(true);

    let mut after = HealthTrends::new();
    after.load(&file).unwrap();
    assert!(after.today().is_none());
    let back = start + 125 * MINUTE;
    run(&mut after, back, MINUTE, 60, &zone, "watchdog", |_| {
        Sample {
            flash_writes: Some(1),
            link: LinkSample::Wifi { rssi: Some(-72) },
            ..sample(90, 1500, 1_000)
        }
    });
    assert!(
        after.days().next().is_none(),
        "the kept record is today's, continued"
    );
    let today = after.today().unwrap();
    assert_eq!(today.date_text(), "2026-12-06");
    assert_eq!(today.internal_min_kb, Some(80));
    assert_eq!(today.psram_min_kb, Some(1500));
    assert_eq!(today.lock_max_us, Some(3_000));
    assert_eq!(today.uptime_min, 120 + 60);
    assert_eq!(today.restarts(), vec![("power-on", 1), ("watchdog", 1)]);
    // 5 writes before the stop (all since boot), 1 after the restart.
    assert_eq!(today.flash_writes, Some(5 + 1));
    assert_eq!(today.link, DayLink::wifi(Some(-72)));
}

#[test]
fn starts_that_crashed_before_their_first_sample_count_as_restarts_and_the_verdict_watches() {
    let zone = TimeZone::UTC;
    // A run that saw its first sample and wrote the file at its stop: boot 1 of this power-on.
    let mut first = HealthTrends::new();
    first.set_run(
        BootRun {
            boots: 1,
            clock_ms: 0,
        },
        None,
    );
    let start = at("2026-12-06T08:00:00.000Z");
    run(&mut first, start, MINUTE, 5, &zone, "power-on", |_| {
        sample(90, 1700, 0)
    });
    let file = first.file_json(true);
    // Boots 2, 3 and 4 panicked within 30 s (no sample, nothing written), the supervisor entered
    // the safe mode, and boot 5 is its retry, hours later.
    let mut retry = HealthTrends::new();
    retry.load(&file).unwrap();
    retry.set_run(
        BootRun {
            boots: 5,
            clock_ms: 4 * 3_600_000,
        },
        Some("panic"),
    );
    let back = at("2026-12-06T12:00:00.000Z");
    run(
        &mut retry,
        back,
        MINUTE,
        2,
        &zone,
        "safe-mode-retry",
        |_| sample(90, 1700, 0),
    );
    let today = retry.today().unwrap();
    assert_eq!(
        today.restarts(),
        vec![("power-on", 1), ("panic", 3), ("safe-mode-retry", 1)]
    );
    assert_eq!(today.incident_count(), 3);
    let body = answer(&retry, back + MINUTE);
    assert_eq!(body["verdict"]["kind"], "watch");
    assert_eq!(body["verdict"]["signal"], "restarts");
    // Written at the next stop, the file names boot 5: the start after it misses none.
    let file = retry.file_json(true);
    let mut after = HealthTrends::new();
    after.load(&file).unwrap();
    after.set_run(
        BootRun {
            boots: 6,
            clock_ms: 5 * 3_600_000,
        },
        Some("panic"),
    );
    run(
        &mut after,
        back + 10 * MINUTE,
        MINUTE,
        1,
        &zone,
        "asked",
        |_| sample(90, 1700, 0),
    );
    assert_eq!(after.today().unwrap().restart_count(), 5 + 1);
}

#[test]
fn a_new_power_on_counts_its_own_earlier_starts_only() {
    let zone = TimeZone::UTC;
    // The file was written in an earlier power-on, at its boot 7.
    let mut earlier = HealthTrends::new();
    earlier.set_run(
        BootRun {
            boots: 7,
            clock_ms: 50_000_000,
        },
        None,
    );
    let start = at("2026-12-05T08:00:00.000Z");
    run(&mut earlier, start, MINUTE, 2, &zone, "asked", |_| {
        sample(90, 1700, 0)
    });
    let file = earlier.file_json(true);
    // A power-on, then two watchdog starts with no sample: this is boot 3 of the new power-on.
    let mut now = HealthTrends::new();
    now.load(&file).unwrap();
    now.set_run(
        BootRun {
            boots: 3,
            clock_ms: 120_000,
        },
        Some("watchdog"),
    );
    let back = at("2026-12-06T08:00:00.000Z");
    run(&mut now, back, MINUTE, 1, &zone, "watchdog", |_| {
        sample(90, 1700, 0)
    });
    assert_eq!(
        now.today().unwrap().restarts(),
        vec![("power-on", 1), ("watchdog", 2)]
    );
}

#[test]
fn a_lost_cable_keeps_its_minutes_down_in_the_day_after_the_restart_on_wifi() {
    let zone = TimeZone::UTC;
    let mut cable = HealthTrends::new();
    let start = at("2026-12-06T09:00:00.000Z");
    run(&mut cable, start, MINUTE, 60, &zone, "power-on", |i| {
        Sample {
            link: LinkSample::Ethernet { up: i < 58 },
            ..sample(90, 1700, 0)
        }
    });
    let file = cable.file_json(true);
    // The box restarts on Wi-Fi (spec 109): the rest of the day over the air.
    let mut wifi = HealthTrends::new();
    wifi.load(&file).unwrap();
    run(
        &mut wifi,
        start + 62 * MINUTE,
        MINUTE,
        30,
        &zone,
        "cable-lost",
        |_| Sample {
            link: LinkSample::Wifi { rssi: Some(-55) },
            ..sample(90, 1700, 0)
        },
    );
    let today = wifi.today().unwrap();
    assert_eq!(
        today.link,
        DayLink {
            kind: LinkKind::Wifi,
            worst_rssi: Some(Some(-55)),
            down_min: Some(2),
        }
    );
    let body = answer(&wifi, start + 91 * MINUTE);
    assert_eq!(
        body["days"][0]["link"],
        json!({"kind": "wifi", "worstRssi": -55, "downMin": 2})
    );
    assert_eq!(
        body["verdict"],
        json!({"kind": "watch", "signal": "ethernetDown", "value": 2.0, "days": 1})
    );
}

#[test]
fn the_flash_writes_of_a_day_are_those_since_its_start() {
    let mut trends = HealthTrends::new();
    let start = at("2026-12-06T23:50:00.000Z");
    run(
        &mut trends,
        start,
        MINUTE,
        20,
        &TimeZone::UTC,
        "power-on",
        |i| Sample {
            flash_writes: Some(10 + u32::try_from(i).unwrap()),
            ..sample(90, 1700, 0)
        },
    );
    // Minute 9 (23:59) saw 19 writes since boot; minute 19, 29.
    assert_eq!(trends.days().next().unwrap().flash_writes, Some(19));
    assert_eq!(trends.today().unwrap().flash_writes, Some(10));
}

#[test]
fn a_restart_reason_past_the_four_named_is_counted_as_other() {
    let mut day = DaySummary::new((2026, 12, 6));
    for reason in [
        "power-on",
        "watchdog",
        "panic",
        "asked",
        "brown-out",
        "panic",
    ] {
        day.add_restart(reason, 1);
    }
    assert_eq!(
        day.restarts(),
        vec![
            ("power-on", 1),
            ("watchdog", 1),
            ("panic", 2),
            ("asked", 1),
            ("other", 1)
        ]
    );
    assert_eq!(day.restart_count(), 6);
    // Incidents: the watchdog and the two panics (power-on and asked are not; nor the others).
    assert_eq!(day.incident_count(), 3);
}

#[test]
fn the_ring_keeps_30_days_and_the_31st_drops_the_oldest() {
    let mut trends = HealthTrends::new();
    let zone = TimeZone::UTC;
    let first = at("2026-11-01T12:00:00.000Z");
    for d in 0..=MAX_HEALTH_DAYS as u64 {
        // One sample at noon of each day, then one the next day's first minute closes it.
        let wall = first + d * 86_400_000;
        trends.record(
            &sample(90, 1700, 0),
            wall,
            MINUTE + d * 1_000 * MINUTE,
            &zone,
            "power-on",
        );
    }
    // 31 days sampled: 30 closed (the 31st is today).
    assert_eq!(trends.days().count(), MAX_HEALTH_DAYS);
    let next = first + (MAX_HEALTH_DAYS as u64 + 1) * 86_400_000;
    trends.record(
        &sample(90, 1700, 0),
        next,
        40_000 * MINUTE,
        &zone,
        "power-on",
    );
    let days: Vec<String> = trends.days().map(DaySummary::date_text).collect();
    assert_eq!(days.len(), MAX_HEALTH_DAYS);
    assert_eq!(days[0], "2026-11-02", "the oldest was dropped");
    assert_eq!(days[MAX_HEALTH_DAYS - 1], "2026-12-01");
    // The file of 30 days stays well under its cap.
    let file = trends.file_json(true);
    assert!(
        file.len() < MAX_HEALTH_FILE_BYTES / 2,
        "{} bytes",
        file.len()
    );
}

#[test]
fn days_the_box_was_off_are_absent_and_the_days_stay_in_date_order() {
    let mut trends = HealthTrends::new();
    let text = json!({"version": 1, "days": [
        ["2026-12-01", 90, 1700, 100, 1440, [], 3, null, null, null, 0],
        ["2026-12-04", 91, 1700, 100, 600, [["power-on", 1]], 2, "w", -60, null, 1],
        ["2026-12-02", 92, 1700, 100, 1440, [], 1, "e", null, 0, 0],
    ]});
    trends.load(&text.to_string()).unwrap();
    let days: Vec<String> = trends.days().map(DaySummary::date_text).collect();
    assert_eq!(days, ["2026-12-01", "2026-12-02", "2026-12-04"]);
}

#[test]
fn a_file_that_is_not_one_leaves_an_empty_history() {
    for text in [
        "not json".to_string(),
        json!({"version": 2, "days": []}).to_string(),
        json!({"version": 1}).to_string(),
        "x".repeat(MAX_HEALTH_FILE_BYTES + 1),
    ] {
        let mut trends = HealthTrends::new();
        assert!(trends.load(&text).is_err(), "{text:.20}");
    }
    // A bad row is skipped, the others kept.
    let mut trends = HealthTrends::new();
    let text = json!({"version": 1, "days": [
        ["2026-02-30", 90, 1700, 100, 1440, [], 3, null, null, null, 0],
        ["2026-12-04", 91, 1700, 100, 600, [], 2, "w", -60, null, 1],
        ["2026-12-05", 91],
    ]});
    trends.load(&text.to_string()).unwrap();
    assert_eq!(trends.days().count(), 1);
}

#[test]
fn a_day_row_reads_back_as_it_was_written() {
    let mut day = DaySummary::new((2026, 12, 6));
    day.internal_min_kb = Some(71);
    day.psram_min_kb = Some(1543);
    day.lock_max_us = Some(12_345);
    day.add_uptime(1_500);
    day.add_restart("watchdog", 2);
    day.flash_writes = Some(17);
    // Ethernet in the morning (3 minutes down), Wi-Fi after the lost cable's restart.
    day.link = DayLink {
        kind: LinkKind::Wifi,
        worst_rssi: Some(Some(-58)),
        down_min: Some(3),
    };
    let row = serde_json::to_value(day).unwrap();
    assert_eq!(
        row,
        json!([
            "2026-12-06",
            71,
            1543,
            12345,
            1440,
            [["watchdog", 2]],
            17,
            "w",
            -58,
            3,
            1
        ])
    );
    let text = row.to_string();
    let RowIn(back) = serde_json::from_str(&text).unwrap();
    assert_eq!(back, Some(day));
}

// ---- R4: the verdict ----

fn day(date: u32, internal: u16) -> DaySummary {
    let mut day = DaySummary::new((2026, 12, date));
    day.internal_min_kb = Some(internal);
    day.psram_min_kb = Some(1700);
    day.lock_max_us = Some(2_000);
    day.link = DayLink::wifi(Some(-60));
    day
}

/// Newest first.
fn week(internals: [u16; 7]) -> Vec<DaySummary> {
    (0..7).map(|i| day(7 - i as u32, internals[i])).collect()
}

#[test]
fn every_day_green_and_a_drop_of_4_kb_is_stable() {
    let limits = limits(Some(2048 * KB), Some(380 * KB));
    let days = week([86, 87, 88, 89, 90, 90, 90]);
    assert_eq!(verdict(&days, &limits), Verdict::Stable { days: 7 });
}

#[test]
fn a_drop_of_more_than_4_kb_from_the_first_day_to_the_last_is_to_watch() {
    let limits = limits(Some(2048 * KB), Some(380 * KB));
    let days = week([81, 84, 86, 88, 89, 90, 90]);
    assert_eq!(
        verdict(&days, &limits),
        Verdict::Watch {
            signal: Signal::InternalDown(9),
            days: 7
        }
    );
}

#[test]
fn the_reddest_signal_wins_and_ties_go_to_the_restarts_first() {
    let limits = limits(Some(2048 * KB), Some(380 * KB));
    // Internal RAM under the floor (red) beats a slow lock wait (orange).
    let mut days = week([90; 7]);
    days[2].internal_min_kb = Some(37);
    days[0].lock_max_us = Some(30_000);
    assert_eq!(
        verdict(&days, &limits),
        Verdict::Watch {
            signal: Signal::InternalLow(37),
            days: 7
        }
    );
    // One incident (orange) and a slow wait (orange): the restarts come first.
    let mut days = week([90; 7]);
    days[1].add_restart("panic", 1);
    days[0].lock_max_us = Some(30_000);
    assert_eq!(
        verdict(&days, &limits),
        Verdict::Watch {
            signal: Signal::Restarts(1),
            days: 7
        }
    );
    // A power-on and an asked restart are not incidents.
    let mut days = week([90; 7]);
    days[1].add_restart("power-on", 1);
    days[3].add_restart("asked", 2);
    assert_eq!(verdict(&days, &limits), Verdict::Stable { days: 7 });
}

#[test]
fn each_threshold_turns_its_signal_orange_or_red() {
    let limits = limits(Some(2048 * KB), Some(380 * KB));
    let one = |change: &dyn Fn(&mut DaySummary)| {
        let mut d = day(6, 90);
        change(&mut d);
        verdict(&[d], &limits)
    };
    let watch = |signal| Verdict::Watch { signal, days: 1 };
    assert_eq!(
        one(&|d| d.internal_min_kb = Some(57)),
        Verdict::Stable { days: 1 }
    );
    // Internal RAM: 15 % of 380 KB free is 57 KB (orange under it), 10 % 38 KB (red under it);
    // the 62 KB of an update day is no longer a watch.
    assert_eq!(
        one(&|d| d.internal_min_kb = Some(62)),
        Verdict::Stable { days: 1 }
    );
    assert_eq!(
        one(&|d| d.internal_min_kb = Some(56)),
        watch(Signal::InternalLow(56))
    );
    // PSRAM: 30 % of 2048 KB free is 70 % used (orange); under 15 % is red.
    assert_eq!(
        one(&|d| d.psram_min_kb = Some(615)),
        Verdict::Stable { days: 1 }
    );
    assert_eq!(
        one(&|d| d.psram_min_kb = Some(614)),
        watch(Signal::PsramLow(614))
    );
    assert_eq!(
        one(&|d| d.lock_max_us = Some(19_900)),
        Verdict::Stable { days: 1 }
    );
    assert_eq!(
        one(&|d| d.lock_max_us = Some(20_000)),
        watch(Signal::LockSlow(20.0))
    );
    assert_eq!(
        one(&|d| d.link = DayLink::wifi(Some(-71))),
        watch(Signal::WifiWeak(-71))
    );
    assert_eq!(
        one(&|d| d.link = DayLink::wifi(Some(-70))),
        Verdict::Stable { days: 1 }
    );
    assert_eq!(
        one(&|d| d.link = DayLink::ethernet(1)),
        watch(Signal::EthernetDown(1))
    );
    assert_eq!(
        one(&|d| d.link = DayLink::ethernet(0)),
        Verdict::Stable { days: 1 }
    );
}

#[test]
fn no_day_is_an_empty_verdict() {
    assert_eq!(verdict(&[], &limits(None, None)), Verdict::Empty);
}

// ---- R3: the answer ----

#[test]
fn the_answer_has_today_on_top_then_the_kept_days_and_the_verdict() {
    let mut trends = HealthTrends::new();
    let text = json!({"version": 1, "days": [
        ["2026-12-05", 90, 1700, 1500, 1440, [["watchdog", 1]], 3, "w", -66, null, 1],
    ]});
    trends.load(&text.to_string()).unwrap();
    let start = at("2026-12-06T10:00:00.000Z");
    // Two minutes into a run: its lock waits are not the day's yet (the start's half hour).
    run(
        &mut trends,
        start,
        MINUTE,
        2,
        &TimeZone::UTC,
        "power-on",
        |_| Sample {
            flash_writes: Some(4),
            link: LinkSample::Wifi { rssi: Some(-61) },
            ..sample(91, 1690, 800)
        },
    );
    let body = answer(&trends, start + MINUTE);
    assert_eq!(
        body["days"],
        json!([
            {"date": "2026-12-06", "internalMinKb": 91, "psramMinKb": 1690, "lockMaxMs": null,
             "uptimeMin": 2, "restarts": [{"reason": "power-on", "count": 1}], "incidents": 0,
             "flashWrites": 4, "link": {"kind": "wifi", "worstRssi": -61}, "today": true},
            {"date": "2026-12-05", "internalMinKb": 90, "psramMinKb": 1700, "lockMaxMs": 1.5,
             "uptimeMin": 1440, "restarts": [{"reason": "watchdog", "count": 1}], "incidents": 1,
             "flashWrites": 3, "link": {"kind": "wifi", "worstRssi": -66}},
        ])
    );
    assert_eq!(
        body["verdict"],
        json!({"kind": "watch", "signal": "restarts", "value": 1.0, "days": 2})
    );
    assert_eq!(
        body["limits"],
        json!({"internalKb": {"warning": 57, "error": 38},
               "psramKb": {"warning": 615, "error": 307},
               "lockMs": {"warning": 20, "error": 100},
               "rssiDbm": {"warning": -70, "error": -80},
               "downMin": {"warning": 1, "error": 5}})
    );
    assert_eq!(
        body["floors"],
        json!({"internalKb": 38, "psramKb": 512, "lockMs": 20, "rssiDbm": -70})
    );
    let keys: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        [
            "days", "floors", "from", "limits", "linkKind", "series", "step", "verdict"
        ]
    );
}

#[test]
fn an_empty_history_answers_48_nulls_no_day_and_an_empty_verdict() {
    let trends = HealthTrends::new();
    let body = answer(&trends, at("2026-12-06T10:00:00.000Z"));
    for name in ["internalKb", "psramKb", "lockMs", "link"] {
        let points = body["series"][name].as_array().unwrap();
        assert_eq!(points.len(), 48, "{name}");
        assert!(points.iter().all(Value::is_null), "{name}");
    }
    assert_eq!(body["days"], json!([]));
    assert_eq!(body["verdict"], json!({"kind": "empty"}));
    assert_eq!(body["linkKind"], Value::Null);
}

#[test]
fn a_sample_is_due_once_a_minute() {
    let mut trends = HealthTrends::new();
    assert!(!trends.sample_due(59_999));
    assert!(trends.sample_due(60_000));
    trends.record(&Sample::default(), 0, 60_000, &TimeZone::UTC, "power-on");
    assert!(!trends.sample_due(119_999));
    assert!(trends.sample_due(120_000));
}

#[test]
fn the_first_half_hour_of_a_start_stays_on_the_line_but_not_in_the_day() {
    let mut trends = HealthTrends::new();
    let start = at("2026-12-08T07:00:00.000Z");
    // A start: 176 ms at minute 3 (the catalogue, the Wi-Fi), then 1 ms; 30 ms at minute 40.
    run(
        &mut trends,
        start,
        MINUTE,
        60,
        &TimeZone::UTC,
        "asked",
        |i| match i {
            3 => sample(90, 1700, 176_300),
            40 => sample(90, 1700, 30_000),
            _ => sample(90, 1700, 1_000),
        },
    );
    let body = answer(&trends, start + 59 * MINUTE);
    // The line keeps the spike.
    assert_eq!(body["series"]["lockMs"][46], json!(176.3));
    // The day, and so the verdict, counts from the 30th minute after the start.
    assert_eq!(body["days"][0]["lockMaxMs"], json!(30.0));
    assert_eq!(
        body["verdict"],
        json!({"kind": "watch", "signal": "lockSlow", "value": 30.0, "days": 1})
    );
}
