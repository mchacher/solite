//! `GET /api/v1/system/health` (spec 112 R3): the 48 half hours, the days newest first with today
//! on top, the colour limits the interface uses, and the one-line verdict (R4). Serialized straight
//! to text (no JSON tree): about 6 KB at most.

use serde::Serialize;

use super::{
    DaySummary, HEALTH_POINTS, HealthTrends, KIND_ETHERNET, KIND_WIFI, LinkKind, MAX_HEALTH_DAYS,
    NO_KB, NO_LINK, NO_US,
};
use crate::devices::format_iso;

/// Internal RAM, in % of its total free: red under 10 % (near where a TLS connection fails),
/// orange under 15 %. A field alarm, apart from the 64 KB margin the QEMU check keeps while
/// developing (D27): the box ran fine at 62 KB during an update (the user, 2026-12-08).
const INTERNAL_WARNING_FREE_PERCENT: u32 = 15;
const INTERNAL_ERROR_FREE_PERCENT: u32 = 10;
/// The same in KB when the total is unknown (the Mac): 15 % and 10 % of the box's 379 KB.
pub const INTERNAL_WARNING_KB: u32 = 57;
pub const INTERNAL_ERROR_KB: u32 = 38;
/// The PSRAM as the Memory bar: orange from 70 % used, red above 85 %.
const PSRAM_WARNING_USED_PERCENT: u32 = 70;
const PSRAM_ERROR_USED_PERCENT: u32 = 85;
/// The longest home-lock wait, in milliseconds: orange from 20 (D124's threshold), red above 100.
pub const LOCK_WARNING_MS: u32 = 20;
pub const LOCK_ERROR_MS: u32 = 100;
/// The Wi-Fi's RSSI, in dBm: orange under -70, red under -80.
pub const RSSI_WARNING_DBM: i32 = -70;
pub const RSSI_ERROR_DBM: i32 = -80;
/// The Ethernet's minutes down in a day: orange from 1, red above 5.
pub const DOWN_WARNING_MIN: u32 = 1;
pub const DOWN_ERROR_MIN: u32 = 5;
/// The internal RAM's lowest may drop this much from the first day to the last and stay stable.
pub const STABLE_DROP_KB: u32 = 4;

/// A colour: green, orange, red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tone {
    Success,
    Warning,
    Error,
}

/// Two thresholds. For a figure where lower is worse (memories, RSSI): red under `error`, orange
/// under `warning`. Where higher is worse (lock wait, minutes down): red above `error`, orange
/// from `warning`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Band {
    pub warning: i32,
    pub error: i32,
}

impl Band {
    fn lower_worse(self, value: i32) -> Tone {
        if value < self.error {
            Tone::Error
        } else if value < self.warning {
            Tone::Warning
        } else {
            Tone::Success
        }
    }

    fn higher_worse(self, value: i32) -> Tone {
        if value > self.error {
            Tone::Error
        } else if value >= self.warning {
            Tone::Warning
        } else {
            Tone::Success
        }
    }
}

/// The limits of the colours, sent with the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub internal_kb: Band,
    /// `None` when the PSRAM's total is not known (the Mac).
    pub psram_kb: Option<Band>,
    pub lock_ms: Band,
    pub rssi_dbm: Band,
    pub down_min: Band,
}

fn to_i32(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The limits, the PSRAM's from its total in bytes (free KB under 30 % of it is 70 % used), the
/// internal RAM's from its total in bytes (orange under 15 % free, red under 10 %).
pub fn limits(psram_total: Option<usize>, internal_total: Option<usize>) -> Limits {
    let psram_kb = psram_total.map(|total| {
        let total_kb = u32::try_from(total / 1024).unwrap_or(u32::MAX);
        Band {
            warning: to_i32(total_kb * (100 - PSRAM_WARNING_USED_PERCENT) / 100 + 1),
            error: to_i32(total_kb * (100 - PSRAM_ERROR_USED_PERCENT) / 100),
        }
    });
    let internal_kb = internal_total.map_or(
        Band {
            warning: to_i32(INTERNAL_WARNING_KB),
            error: to_i32(INTERNAL_ERROR_KB),
        },
        |total| {
            let total_kb = u32::try_from(total / 1024).unwrap_or(u32::MAX);
            Band {
                warning: to_i32(total_kb * INTERNAL_WARNING_FREE_PERCENT / 100),
                error: to_i32(total_kb * INTERNAL_ERROR_FREE_PERCENT / 100),
            }
        },
    );
    Limits {
        internal_kb,
        psram_kb,
        lock_ms: Band {
            warning: to_i32(LOCK_WARNING_MS),
            error: to_i32(LOCK_ERROR_MS),
        },
        rssi_dbm: Band {
            warning: RSSI_WARNING_DBM,
            error: RSSI_ERROR_DBM,
        },
        down_min: Band {
            warning: to_i32(DOWN_WARNING_MIN),
            error: to_i32(DOWN_ERROR_MIN),
        },
    }
}

/// The verdict's worst signal (R4), with its figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Signal {
    /// Restarts that are incidents, over the days.
    Restarts(u32),
    /// The lowest internal RAM, KB.
    InternalLow(u32),
    /// The internal RAM's lowest down by this many KB from the first day to the last.
    InternalDown(u32),
    PsramLow(u32),
    /// The longest lock wait, ms.
    LockSlow(f64),
    /// The worst RSSI, dBm.
    WifiWeak(i32),
    /// The most minutes down in a day.
    EthernetDown(u32),
}

/// The one line above the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// No day yet.
    Empty,
    /// Every day green, the internal RAM's lowest down by `STABLE_DROP_KB` at most.
    Stable {
        days: usize,
    },
    Watch {
        signal: Signal,
        days: usize,
    },
}

fn incidents_tone(count: u32) -> Tone {
    match count {
        0 => Tone::Success,
        1 => Tone::Warning,
        _ => Tone::Error,
    }
}

/// The verdict over `days`, newest first (today and the kept days, at most `MAX_HEALTH_DAYS`): the
/// reddest signal, ties in this order: restarts, internal RAM low, internal RAM down, PSRAM low,
/// lock wait, link.
pub fn verdict(days: &[DaySummary], limits: &Limits) -> Verdict {
    let days = &days[..days.len().min(MAX_HEALTH_DAYS)];
    if days.is_empty() {
        return Verdict::Empty;
    }
    let mut candidates: Vec<(Tone, Signal)> = Vec::with_capacity(6);
    let restarts_tone = days
        .iter()
        .map(|d| incidents_tone(d.incident_count()))
        .max()
        .unwrap_or(Tone::Success);
    let incidents: u32 = days.iter().map(DaySummary::incident_count).sum();
    candidates.push((restarts_tone, Signal::Restarts(incidents)));
    if let Some(low) = days.iter().filter_map(|d| d.internal_min_kb).min() {
        let low = u32::from(low);
        candidates.push((
            limits.internal_kb.lower_worse(to_i32(low)),
            Signal::InternalLow(low),
        ));
    }
    // Newest first: the last with a figure is the first day.
    let mut internal = days.iter().filter_map(|d| d.internal_min_kb);
    if let (Some(last), Some(first)) = (internal.next(), internal.next_back()) {
        let drop = u32::from(first.saturating_sub(last));
        let tone = if drop > STABLE_DROP_KB {
            Tone::Warning
        } else {
            Tone::Success
        };
        candidates.push((tone, Signal::InternalDown(drop)));
    }
    if let (Some(band), Some(low)) = (
        limits.psram_kb,
        days.iter().filter_map(|d| d.psram_min_kb).min(),
    ) {
        let low = u32::from(low);
        candidates.push((band.lower_worse(to_i32(low)), Signal::PsramLow(low)));
    }
    if let Some(us) = days.iter().filter_map(|d| d.lock_max_us).max() {
        let tone = if us > LOCK_ERROR_MS * 1000 {
            Tone::Error
        } else if us >= LOCK_WARNING_MS * 1000 {
            Tone::Warning
        } else {
            Tone::Success
        };
        candidates.push((tone, Signal::LockSlow(lock_ms(us))));
    }
    let rssi = days.iter().filter_map(|d| d.link.rssi()).min();
    if let Some(rssi) = rssi {
        let rssi = i32::from(rssi);
        candidates.push((limits.rssi_dbm.lower_worse(rssi), Signal::WifiWeak(rssi)));
    }
    let down = days
        .iter()
        .filter_map(|d| d.link.down_min.map(u32::from))
        .max();
    if let Some(down) = down {
        candidates.push((
            limits.down_min.higher_worse(to_i32(down)),
            Signal::EthernetDown(down),
        ));
    }
    let worst = candidates.iter().map(|(tone, _)| *tone).max();
    match worst {
        Some(tone) if tone > Tone::Success => {
            let signal = candidates
                .iter()
                .find(|(t, _)| *t == tone)
                .map(|(_, s)| *s)
                .unwrap_or(Signal::Restarts(incidents));
            Verdict::Watch {
                signal,
                days: days.len(),
            }
        }
        _ => Verdict::Stable { days: days.len() },
    }
}

/// Microseconds as milliseconds with one decimal.
fn lock_ms(us: u32) -> f64 {
    f64::from(us.saturating_add(50) / 100) / 10.0
}

// ---- The answer's JSON ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Series {
    internal_kb: Vec<Option<u16>>,
    psram_kb: Vec<Option<u16>>,
    lock_ms: Vec<Option<f64>>,
    link: Vec<Option<i16>>,
}

#[derive(Serialize)]
struct RestartJson {
    reason: &'static str,
    count: u32,
}

/// The day's last link kind, with each figure the day has: a day that lost its cable and
/// went on over Wi-Fi keeps its minutes down beside its RSSI.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkJson {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    worst_rssi: Option<Option<i16>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    down_min: Option<u16>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DayJson {
    date: String,
    internal_min_kb: Option<u16>,
    psram_min_kb: Option<u16>,
    lock_max_ms: Option<f64>,
    uptime_min: u16,
    restarts: Vec<RestartJson>,
    /// The restarts that are incidents (the reasons the supervisor counts), which colour the cell.
    incidents: u32,
    flash_writes: Option<u32>,
    link: Option<LinkJson>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    today: bool,
}

impl DayJson {
    fn of(day: &DaySummary, today: bool) -> DayJson {
        DayJson {
            date: day.date_text(),
            internal_min_kb: day.internal_min_kb,
            psram_min_kb: day.psram_min_kb,
            lock_max_ms: day.lock_max_us.map(lock_ms),
            uptime_min: day.uptime_min,
            restarts: day
                .restarts()
                .into_iter()
                .map(|(reason, count)| RestartJson { reason, count })
                .collect(),
            incidents: day.incident_count(),
            flash_writes: day.flash_writes,
            link: match day.link.kind {
                LinkKind::None => None,
                kind => Some(LinkJson {
                    kind: if kind == LinkKind::Wifi {
                        "wifi"
                    } else {
                        "ethernet"
                    },
                    worst_rssi: day.link.worst_rssi,
                    down_min: day.link.down_min,
                }),
            },
            today,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Floors {
    internal_kb: u32,
    psram_kb: u32,
    lock_ms: u32,
    rssi_dbm: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VerdictJson {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    signal: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    days: Option<usize>,
}

impl VerdictJson {
    fn of(verdict: Verdict) -> VerdictJson {
        match verdict {
            Verdict::Empty => VerdictJson {
                kind: "empty",
                signal: None,
                value: None,
                days: None,
            },
            Verdict::Stable { days } => VerdictJson {
                kind: "stable",
                signal: None,
                value: None,
                days: Some(days),
            },
            Verdict::Watch { signal, days } => {
                let (name, value) = match signal {
                    Signal::Restarts(n) => ("restarts", f64::from(n)),
                    Signal::InternalLow(kb) => ("internalLow", f64::from(kb)),
                    Signal::InternalDown(kb) => ("internalDown", f64::from(kb)),
                    Signal::PsramLow(kb) => ("psramLow", f64::from(kb)),
                    Signal::LockSlow(ms) => ("lockSlow", ms),
                    Signal::WifiWeak(dbm) => ("wifiWeak", f64::from(dbm)),
                    Signal::EthernetDown(min) => ("ethernetDown", f64::from(min)),
                };
                VerdictJson {
                    kind: "watch",
                    signal: Some(name),
                    value: Some(value),
                    days: Some(days),
                }
            }
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    series: Series,
    step: &'static str,
    from: String,
    link_kind: Option<&'static str>,
    limits: Limits,
    floors: Floors,
    days: Vec<DayJson>,
    verdict: VerdictJson,
}

impl HealthTrends {
    /// Today (once dated) then the kept days, newest first, at most `MAX_HEALTH_DAYS` + 1.
    pub fn days_newest_first(&self) -> Vec<(DaySummary, bool)> {
        let mut list = Vec::with_capacity(self.days.len() + 1);
        if let Some(today) = self.today() {
            list.push((today, true));
        }
        list.extend(self.days.iter().rev().map(|d| (*d, false)));
        list
    }

    /// The answer of `GET /api/v1/system/health` at `now`; `totals` (PSRAM, internal RAM) and
    /// `psram_reserve` in bytes give the limits and the dashed lines.
    pub fn answer(
        &self,
        now: u64,
        totals: (Option<usize>, Option<usize>),
        psram_reserve: usize,
    ) -> String {
        let (from, window) = self.window(now);
        let current = self.link_kind;
        let mut series = Series {
            internal_kb: Vec::with_capacity(HEALTH_POINTS),
            psram_kb: Vec::with_capacity(HEALTH_POINTS),
            lock_ms: Vec::with_capacity(HEALTH_POINTS),
            link: Vec::with_capacity(HEALTH_POINTS),
        };
        for point in &window {
            series
                .internal_kb
                .push(point.map(|p| p.internal_kb).filter(|kb| *kb != NO_KB));
            series
                .psram_kb
                .push(point.map(|p| p.psram_kb).filter(|kb| *kb != NO_KB));
            series.lock_ms.push(
                point
                    .map(|p| p.lock_us)
                    .filter(|us| *us != NO_US)
                    .map(lock_ms),
            );
            series.link.push(point.and_then(|p| match p.kind {
                KIND_WIFI if current == KIND_WIFI && p.link != NO_LINK => Some(p.link),
                KIND_ETHERNET if current == KIND_ETHERNET => Some(p.link / 60),
                _ => None,
            }));
        }
        let days = self.days_newest_first();
        let limits = limits(totals.0, totals.1);
        // The dashed line of the internal RAM is its red limit.
        let internal_floor = u32::try_from(limits.internal_kb.error).unwrap_or(0);
        let summaries: Vec<DaySummary> = days.iter().map(|(d, _)| *d).collect();
        let verdict = verdict(&summaries, &limits);
        let answer = Answer {
            series,
            step: "PT30M",
            from: format_iso(from),
            link_kind: self.link_kind(),
            limits,
            floors: Floors {
                internal_kb: internal_floor,
                psram_kb: u32::try_from(psram_reserve / 1024).unwrap_or(u32::MAX),
                lock_ms: LOCK_WARNING_MS,
                rssi_dbm: RSSI_WARNING_DBM,
            },
            days: days
                .iter()
                .map(|(day, today)| DayJson::of(day, *today))
                .collect(),
            verdict: VerdictJson::of(verdict),
        };
        serde_json::to_string(&answer).unwrap_or_else(|_| "{}".to_string())
    }
}
