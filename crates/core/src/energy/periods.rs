//! The periods a meter counts (spec 096 R2.4): the local hour, day, month and year of the home's
//! time zone. The hour is the UTC instant of the local hour's start, so the two 02:00 hours of a
//! daylight-saving night are two distinct periods.

use crate::devices::{civil_from_days, days_from_civil};
use crate::settings::tz::TimeZone;

const MS_PER_HOUR: i64 = 3_600_000;
const MS_PER_DAY: i64 = 86_400_000;

/// A local date, `(year, month, day)`.
pub(crate) type Day = (i32, u32, u32);

/// The four periods current at an instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Periods {
    /// UTC milliseconds of the local hour's start.
    pub hour: u64,
    pub day: Day,
    pub month: (i32, u32),
    pub year: i32,
}

/// The periods of `now` (milliseconds since 1970, UTC) in `zone`.
pub(crate) fn periods_at(now: u64, zone: &TimeZone) -> Periods {
    let utc = i64::try_from(now).unwrap_or(i64::MAX / 4);
    let offset = zone.offset_at(utc) * 1000;
    let local = utc + offset;
    let (year, month, day) = civil_from_days(local.div_euclid(MS_PER_DAY));
    let year = i32::try_from(year).unwrap_or(0);
    let start = local - local.rem_euclid(MS_PER_HOUR) - offset;
    Periods {
        hour: u64::try_from(start).unwrap_or(0),
        day: (year, month, day),
        month: (year, month),
        year,
    }
}

/// `YYYY-MM-DD`.
pub(crate) fn day_text(day: Day) -> String {
    format!("{:04}-{:02}-{:02}", day.0, day.1, day.2)
}

/// `YYYY-MM`.
pub(crate) fn month_text(month: (i32, u32)) -> String {
    format!("{:04}-{:02}", month.0, month.1)
}

/// A `YYYY-MM-DD` that is a real date.
pub(crate) fn parse_day(text: &str) -> Option<Day> {
    let mut parts = text.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || text.len() != 10 || !(1..=12).contains(&month) {
        return None;
    }
    // A date that civil time moves (the 31st of April) is not one.
    let back = civil_from_days(days_from_civil(i64::from(year), month, day));
    (back == (i64::from(year), month, day)).then_some((year, month, day))
}

/// A `YYYY-MM`.
pub(crate) fn parse_month(text: &str) -> Option<(i32, u32)> {
    let (year, month) = text.split_once('-')?;
    let month: u32 = month.parse().ok()?;
    if text.len() != 7 || !(1..=12).contains(&month) {
        return None;
    }
    Some((year.parse().ok()?, month))
}

/// A day as one number, 0 never a day: `year x 512 + month x 32 + day`.
pub(crate) fn pack_day(day: Day) -> u32 {
    u32::try_from(day.0).unwrap_or(0) * 512 + day.1 * 32 + day.2
}

pub(crate) fn unpack_day(packed: u32) -> Option<Day> {
    (packed != 0).then(|| {
        (
            i32::try_from(packed / 512).unwrap_or(0),
            packed / 32 % 16,
            packed % 32,
        )
    })
}

/// A month as one number, 0 never a month: `year x 16 + month`.
pub(crate) fn pack_month(month: (i32, u32)) -> u32 {
    u32::try_from(month.0).unwrap_or(0) * 16 + month.1
}

pub(crate) fn unpack_month(packed: u32) -> Option<(i32, u32)> {
    (packed != 0).then(|| (i32::try_from(packed / 16).unwrap_or(0), packed % 16))
}

/// A year as one number, 0 for none (a year outside 1 to 65535 is none: never a real date).
pub(crate) fn pack_year(year: i32) -> u16 {
    u16::try_from(year).unwrap_or(0)
}
