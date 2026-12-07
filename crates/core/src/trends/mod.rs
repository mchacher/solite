//! The box's health over time (spec 112): one sample a minute (the free memories, the longest
//! home-lock wait, the flash writes, the link) folded into the 48 half hours of the last 24 hours,
//! in RAM, and into one summary per local day, the last `MAX_HEALTH_DAYS` kept in `health.json`
//! (written once a day, at the day's close, and at a stop that saves). `GET
//! /api/v1/system/health` serves both (`answer`).
//!
//! Memory: the half hours are a fixed ring of 48 points of 16 bytes (768 bytes) inside the home;
//! the days a ring of at most `MAX_HEALTH_DAYS` fixed records of about 56 bytes (1.7 KB), plus
//! today's. Nothing grows with time.

mod answer;
mod day;

pub use answer::{Band, Limits, Signal, Tone, Verdict, limits, verdict};
pub use day::{DayLink, DaySummary, MAX_NAMED_RESTARTS, OTHER_REASON, is_incident};

use std::collections::VecDeque;

use serde_json::Value;

use crate::energy::periods::periods_at;
use crate::home::CLOCK_SET_AFTER_MS;
use crate::settings::tz::TimeZone;

/// Days kept in `health.json` (spec 112 R2); a 31st drops the oldest.
pub const MAX_HEALTH_DAYS: usize = 30;
/// Half hours kept in RAM: 24 hours.
pub const HEALTH_POINTS: usize = 48;
/// The most `health.json` is read at, in bytes: two 4 KB sectors less the slot's header (30 days
/// of compact rows take about 2 KB, 4.5 KB with four reasons named every day).
pub const MAX_HEALTH_FILE_BYTES: usize = 8_128;
/// The width of a half hour, in milliseconds.
pub const STEP_MS: u64 = 30 * 60_000;
/// The engine takes a sample this often, in milliseconds (monotonic).
pub const SAMPLE_EVERY_MS: u64 = 60_000;
/// The file's format.
const FILE_VERSION: u64 = 1;

/// What the box gives the samples beyond the home's own figures: its flash writes since boot and
/// its Wi-Fi station's RSSI. The Mac gives none.
pub trait HealthFeed: Send + Sync + std::fmt::Debug {
    fn flash_writes(&self) -> Option<u32>;
    /// The RSSI in dBm while the station is joined.
    fn rssi(&self) -> Option<i16>;
}

/// The active link at a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkSample {
    #[default]
    None,
    /// Wi-Fi, with the station's RSSI in dBm when it is joined.
    Wifi { rssi: Option<i16> },
    /// Ethernet, its link up or down.
    Ethernet { up: bool },
}

/// One minute's figures. `None`: the platform does not read it (the Mac's memories).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sample {
    /// Free internal RAM, in bytes.
    pub internal_free: Option<usize>,
    /// Free PSRAM, in bytes.
    pub psram_free: Option<usize>,
    /// The longest home-lock wait since the last sample, in microseconds.
    pub lock_wait_us: Option<u32>,
    /// The flash writes since boot.
    pub flash_writes: Option<u32>,
    pub link: LinkSample,
}

const NO_KB: u16 = u16::MAX;
const NO_US: u32 = u32::MAX;
const NO_LINK: i16 = i16::MIN;
const KIND_NONE: u8 = 0;
const KIND_WIFI: u8 = 1;
const KIND_ETHERNET: u8 = 2;

/// One half hour, packed (16 bytes): its number (milliseconds since 1970 over `STEP_MS`; 0 for an
/// empty place), the lowest free memories in KB, the longest lock wait, and the link: the lowest
/// RSSI on Wi-Fi, the seconds down on Ethernet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Point {
    number: u32,
    internal_kb: u16,
    psram_kb: u16,
    lock_us: u32,
    link: i16,
    kind: u8,
}

impl Point {
    const EMPTY: Point = Point {
        number: 0,
        internal_kb: NO_KB,
        psram_kb: NO_KB,
        lock_us: NO_US,
        link: NO_LINK,
        kind: KIND_NONE,
    };

    fn new(number: u32) -> Point {
        Point {
            number,
            ..Point::EMPTY
        }
    }

    /// The sample folded in: the lowest memories, the longest wait, the lowest RSSI or the
    /// seconds down (`seconds`: the time since the last sample).
    fn add(&mut self, sample: &Sample, seconds: u32) {
        if let Some(kb) = kb(sample.internal_free) {
            self.internal_kb = if self.internal_kb == NO_KB {
                kb
            } else {
                self.internal_kb.min(kb)
            };
        }
        if let Some(kb) = kb(sample.psram_free) {
            self.psram_kb = if self.psram_kb == NO_KB {
                kb
            } else {
                self.psram_kb.min(kb)
            };
        }
        if let Some(us) = sample.lock_wait_us {
            let us = us.min(NO_US - 1);
            self.lock_us = if self.lock_us == NO_US {
                us
            } else {
                self.lock_us.max(us)
            };
        }
        match sample.link {
            LinkSample::None => {}
            LinkSample::Wifi { rssi } => {
                if self.kind != KIND_WIFI {
                    self.kind = KIND_WIFI;
                    self.link = NO_LINK;
                }
                if let Some(rssi) = rssi.filter(|r| *r != NO_LINK) {
                    self.link = if self.link == NO_LINK {
                        rssi
                    } else {
                        self.link.min(rssi)
                    };
                }
            }
            LinkSample::Ethernet { up } => {
                if self.kind != KIND_ETHERNET {
                    self.kind = KIND_ETHERNET;
                    self.link = 0;
                }
                if !up {
                    let total = i32::from(self.link) + i32::try_from(seconds).unwrap_or(i32::MAX);
                    self.link = i16::try_from(total.min(1800)).unwrap_or(1800);
                }
            }
        }
    }

    /// Another point folded in (the minutes before the clock was set).
    fn merge(&mut self, other: &Point) {
        if other.internal_kb != NO_KB {
            self.internal_kb = self.internal_kb.min(other.internal_kb);
        }
        if other.psram_kb != NO_KB {
            self.psram_kb = self.psram_kb.min(other.psram_kb);
        }
        if other.lock_us != NO_US {
            self.lock_us = if self.lock_us == NO_US {
                other.lock_us
            } else {
                self.lock_us.max(other.lock_us)
            };
        }
        if self.kind == KIND_NONE {
            self.kind = other.kind;
            self.link = other.link;
        }
    }
}

fn kb(bytes: Option<usize>) -> Option<u16> {
    bytes.map(|b| u16::try_from(b / 1024).unwrap_or(NO_KB - 1))
}

/// Today, as it is being measured: its summary so far (with what a stop wrote for the same date,
/// merged in), the uptime and the flash writes since its start, and the Ethernet's time down.
#[derive(Debug, Clone, Copy)]
struct Today {
    /// False until the clock is set (the date of `summary` means nothing before).
    dated: bool,
    summary: DaySummary,
    /// The monotonic time this part began (the engine's start, or the midnight sample).
    started_mono: u64,
    uptime_ms: u64,
    /// The flash count at this part's start, and the last seen.
    flash_base: Option<u32>,
    flash_last: Option<u32>,
    down_ms: u64,
}

impl Today {
    fn new(started_mono: u64, flash_base: Option<u32>) -> Today {
        Today {
            dated: false,
            summary: DaySummary::new((1970, 1, 1)),
            started_mono,
            uptime_ms: 0,
            flash_base,
            flash_last: flash_base,
            down_ms: 0,
        }
    }

    fn add(&mut self, sample: &Sample, elapsed_ms: u64) {
        let s = &mut self.summary;
        if let Some(kb) = kb(sample.internal_free) {
            s.internal_min_kb = Some(s.internal_min_kb.map_or(kb, |m| m.min(kb)));
        }
        if let Some(kb) = kb(sample.psram_free) {
            s.psram_min_kb = Some(s.psram_min_kb.map_or(kb, |m| m.min(kb)));
        }
        if let Some(us) = sample.lock_wait_us {
            s.lock_max_us = Some(s.lock_max_us.map_or(us, |m| m.max(us)));
        }
        self.uptime_ms = self.uptime_ms.saturating_add(elapsed_ms);
        if let Some(count) = sample.flash_writes {
            if self.flash_base.is_none() {
                self.flash_base = Some(count);
            }
            self.flash_last = Some(count);
        }
        match sample.link {
            LinkSample::None => {}
            LinkSample::Wifi { rssi } => {
                let worst = match s.link {
                    DayLink::Wifi { worst_rssi } => worst_rssi,
                    _ => None,
                };
                s.link = DayLink::Wifi {
                    worst_rssi: match (worst, rssi) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, None) => a,
                        (None, b) => b,
                    },
                };
            }
            LinkSample::Ethernet { up } => {
                if !matches!(s.link, DayLink::Ethernet { .. }) {
                    s.link = DayLink::Ethernet { down_min: 0 };
                    self.down_ms = 0;
                }
                if !up {
                    self.down_ms = self.down_ms.saturating_add(elapsed_ms);
                }
            }
        }
    }

    /// The day so far: the summary with this part's uptime, writes and minutes down added.
    fn snapshot(&self) -> DaySummary {
        let mut day = self.summary;
        day.add_uptime(u32::try_from(self.uptime_ms / 60_000).unwrap_or(u32::MAX));
        if let (Some(base), Some(last)) = (self.flash_base, self.flash_last) {
            let writes = last.saturating_sub(base);
            day.flash_writes = Some(day.flash_writes.unwrap_or(0).saturating_add(writes));
        }
        if let DayLink::Ethernet { down_min } = day.link {
            let added = u16::try_from(self.down_ms / 60_000).unwrap_or(u16::MAX);
            day.link = DayLink::Ethernet {
                down_min: down_min.saturating_add(added),
            };
        }
        day
    }
}

/// The trends: 48 half hours and the kept days, with today.
#[derive(Debug)]
pub struct HealthTrends {
    points: [Point; HEALTH_POINTS],
    /// The minutes measured before the clock was set, merged into the first dated half hour.
    undated: Option<Point>,
    /// The closed days, the oldest first, at most `MAX_HEALTH_DAYS`.
    days: VecDeque<DaySummary>,
    today: Option<Today>,
    /// The monotonic time of the last sample.
    last_mono: Option<u64>,
    /// The kind of the last sample's link.
    link_kind: u8,
    /// A closed day not written yet.
    unsaved: bool,
}

impl Default for HealthTrends {
    fn default() -> Self {
        HealthTrends::new()
    }
}

impl HealthTrends {
    pub fn new() -> HealthTrends {
        HealthTrends {
            points: [Point::EMPTY; HEALTH_POINTS],
            undated: None,
            days: VecDeque::new(),
            today: None,
            last_mono: None,
            link_kind: KIND_NONE,
            unsaved: false,
        }
    }

    /// True when the next sample is due at `mono` (one a minute; the first a minute after the
    /// engine's start).
    pub fn sample_due(&self, mono: u64) -> bool {
        mono >= self.last_mono.unwrap_or(0) + SAMPLE_EVERY_MS
    }

    /// Folds one sample in at `wall` (milliseconds since 1970) and `mono` (the engine's monotonic
    /// clock), the day closing at the local midnight of `zone`. The first sample of a run counts
    /// one restart of `boot_cause` in its day.
    pub fn record(
        &mut self,
        sample: &Sample,
        wall: u64,
        mono: u64,
        zone: &TimeZone,
        boot_cause: &str,
    ) {
        let elapsed = mono.saturating_sub(self.last_mono.unwrap_or(0));
        self.last_mono = Some(mono);
        if self.today.is_none() {
            // The engine's start: its writes since boot belong to this day.
            let mut today = Today::new(0, sample.flash_writes.map(|_| 0));
            today.summary.add_restart(boot_cause, 1);
            self.today = Some(today);
        }
        self.link_kind = match sample.link {
            LinkSample::None => KIND_NONE,
            LinkSample::Wifi { .. } => KIND_WIFI,
            LinkSample::Ethernet { .. } => KIND_ETHERNET,
        };
        let seconds = u32::try_from(elapsed / 1000).unwrap_or(u32::MAX);
        if wall < CLOCK_SET_AFTER_MS {
            self.undated
                .get_or_insert(Point::new(0))
                .add(sample, seconds);
            if let Some(today) = self.today.as_mut() {
                today.add(sample, elapsed);
            }
            return;
        }
        let date = periods_at(wall, zone).day;
        self.date_today(wall, mono, zone);
        let current = self.today.map(|t| t.summary.date());
        if current != Some(date) {
            // Midnight passed (or the part began on another date): that day closes.
            // The writes since the last sample go to the new day.
            let base = self
                .today
                .and_then(|t| t.flash_last)
                .or(sample.flash_writes);
            if let Some(today) = self.today.take() {
                self.close(today.snapshot());
            }
            let mut today = Today::new(mono, base);
            today.dated = true;
            today.summary.set_date(date);
            self.carry(&mut today);
            self.today = Some(today);
        }
        if let Some(today) = self.today.as_mut() {
            today.add(sample, elapsed);
        }
        let number = u32::try_from(wall / STEP_MS).unwrap_or(u32::MAX);
        let place = &mut self.points[number as usize % HEALTH_POINTS];
        if place.number != number {
            *place = Point::new(number);
        }
        if let Some(early) = self.undated.take() {
            place.merge(&early);
        }
        place.add(sample, seconds);
    }

    /// Dates today's part at the first sample after the clock is set: the local date of the part's
    /// start (`wall` less the monotonic time since), with a record of that date kept in the file
    /// (a stop's) merged in.
    fn date_today(&mut self, wall: u64, mono: u64, zone: &TimeZone) {
        let Some(mut today) = self.today.filter(|t| !t.dated) else {
            return;
        };
        let start = wall.saturating_sub(mono.saturating_sub(today.started_mono));
        today.dated = true;
        today.summary.set_date(periods_at(start, zone).day);
        self.carry(&mut today);
        self.today = Some(today);
    }

    /// A kept record of today's date (written by a stop) is taken out of the ring and continued.
    fn carry(&mut self, today: &mut Today) {
        let date = today.summary.packed_date();
        if let Some(index) = self.days.iter().position(|d| d.packed_date() == date)
            && let Some(mut kept) = self.days.remove(index)
        {
            kept.merge(&today.summary);
            today.summary = kept;
        }
    }

    /// A closed day joins the ring in date order (merged with a record of the same date), the
    /// oldest dropped past `MAX_HEALTH_DAYS`, and is to be written.
    fn close(&mut self, day: DaySummary) {
        self.insert(day);
        self.unsaved = true;
    }

    fn insert(&mut self, day: DaySummary) {
        let date = day.packed_date();
        if let Some(kept) = self.days.iter_mut().find(|d| d.packed_date() == date) {
            kept.merge(&day);
            return;
        }
        if self.days.capacity() == 0 {
            self.days.reserve_exact(MAX_HEALTH_DAYS + 1);
        }
        let at = self
            .days
            .iter()
            .position(|d| d.packed_date() > date)
            .unwrap_or(self.days.len());
        self.days.insert(at, day);
        while self.days.len() > MAX_HEALTH_DAYS {
            self.days.pop_front();
        }
    }

    /// The closed days, the oldest first.
    pub fn days(&self) -> impl Iterator<Item = &DaySummary> {
        self.days.iter()
    }

    /// Today so far, once dated.
    pub fn today(&self) -> Option<DaySummary> {
        self.today.filter(|t| t.dated).map(|t| t.snapshot())
    }

    /// True when a closed day is not written yet; with `forced` (a stop, a flush) also when today
    /// is dated, so a restart keeps the day so far.
    pub fn unsaved(&self, forced: bool) -> bool {
        self.unsaved || (forced && self.today.is_some_and(|t| t.dated))
    }

    pub fn take_unsaved(&mut self) {
        self.unsaved = false;
    }

    pub fn mark_unsaved(&mut self) {
        self.unsaved = true;
    }

    /// `health.json`: the closed days, and today's so far with `with_today`.
    pub fn file_json(&self, with_today: bool) -> String {
        let mut rows: Vec<Value> = self.days.iter().map(DaySummary::to_row).collect();
        if with_today && let Some(today) = self.today() {
            rows.push(today.to_row());
        }
        let file = serde_json::json!({"version": FILE_VERSION, "days": rows});
        file.to_string()
    }

    /// The days of `health.json`; a file that is not one is the error (the caller logs it and
    /// keeps an empty history). A row that is not one is skipped; past `MAX_HEALTH_DAYS` the oldest
    /// are dropped.
    pub fn load(&mut self, text: &str) -> Result<(), String> {
        if text.len() > MAX_HEALTH_FILE_BYTES {
            return Err(format!(
                "{} bytes, over {MAX_HEALTH_FILE_BYTES}",
                text.len()
            ));
        }
        let file: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.get("version").and_then(Value::as_u64) != Some(FILE_VERSION) {
            return Err("not version 1".to_string());
        }
        let rows = file
            .get("days")
            .and_then(Value::as_array)
            .ok_or("no days")?;
        for row in rows {
            match DaySummary::from_row(row) {
                Some(day) => self.insert(day),
                None => log::warn!("health: a day of the file skipped"),
            }
        }
        Ok(())
    }

    /// The 48 half hours ending with the one of `now`, as `(start of the first, points)`; a half
    /// hour not measured is all `None`.
    fn window(&self, now: u64) -> (u64, Vec<Option<Point>>) {
        let current = u32::try_from(now / STEP_MS).unwrap_or(u32::MAX);
        let first = current.saturating_sub(HEALTH_POINTS as u32 - 1);
        let points = (first..=current)
            .map(|n| {
                let p = self.points[n as usize % HEALTH_POINTS];
                (p.number == n && n != 0).then_some(p)
            })
            .collect();
        (u64::from(first) * STEP_MS, points)
    }

    /// The link of the last sample: `wifi`, `ethernet` or `None`.
    pub fn link_kind(&self) -> Option<&'static str> {
        match self.link_kind {
            KIND_WIFI => Some("wifi"),
            KIND_ETHERNET => Some("ethernet"),
            _ => None,
        }
    }
}
