//! The 24 hours of history (spec 067): the numeric data of the equipments, kept in RAM as one mean
//! per half hour, for at most `MAX_HISTORY_SERIES` series. Sowel keeps its history in InfluxDB
//! (`src/history/history-query.ts`, `src/history/history-writer.ts`, `src/shared/history-defaults.ts`);
//! the box serves the subset of its read routes that fits (`api/history.rs`). Nothing here is
//! written to flash: a restart empties it (spec 067, "RAM only").
//!
//! Memory: a series holds at most `MAX_HISTORY_BUCKETS` closed buckets of 8 bytes (a bucket number
//! and a mean as `f32`) and the one bucket being filled; so at most about 4 KB for the 8 series,
//! counted in `crates/core/tests/memory_worst_case.rs`.

use std::collections::VecDeque;

use crate::devices::Id;
use crate::equipments::Alias;

/// Series kept: one per (equipment, alias). Past it a new series is not recorded (a series whose
/// binding is gone is dropped first). 8, because the worst case of the engine has 5 KB of room
/// under its 1 MiB ceiling, which is not raised (spec 067, D94).
pub const MAX_HISTORY_SERIES: usize = 8;
/// Closed buckets kept in each series: 24 hours of half hours.
pub const MAX_HISTORY_BUCKETS: usize = 48;
/// The width of a bucket, in milliseconds: Sowel's sparkline window (`aggregateWindow(every: 30m)`).
pub const BUCKET_MS: u64 = 30 * 60_000;

const DAY_MS: u64 = 86_400_000;

/// A closed bucket: the number of its half hour (milliseconds since the epoch divided by
/// `BUCKET_MS`) and the mean of its readings.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bucket {
    number: u32,
    mean: f32,
}

/// The bucket being filled.
#[derive(Debug, Clone, Copy)]
struct Open {
    number: u32,
    sum: f64,
    count: u32,
}

impl Open {
    fn mean(&self) -> f32 {
        (self.sum / f64::from(self.count.max(1))) as f32
    }
}

#[derive(Debug)]
struct Series {
    equipment: Id,
    alias: Alias,
    closed: VecDeque<Bucket>,
    open: Option<Open>,
}

impl Series {
    fn new(equipment: Id, alias: Alias) -> Series {
        Series {
            equipment,
            alias,
            closed: VecDeque::with_capacity(MAX_HISTORY_BUCKETS),
            open: None,
        }
    }

    /// The last bucket number written, closed or open.
    fn last_number(&self) -> Option<u32> {
        self.open
            .map(|o| o.number)
            .or_else(|| self.closed.back().map(|b| b.number))
    }

    fn add(&mut self, number: u32, value: f64) {
        if self.last_number().is_some_and(|last| number < last) {
            // The clock went back: the reading belongs to no bucket that can still be written.
            return;
        }
        match &mut self.open {
            Some(open) if open.number == number => {
                open.sum += value;
                open.count = open.count.saturating_add(1);
            }
            _ => {
                if let Some(open) = self.open.take() {
                    self.closed.push_back(Bucket {
                        number: open.number,
                        mean: open.mean(),
                    });
                }
                self.open = Some(Open {
                    number,
                    sum: value,
                    count: 1,
                });
            }
        }
        // The window: a day of half hours ending at this bucket.
        let oldest = number.saturating_sub(MAX_HISTORY_BUCKETS as u32 - 1);
        while self.closed.front().is_some_and(|b| b.number < oldest) {
            self.closed.pop_front();
        }
        while self.closed.len() > MAX_HISTORY_BUCKETS {
            self.closed.pop_front();
        }
    }

    /// The buckets of the last 24 hours at `now`, the open one last.
    fn buckets(&self, now: u64) -> Vec<Bucket> {
        let current = bucket_of(now);
        let oldest = current.saturating_sub(MAX_HISTORY_BUCKETS as u32 - 1);
        let mut out: Vec<Bucket> = self
            .closed
            .iter()
            .filter(|b| b.number >= oldest)
            .copied()
            .collect();
        if let Some(open) = self.open.filter(|o| o.number >= oldest) {
            out.push(Bucket {
                number: open.number,
                mean: open.mean(),
            });
        }
        out
    }
}

fn bucket_of(ms: u64) -> u32 {
    u32::try_from(ms / BUCKET_MS).unwrap_or(u32::MAX)
}

/// Sowel's `HistoryPoint` (`src/shared/types.ts`).
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    /// Start of the bucket, milliseconds since the epoch.
    pub time: u64,
    pub value: f64,
    /// Only for an hour or a day (aggregated data).
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// What a query asks for, Sowel's `aggregation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aggregation {
    Raw,
    Hour,
    Day,
    Auto,
}

/// Sowel's `resolution`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Raw,
    Hour,
    Day,
}

impl Resolution {
    pub fn as_str(self) -> &'static str {
        match self {
            Resolution::Raw => "raw",
            Resolution::Hour => "1h",
            Resolution::Day => "1d",
        }
    }
}

/// The categories recorded: Sowel's defaults ON (`src/shared/history-defaults.ts`) that the box
/// has, less the cumulative `energy`, and the slow `battery`, `voltage` and `shutter_position`,
/// which would take a series of the 8. The aliases `setpoint` and `power` are on whatever their
/// category.
pub fn recorded(alias: &str, category: &str) -> bool {
    matches!(alias, "setpoint" | "power")
        || matches!(
            category,
            "temperature" | "humidity" | "pressure" | "luminosity" | "power" | "current"
        )
}

/// The history: at most `MAX_HISTORY_SERIES` series.
#[derive(Debug, Default)]
pub struct History {
    series: Vec<Series>,
}

impl History {
    pub fn new() -> History {
        History::default()
    }

    pub fn len(&self) -> usize {
        self.series.len()
    }

    pub fn is_empty(&self) -> bool {
        self.series.is_empty()
    }

    /// Records a reading at `now` (milliseconds). When the 8 series are taken, the ones whose
    /// binding `alive` no longer finds are dropped; if none is, the reading of the new series is
    /// not recorded.
    pub fn record(
        &mut self,
        equipment: Id,
        alias: &Alias,
        value: f64,
        now: u64,
        alive: &dyn Fn(&Id, &Alias) -> bool,
    ) {
        if !value.is_finite() {
            return;
        }
        let number = bucket_of(now);
        let found = self
            .series
            .iter()
            .position(|s| s.equipment == equipment && s.alias == *alias);
        let index = match found {
            Some(index) => index,
            None => {
                if self.series.len() >= MAX_HISTORY_SERIES {
                    self.series.retain(|s| alive(&s.equipment, &s.alias));
                }
                if self.series.len() >= MAX_HISTORY_SERIES {
                    log::debug!(
                        "history: {MAX_HISTORY_SERIES} series taken, {alias:?} not recorded"
                    );
                    return;
                }
                self.series.push(Series::new(equipment, alias.clone()));
                self.series.len() - 1
            }
        };
        self.series[index].add(number, value);
    }

    /// The aliases of an equipment that have data in the last 24 hours at `now`.
    pub fn aliases(&self, equipment: &Id, now: u64) -> Vec<String> {
        self.series
            .iter()
            .filter(|s| s.equipment == *equipment && !s.buckets(now).is_empty())
            .map(|s| s.alias.to_string())
            .collect()
    }

    /// `GET /history/sparkline/:equipmentId/:alias`: the means of the last 24 hours, the oldest
    /// first, at most 48.
    pub fn sparkline(&self, equipment: &Id, alias: &str, now: u64) -> Vec<f64> {
        self.find(equipment, alias)
            .map(|s| s.buckets(now).iter().map(|b| round(b.mean)).collect())
            .unwrap_or_default()
    }

    /// `GET /history/:equipmentId/:alias`: the points between `from` and `to` (milliseconds), and
    /// the resolution they have. `Auto` is Sowel's rule: up to 6 hours the buckets, up to 7 days
    /// hours, else days; a `power` series keeps the buckets up to 24 hours.
    pub fn query(
        &self,
        equipment: &Id,
        alias: &str,
        category: Option<&str>,
        range: (u64, u64),
        aggregation: Aggregation,
        now: u64,
    ) -> (Vec<Point>, Resolution) {
        let (from, to) = range;
        let resolution = match aggregation {
            Aggregation::Raw => Resolution::Raw,
            Aggregation::Hour => Resolution::Hour,
            Aggregation::Day => Resolution::Day,
            Aggregation::Auto => {
                let hours = to.saturating_sub(from) / 3_600_000;
                let raw_up_to = if category == Some("power") { 24 } else { 6 };
                if hours <= raw_up_to {
                    Resolution::Raw
                } else if hours <= 168 {
                    Resolution::Hour
                } else {
                    Resolution::Day
                }
            }
        };
        let Some(series) = self.find(equipment, alias) else {
            return (Vec::new(), resolution);
        };
        let buckets: Vec<Bucket> = series
            .buckets(now)
            .into_iter()
            .filter(|b| {
                let start = u64::from(b.number) * BUCKET_MS;
                start + BUCKET_MS > from && start <= to
            })
            .collect();
        let step = match resolution {
            Resolution::Raw => {
                return (
                    buckets
                        .iter()
                        .map(|b| Point {
                            time: u64::from(b.number) * BUCKET_MS,
                            value: round(b.mean),
                            min: None,
                            max: None,
                        })
                        .collect(),
                    resolution,
                );
            }
            Resolution::Hour => 3_600_000,
            Resolution::Day => DAY_MS,
        };
        let mut points: Vec<Point> = Vec::new();
        let mut group: Vec<f64> = Vec::new();
        let mut group_start = 0u64;
        let flush = |points: &mut Vec<Point>, group: &mut Vec<f64>, start: u64| {
            if group.is_empty() {
                return;
            }
            let sum: f64 = group.iter().sum();
            let min = group.iter().copied().fold(f64::INFINITY, f64::min);
            let max = group.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            points.push(Point {
                time: start,
                value: round_f64(sum / group.len() as f64),
                min: Some(round_f64(min)),
                max: Some(round_f64(max)),
            });
            group.clear();
        };
        for bucket in &buckets {
            let start = u64::from(bucket.number) * BUCKET_MS / step * step;
            if !group.is_empty() && start != group_start {
                flush(&mut points, &mut group, group_start);
            }
            group_start = start;
            group.push(f64::from(bucket.mean));
        }
        flush(&mut points, &mut group, group_start);
        (points, resolution)
    }

    fn find(&self, equipment: &Id, alias: &str) -> Option<&Series> {
        self.series
            .iter()
            .find(|s| s.equipment == *equipment && *s.alias == *alias)
    }
}

/// A mean as a number of the answer: three decimals, so a reading of 21.4 stays 21.4 after the
/// `f32`.
fn round(value: f32) -> f64 {
    round_f64(f64::from(value))
}

fn round_f64(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}
