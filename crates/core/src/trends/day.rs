//! One day of the box's health (spec 112 R2): the lowest memories, the longest lock wait, the
//! uptime, the restarts and their reasons, the flash writes and the link, and the compact rows of
//! `health.json` that keep 30 of them.
//!
//! Memory: a record is fixed (no heap), about 56 bytes; the restarts are at most
//! `MAX_NAMED_RESTARTS` reasons and one count of the others.

use serde::de::{DeserializeSeed, IgnoredAny, SeqAccess, Visitor};
use serde::ser::{SerializeSeq, SerializeTuple};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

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

/// The kind of a day's last link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkKind {
    #[default]
    None,
    Wifi,
    Ethernet,
}

/// The link of a day: the kind of its last link, the worst Wi-Fi RSSI (dBm) and the Ethernet's
/// minutes down. Both figures are kept when the day changed link (a lost cable restarts the box on
/// Wi-Fi, spec 109: the minutes down stay in the day).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DayLink {
    pub kind: LinkKind,
    /// Some once Wi-Fi was the link that day (`Some(None)`: never joined).
    pub worst_rssi: Option<Option<i16>>,
    /// Some once Ethernet was the link that day.
    pub down_min: Option<u16>,
}

impl DayLink {
    /// A day on Wi-Fi alone.
    pub fn wifi(worst_rssi: Option<i16>) -> DayLink {
        DayLink {
            kind: LinkKind::Wifi,
            worst_rssi: Some(worst_rssi),
            down_min: None,
        }
    }

    /// A day on Ethernet alone.
    pub fn ethernet(down_min: u16) -> DayLink {
        DayLink {
            kind: LinkKind::Ethernet,
            worst_rssi: None,
            down_min: Some(down_min),
        }
    }

    /// The worst RSSI of the day, when Wi-Fi was joined.
    pub fn rssi(&self) -> Option<i16> {
        self.worst_rssi.flatten()
    }

    /// Two parts of one day: the newer part's kind (when it had a link), the worse RSSI, the
    /// minutes down summed.
    fn merge(self, newer: DayLink) -> DayLink {
        let worst_rssi = match (self.worst_rssi, newer.worst_rssi) {
            (Some(a), Some(b)) => Some(min_opt(a, b)),
            (a, None) => a,
            (None, b) => b,
        };
        let down_min = match (self.down_min, newer.down_min) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            (a, None) => a,
            (None, b) => b,
        };
        DayLink {
            kind: if newer.kind == LinkKind::None {
                self.kind
            } else {
                newer.kind
            },
            worst_rssi,
            down_min,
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

/// True when a restart of this reason is an incident: a fault, counted toward the safe mode or not
/// (not a power-on, an asked restart, the safe mode's retry, a brown-out or a lost cable).
pub fn is_incident(reason: &str) -> bool {
    code_of(reason)
        .filter(|code| *code != POWER_ON_CODE)
        .and_then(|code| Reason::from_code(u32::from(code)))
        .is_some_and(|reason| reason.counts() || reason.from_the_network())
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
            link: DayLink::default(),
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

    /// A link given back from a row's three fields.
    fn link_of(
        kind: Option<&str>,
        rssi: Option<i64>,
        down: Option<u64>,
        wifi_seen: bool,
    ) -> Option<DayLink> {
        let kind = match kind {
            None => LinkKind::None,
            Some("w") => LinkKind::Wifi,
            Some("e") => LinkKind::Ethernet,
            Some(_) => return None,
        };
        let worst_rssi = match rssi {
            Some(r) => Some(Some(i16::try_from(r).ok()?)),
            None if wifi_seen => Some(None),
            None => None,
        };
        let down_min = match down {
            Some(d) => Some(u16::try_from(d).ok()?),
            None => None,
        };
        Some(DayLink {
            kind,
            worst_rssi,
            down_min,
        })
    }
}

/// The restarts of a row, written from the record's fixed places (no list built).
struct RowRestarts<'a>(&'a DaySummary);

impl Serialize for RowRestarts<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let day = self.0;
        let named = day.restarts.iter().filter(|(c, n)| *c != 0 && *n > 0);
        let count = named.clone().count() + usize::from(day.other_restarts > 0);
        let mut seq = serializer.serialize_seq(Some(count))?;
        for (code, n) in named {
            seq.serialize_element(&(text_of(*code), n))?;
        }
        if day.other_restarts > 0 {
            seq.serialize_element(&(OTHER_REASON, day.other_restarts))?;
        }
        seq.end()
    }
}

/// `YYYY-MM-DD`, written straight into the output.
struct DateText((i32, u32, u32));

impl std::fmt::Display for DateText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (y, m, d) = self.0;
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

/// A row of `health.json`: `[date, internalMinKb, psramMinKb, lockMaxUs, uptimeMin, [[reason,
/// count]...], flashWrites, link, worstRssi, downMin, wifi]`; `link` (the day's last kind) is
/// `"w"`, `"e"` or `null`, `downMin` `null` when Ethernet was not the link that day, `wifi` 1 when
/// Wi-Fi was. Serialized from the record's fields, no JSON tree.
impl Serialize for DaySummary {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut row = serializer.serialize_tuple(11)?;
        row.serialize_element(&format_args!("{}", DateText(self.date())))?;
        row.serialize_element(&self.internal_min_kb)?;
        row.serialize_element(&self.psram_min_kb)?;
        row.serialize_element(&self.lock_max_us)?;
        row.serialize_element(&self.uptime_min)?;
        row.serialize_element(&RowRestarts(self))?;
        row.serialize_element(&self.flash_writes)?;
        row.serialize_element(&match self.link.kind {
            LinkKind::None => None,
            LinkKind::Wifi => Some("w"),
            LinkKind::Ethernet => Some("e"),
        })?;
        row.serialize_element(&self.link.rssi())?;
        row.serialize_element(&self.link.down_min)?;
        row.serialize_element(&u8::from(self.link.worst_rssi.is_some()))?;
        row.end()
    }
}

/// A row read back: `None` for a row that is not one (its length, a date, a figure out of range),
/// skipped by the caller; a value of the wrong JSON type is the file's error. Read with borrowed
/// texts and the restarts folded into the record's places as they come (no JSON tree, no list).
pub struct RowIn(pub Option<DaySummary>);

impl<'de> Deserialize<'de> for RowIn {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(RowVisitor)
    }
}

struct RowVisitor;

/// The restarts of a row, folded into a record.
struct RestartsIn(DaySummary);

impl<'de> DeserializeSeed<'de> for &mut RestartsIn {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        struct V<'a>(&'a mut DaySummary);
        impl<'de> Visitor<'de> for V<'_> {
            type Value = ();
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a list of [reason, count]")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
                while let Some((reason, count)) = seq.next_element::<(&str, u64)>()? {
                    let count = u16::try_from(count).unwrap_or(u16::MAX);
                    if reason == OTHER_REASON {
                        self.0.other_restarts = self.0.other_restarts.saturating_add(count);
                    } else {
                        self.0.add_restart(reason, count);
                    }
                }
                Ok(())
            }
        }
        deserializer.deserialize_seq(V(&mut self.0))
    }
}

impl<'de> Visitor<'de> for RowVisitor {
    type Value = RowIn;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a day row")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<RowIn, A::Error> {
        // Every element is read whatever happens, so a row too short or too long is skipped
        // without losing the rest of the file.
        let date: Option<&str> = seq.next_element()?;
        let internal: Option<Option<u64>> = seq.next_element()?;
        let psram: Option<Option<u64>> = seq.next_element()?;
        let lock: Option<Option<u64>> = seq.next_element()?;
        let uptime: Option<u64> = seq.next_element()?;
        let mut restarts = RestartsIn(DaySummary::new((1970, 1, 1)));
        let has_restarts = seq.next_element_seed(&mut restarts)?.is_some();
        let flash: Option<Option<u64>> = seq.next_element()?;
        let kind: Option<Option<&str>> = seq.next_element()?;
        let rssi: Option<Option<i64>> = seq.next_element()?;
        let down: Option<Option<u64>> = seq.next_element()?;
        let wifi: Option<u64> = seq.next_element()?;
        let mut extra = false;
        while seq.next_element::<IgnoredAny>()?.is_some() {
            extra = true;
        }
        let row = (|| {
            if extra || !has_restarts {
                return None;
            }
            let mut day = restarts.0;
            day.set_date(parse_day(date?)?);
            let u16_of = |v: Option<u64>| -> Option<Option<u16>> {
                match v {
                    None => Some(None),
                    Some(n) => u16::try_from(n).ok().map(Some),
                }
            };
            let u32_of = |v: Option<u64>| -> Option<Option<u32>> {
                match v {
                    None => Some(None),
                    Some(n) => u32::try_from(n).ok().map(Some),
                }
            };
            day.internal_min_kb = u16_of(internal?)?;
            day.psram_min_kb = u16_of(psram?)?;
            day.lock_max_us = u32_of(lock?)?;
            day.add_uptime(u32::try_from(uptime?).ok()?);
            day.flash_writes = u32_of(flash?)?;
            day.link = DaySummary::link_of(kind?, rssi?, down?, wifi? != 0)?;
            Some(day)
        })();
        Ok(RowIn(row))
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
