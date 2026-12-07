//! One day of the box's health (spec 112 R2): the lowest memories, the longest lock wait, the
//! uptime, the restarts and their reasons, the flash writes and the link, and the compact rows of
//! `health.json` that keep 30 of them.
//!
//! Memory: a record is fixed (no heap), about 56 bytes; the restarts are at most
//! `MAX_NAMED_RESTARTS` reasons and one count of the others.

use serde_json::Value;

use crate::energy::periods::{Day, day_text, pack_day, parse_day, unpack_day};
use crate::supervisor::Reason;

/// Reasons named in a day; the others are summed in one count (spec 112 R2).
pub const MAX_NAMED_RESTARTS: usize = 4;

/// The code of `power-on` in a record (the supervisor's codes are 1 to 17; 0 is an empty place).
const POWER_ON_CODE: u8 = 255;
const POWER_ON: &str = "power-on";
/// The text of the other reasons' count in the answer.
pub const OTHER_REASON: &str = "other";
/// The longest day, in minutes.
const DAY_MINUTES: u32 = 1440;

/// The link of a day: Wi-Fi with its worst RSSI (dBm), or Ethernet with its minutes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DayLink {
    #[default]
    None,
    Wifi {
        worst_rssi: Option<i16>,
    },
    Ethernet {
        down_min: u16,
    },
}

impl DayLink {
    /// Two parts of one day: the same kind merges (the worse RSSI, the minutes summed); another
    /// kind gives the newer part's.
    fn merge(self, newer: DayLink) -> DayLink {
        match (self, newer) {
            (DayLink::Wifi { worst_rssi: a }, DayLink::Wifi { worst_rssi: b }) => DayLink::Wifi {
                worst_rssi: min_opt(a, b),
            },
            (DayLink::Ethernet { down_min: a }, DayLink::Ethernet { down_min: b }) => {
                DayLink::Ethernet {
                    down_min: a.saturating_add(b),
                }
            }
            (old, DayLink::None) => old,
            (_, new) => new,
        }
    }
}

/// One day's summary. A figure the platform does not read is `None` (the Mac's memories).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DaySummary {
    /// The local date, packed (`year x 512 + month x 32 + day`).
    date: u32,
    pub internal_min_kb: Option<u16>,
    pub psram_min_kb: Option<u16>,
    pub lock_max_us: Option<u32>,
    pub uptime_min: u16,
    /// The reasons named, `(code, count)`, code 0 for an empty place.
    restarts: [(u8, u16); MAX_NAMED_RESTARTS],
    /// The restarts past the named reasons.
    pub other_restarts: u16,
    pub flash_writes: Option<u32>,
    pub link: DayLink,
}

fn min_opt<T: Ord>(a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

fn max_opt<T: Ord>(a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

fn sum_opt(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.saturating_add(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

/// The code a reason's text is kept as; `None` for a text no build writes.
fn code_of(text: &str) -> Option<u8> {
    if text == POWER_ON {
        return Some(POWER_ON_CODE);
    }
    (1..=u8::MAX - 1)
        .map_while(|code| Reason::from_code(u32::from(code)).map(|r| (code, r)))
        .find(|(_, reason)| reason.text() == text)
        .map(|(code, _)| code)
}

fn text_of(code: u8) -> &'static str {
    if code == POWER_ON_CODE {
        return POWER_ON;
    }
    Reason::from_code(u32::from(code)).map_or(OTHER_REASON, Reason::text)
}

/// True when a restart of this reason is an incident: one the supervisor counts toward the safe
/// mode (not a power-on, an asked restart, the safe mode's retry, a brown-out or a lost cable).
pub fn is_incident(reason: &str) -> bool {
    code_of(reason)
        .filter(|code| *code != POWER_ON_CODE)
        .and_then(|code| Reason::from_code(u32::from(code)))
        .is_some_and(Reason::counts)
}

impl DaySummary {
    /// An empty day.
    pub fn new(date: Day) -> DaySummary {
        DaySummary {
            date: pack_day(date),
            internal_min_kb: None,
            psram_min_kb: None,
            lock_max_us: None,
            uptime_min: 0,
            restarts: [(0, 0); MAX_NAMED_RESTARTS],
            other_restarts: 0,
            flash_writes: None,
            link: DayLink::None,
        }
    }

    pub fn date(&self) -> Day {
        unpack_day(self.date).unwrap_or((1970, 1, 1))
    }

    pub(crate) fn packed_date(&self) -> u32 {
        self.date
    }

    pub(crate) fn set_date(&mut self, date: Day) {
        self.date = pack_day(date);
    }

    /// `YYYY-MM-DD`.
    pub fn date_text(&self) -> String {
        day_text(self.date())
    }

    /// The named reasons with their counts, then `other` when some were past them.
    pub fn restarts(&self) -> Vec<(&'static str, u32)> {
        let mut list: Vec<(&'static str, u32)> = self
            .restarts
            .iter()
            .filter(|(code, count)| *code != 0 && *count > 0)
            .map(|(code, count)| (text_of(*code), u32::from(*count)))
            .collect();
        if self.other_restarts > 0 {
            list.push((OTHER_REASON, u32::from(self.other_restarts)));
        }
        list
    }

    /// Every restart of the day.
    pub fn restart_count(&self) -> u32 {
        self.restarts
            .iter()
            .map(|(_, count)| u32::from(*count))
            .sum::<u32>()
            + u32::from(self.other_restarts)
    }

    /// The restarts that are incidents (`is_incident`); the others' count is not one.
    pub fn incident_count(&self) -> u32 {
        self.restarts
            .iter()
            .filter(|(code, _)| *code != 0 && is_incident(text_of(*code)))
            .map(|(_, count)| u32::from(*count))
            .sum()
    }

    /// `count` restarts of `reason`: in its place, else in a free one, else in the others.
    pub fn add_restart(&mut self, reason: &str, count: u16) {
        let Some(code) = code_of(reason) else {
            self.other_restarts = self.other_restarts.saturating_add(count);
            return;
        };
        if let Some(place) = self.restarts.iter_mut().find(|(c, _)| *c == code) {
            place.1 = place.1.saturating_add(count);
        } else if let Some(place) = self.restarts.iter_mut().find(|(c, _)| *c == 0) {
            *place = (code, count);
        } else {
            self.other_restarts = self.other_restarts.saturating_add(count);
        }
    }

    pub fn add_uptime(&mut self, minutes: u32) {
        let total = (u32::from(self.uptime_min) + minutes).min(DAY_MINUTES);
        self.uptime_min = u16::try_from(total).unwrap_or(u16::MAX);
    }

    /// The day this one and `newer` (the same date, later) make: the lowest memories, the longest
    /// wait, the sums of the uptime (at most a day), the restarts and the writes.
    pub fn merge(&mut self, newer: &DaySummary) {
        self.internal_min_kb = min_opt(self.internal_min_kb, newer.internal_min_kb);
        self.psram_min_kb = min_opt(self.psram_min_kb, newer.psram_min_kb);
        self.lock_max_us = max_opt(self.lock_max_us, newer.lock_max_us);
        self.add_uptime(u32::from(newer.uptime_min));
        for (code, count) in newer.restarts {
            if code != 0 && count > 0 {
                self.add_restart(text_of(code), count);
            }
        }
        self.other_restarts = self.other_restarts.saturating_add(newer.other_restarts);
        self.flash_writes = sum_opt(self.flash_writes, newer.flash_writes);
        self.link = self.link.merge(newer.link);
    }

    // ---- The file's compact row ----

    /// `[date, internalMinKb, psramMinKb, lockMaxUs, uptimeMin, [[reason, count]...],
    /// flashWrites, link, linkValue]`; `link` is `"w"`, `"e"` or `null`.
    pub fn to_row(&self) -> Value {
        let restarts: Vec<Value> = self
            .restarts()
            .into_iter()
            .map(|(reason, count)| Value::from(vec![Value::from(reason), Value::from(count)]))
            .collect();
        let (kind, value) = match self.link {
            DayLink::None => (Value::Null, Value::Null),
            DayLink::Wifi { worst_rssi } => (Value::from("w"), Value::from(worst_rssi)),
            DayLink::Ethernet { down_min } => (Value::from("e"), Value::from(down_min)),
        };
        Value::from(vec![
            Value::from(self.date_text()),
            Value::from(self.internal_min_kb),
            Value::from(self.psram_min_kb),
            Value::from(self.lock_max_us),
            Value::from(self.uptime_min),
            Value::from(restarts),
            Value::from(self.flash_writes),
            kind,
            value,
        ])
    }

    /// A row of the file; `None` when it is not one (wrong length, a bad date or figure).
    pub fn from_row(row: &Value) -> Option<DaySummary> {
        let items = row.as_array().filter(|items| items.len() == 9)?;
        let date = parse_day(items[0].as_str()?)?;
        let mut day = DaySummary::new(date);
        let opt_u16 = |v: &Value| -> Option<Option<u16>> {
            if v.is_null() {
                return Some(None);
            }
            v.as_u64().and_then(|n| u16::try_from(n).ok()).map(Some)
        };
        day.internal_min_kb = opt_u16(&items[1])?;
        day.psram_min_kb = opt_u16(&items[2])?;
        day.lock_max_us = if items[3].is_null() {
            None
        } else {
            Some(u32::try_from(items[3].as_u64()?).ok()?)
        };
        let uptime = u32::try_from(items[4].as_u64()?).ok()?;
        day.add_uptime(uptime);
        for pair in items[5].as_array()? {
            let pair = pair.as_array().filter(|p| p.len() == 2)?;
            let reason = pair[0].as_str()?;
            let count = u16::try_from(pair[1].as_u64()?).unwrap_or(u16::MAX);
            if reason == OTHER_REASON {
                day.other_restarts = day.other_restarts.saturating_add(count);
            } else {
                day.add_restart(reason, count);
            }
        }
        day.flash_writes = if items[6].is_null() {
            None
        } else {
            Some(u32::try_from(items[6].as_u64()?).ok()?)
        };
        day.link = match items[7].as_str() {
            None if items[7].is_null() => DayLink::None,
            Some("w") => DayLink::Wifi {
                worst_rssi: if items[8].is_null() {
                    None
                } else {
                    Some(i16::try_from(items[8].as_i64()?).ok()?)
                },
            },
            Some("e") => DayLink::Ethernet {
                down_min: u16::try_from(items[8].as_u64()?).ok()?,
            },
            _ => return None,
        };
        Some(day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_text_has_a_code_and_back() {
        for code in 1..=17u32 {
            let reason = Reason::from_code(code).unwrap();
            let kept = code_of(reason.text()).unwrap();
            assert_eq!(text_of(kept), reason.text());
        }
        assert_eq!(text_of(code_of("power-on").unwrap()), "power-on");
        assert_eq!(code_of("no-such-reason"), None);
    }
}
