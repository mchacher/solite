//! The reads of the history (spec 116, R3): a [`Plan`] copies from the home what a query needs (the
//! place, its start, the file id, the hours held in RAM), the home is let go, then the plan reads
//! the ring (`Storage::ring_read`, headers and the place's cells only, in calls of at most
//! `MAX_RING_READ_BYTES`) and builds the points. The answer is written as text, straight, with no
//! JSON tree (D140's rule): the largest ones are about 26 KB (576 `raw` points) and 30 KB (371 days).

// The chunk sizes are constants of the file's format; `as_chunks` would not read better.
#![allow(clippy::chunks_exact_to_as_chunks)]

use std::fmt::Write as _;
use std::sync::Arc;

use super::ring::{
    DAY_CELL, DAY_HEADER_READ, DAYS_KEPT, HOUR_CELL, HOUR_HEADER, HOUR_SECTORS,
    MAX_RING_READ_BYTES, Means, SLOTS_PER_HOUR, day_cell_offset, day_of, day_offset, day_start,
    decode_day_cell, decode_day_header, decode_hour_cell, decode_hour_header, group_of,
    hour_cell_offset, hour_of, hour_offset, hour_start,
};
use super::{Aggregation, History, MAX_ANSWER_POINTS, MAX_RAW_HOURS, Resolution, round, round_f64};
use crate::devices::{Id, format_iso};
use crate::engine::{HISTORY_RING_FILE, Storage};

const FIVE_MIN_MS: u64 = 300_000;
const HOUR_MS: u64 = 3_600_000;
const HALF_HOUR_MS: u64 = 1_800_000;
/// Hours with a record in the file: 7 days.
const HOURS_KEPT: u32 = HOUR_SECTORS;
/// Hours one `ring_read` reads at a time (a header and a cell each, 84 bytes).
const HOURS_PER_CALL: usize = MAX_RING_READ_BYTES / (HOUR_HEADER + HOUR_CELL);
/// Days back from today computed from their hours when the file has no day cell for them yet: 6,
/// because the hours of the day 7 days back are overwritten by today's (the same sectors).
const RECENT_DAYS: u32 = 6;

/// Sowel's `HistoryPoint` (`src/shared/types.ts`).
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    /// Start of the five minutes, the hour or the day, milliseconds since the epoch.
    pub time: u64,
    pub value: f64,
    /// Only for an hour or a day (aggregated data).
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// What a route reads the history for: the series of an alias, or its 24-hour sparkline.
#[derive(Debug, Clone)]
pub enum Ask {
    Sparkline,
    Series {
        from: u64,
        to: u64,
        aggregation: Aggregation,
        data_type: &'static str,
        category: Option<String>,
    },
}

/// A query, ready to run with the home's lock released: `Reply::HistoryRead` carries it.
pub struct HistoryTicket {
    plan: Plan,
    ask: Ask,
}

impl std::fmt::Debug for HistoryTicket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryTicket")
            .field("ask", &self.ask)
            .finish()
    }
}

/// The text of an answer is sent in pieces of about this many bytes, so that the largest answers
/// (about 26 KB and 30 KB) are never held whole (the engine's memory ceiling, D145).
const CHUNK_BYTES: usize = 2048;

impl HistoryTicket {
    pub fn new(plan: Plan, ask: Ask) -> HistoryTicket {
        HistoryTicket { plan, ask }
    }

    /// Reads the ring (every read is done here, in calls of at most 8 KiB, on the thread that
    /// asks), and returns the answer as a stream of text chunks: no JSON tree, no whole body
    /// (D140's rule).
    pub fn stream(self) -> HistoryStream {
        match &self.ask {
            Ask::Sparkline => {
                let values = self.plan.sparkline();
                let mut out = String::with_capacity(16 + values.len() * 10);
                out.push_str("{\"values\":[");
                for (i, value) in values.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{value}");
                }
                out.push_str("]}");
                HistoryStream::whole(out)
            }
            Ask::Series {
                from,
                to,
                aggregation,
                data_type,
                category,
            } => {
                let resolution = Plan::resolution(*aggregation, *from, *to, category.as_deref());
                let items = self.plan.items(*from, *to, resolution);
                let mut tail = format!(
                    "],\"resolution\":\"{}\",\"dataType\":\"{data_type}\"",
                    resolution.as_str()
                );
                if let Some(category) = category {
                    let _ = write!(
                        tail,
                        ",\"category\":{}",
                        serde_json::to_string(category).unwrap_or_else(|_| "\"\"".to_string())
                    );
                }
                tail.push('}');
                HistoryStream::points(items, tail)
            }
        }
    }

    /// The whole answer text (the plain handler, the tests): the stream put together.
    pub fn answer(self) -> String {
        let mut stream = self.stream();
        let mut out = String::new();
        while let Some(chunk) = stream.next_chunk() {
            out.push_str(&chunk);
        }
        out
    }
}

/// Where the points of an answer come from: the five-minute means of the hours read (a `raw`
/// answer, at most 49 hours), or one aggregate per hour or per day (time, minimum, mean, maximum).
#[derive(Debug)]
enum Items {
    Raw(RawPoints),
    Aggregates(Vec<(u64, [f32; 3])>, usize),
}

#[derive(Debug)]
struct RawPoints {
    hours: Vec<(u32, Means)>,
    hour: usize,
    slot: usize,
    from: u64,
    to: u64,
    now: u64,
    /// Points to leave out at the start so that no answer holds more than `MAX_ANSWER_POINTS`.
    skip: usize,
}

impl RawPoints {
    fn new(hours: Vec<(u32, Means)>, from: u64, to: u64, now: u64) -> RawPoints {
        let mut raw = RawPoints {
            hours,
            hour: 0,
            slot: 0,
            from,
            to,
            now,
            skip: 0,
        };
        let mut count = 0usize;
        while raw.next_point().is_some() {
            count += 1;
        }
        raw.hour = 0;
        raw.slot = 0;
        raw.skip = count.saturating_sub(MAX_ANSWER_POINTS);
        raw
    }

    fn next_point(&mut self) -> Option<Point> {
        while self.hour < self.hours.len() {
            let (hour, means) = &self.hours[self.hour];
            while self.slot < SLOTS_PER_HOUR {
                let slot = self.slot;
                self.slot += 1;
                let mean = means[slot];
                let time = hour_start(*hour) + slot as u64 * FIVE_MIN_MS;
                if !mean.is_finite()
                    || time + FIVE_MIN_MS <= self.from
                    || time > self.to
                    || time > self.now
                {
                    continue;
                }
                return Some(Point {
                    time,
                    value: round(mean),
                    min: None,
                    max: None,
                });
            }
            self.hour += 1;
            self.slot = 0;
        }
        None
    }
}

impl Items {
    fn next_point(&mut self) -> Option<Point> {
        match self {
            Items::Raw(raw) => {
                while raw.skip > 0 {
                    raw.skip -= 1;
                    raw.next_point()?;
                }
                raw.next_point()
            }
            Items::Aggregates(items, next) => {
                let (time, stats) = items.get(*next)?;
                *next += 1;
                Some(aggregate(*time, *stats))
            }
        }
    }

    /// Points left to send, at most `MAX_ANSWER_POINTS` (the aggregates are fewer than that by
    /// construction).
    fn is_over_the_bound(&self) -> bool {
        matches!(self, Items::Aggregates(items, _) if items.len() > MAX_ANSWER_POINTS)
    }
}

/// An answer as text chunks of about `CHUNK_BYTES`; the caller sends each as it gets it (the
/// host's and the box's chunked reply) or puts them together (`HistoryTicket::answer`).
#[derive(Debug)]
pub struct HistoryStream {
    items: Option<Items>,
    /// The text still to send: the whole answer of a sparkline, or the closing of a series.
    rest: Option<String>,
    started: bool,
}

impl HistoryStream {
    fn whole(text: String) -> HistoryStream {
        HistoryStream {
            items: None,
            rest: Some(text),
            started: true,
        }
    }

    fn points(mut items: Items, tail: String) -> HistoryStream {
        if items.is_over_the_bound()
            && let Items::Aggregates(list, _) = &mut items
        {
            list.drain(..list.len() - MAX_ANSWER_POINTS);
        }
        HistoryStream {
            items: Some(items),
            rest: Some(tail),
            started: false,
        }
    }

    /// The next piece of the answer's text; `None` when it is all sent.
    pub fn next_chunk(&mut self) -> Option<String> {
        let mut out = String::new();
        if !self.started {
            self.started = true;
            out.push_str("{\"points\":[");
        }
        let mut first = out.len() == "{\"points\":[".len();
        if let Some(items) = self.items.as_mut() {
            while out.len() < CHUNK_BYTES {
                let Some(point) = items.next_point() else {
                    self.items = None;
                    break;
                };
                if !first {
                    out.push(',');
                }
                first = false;
                write_point(&mut out, &point);
            }
        }
        // The first point of a later chunk is separated from the one before it.
        if self.items.is_some() {
            return Some(out);
        }
        if let Some(rest) = self.rest.take() {
            out.push_str(&rest);
        }
        (!out.is_empty()).then_some(out)
    }
}

fn write_point(out: &mut String, point: &Point) {
    let _ = write!(
        out,
        "{{\"time\":\"{}\",\"value\":{}",
        format_iso(point.time),
        point.value
    );
    if let Some(min) = point.min {
        let _ = write!(out, ",\"min\":{min}");
    }
    if let Some(max) = point.max {
        let _ = write!(out, ",\"max\":{max}");
    }
    out.push('}');
}

/// What a query takes from the home: a series' place, its start, the file, and the hours held in
/// RAM (the closed hour and the hour in progress).
pub struct Plan {
    storage: Option<Arc<dyn Storage + Send + Sync>>,
    file_id: u32,
    place: Option<usize>,
    since: u32,
    now: u64,
    ram: Vec<(u32, Means)>,
}

impl History {
    /// Copies what a query for (`equipment`, `alias`) at `now` needs. `storage`: where the ring
    /// is read; the plan reads no file while the history has none.
    pub fn plan(
        &self,
        equipment: &Id,
        alias: &str,
        now: u64,
        storage: Option<Arc<dyn Storage + Send + Sync>>,
    ) -> Plan {
        let place = self.place_of(equipment, alias);
        Plan {
            storage: storage.filter(|_| self.file_id() != 0),
            file_id: self.file_id(),
            place,
            since: place.map_or(0, |p| self.since_of(p)),
            now,
            ram: place.map(|p| self.ram_hours(p)).unwrap_or_default(),
        }
    }
}

fn mean_of(values: impl Iterator<Item = f32>) -> Option<[f32; 4]> {
    // min, mean, max, count
    let (mut min, mut max, mut sum, mut count) = (f32::INFINITY, f32::NEG_INFINITY, 0.0f64, 0u32);
    for value in values.filter(|v| v.is_finite()) {
        min = min.min(value);
        max = max.max(value);
        sum += f64::from(value);
        count += 1;
    }
    (count > 0).then(|| [min, (sum / f64::from(count)) as f32, max, count as f32])
}

impl Plan {
    /// The resolution an aggregation gives for a range: Sowel's `autoResolution`
    /// (`src/history/history-query.ts`: the range in hours, `raw` up to 6, `1h` up to 168 hours,
    /// else `1d`; for `power`, `raw` up to 24 hours, else `1h`, whatever the length), and, the
    /// box's own bound, a `raw` range over 48 hours answered as `1h` (the answer holds at most
    /// `MAX_ANSWER_POINTS`). A `1h` answer holds the hours of the last 7 days only.
    pub fn resolution(
        aggregation: Aggregation,
        from: u64,
        to: u64,
        category: Option<&str>,
    ) -> Resolution {
        let span = to.saturating_sub(from);
        let resolution = match aggregation {
            Aggregation::Raw => Resolution::Raw,
            Aggregation::Hour => Resolution::Hour,
            Aggregation::Day => Resolution::Day,
            Aggregation::Auto => {
                // Sowel's `rangeMs / 3_600_000`, compared as milliseconds (no rounding).
                if category == Some("power") {
                    if span <= 24 * HOUR_MS {
                        Resolution::Raw
                    } else {
                        Resolution::Hour
                    }
                } else if span <= 6 * HOUR_MS {
                    Resolution::Raw
                } else if span <= 168 * HOUR_MS {
                    Resolution::Hour
                } else {
                    Resolution::Day
                }
            }
        };
        if resolution == Resolution::Raw && span > MAX_RAW_HOURS * HOUR_MS {
            Resolution::Hour
        } else {
            resolution
        }
    }

    /// Reads `ranges` of the ring in calls of at most `MAX_RING_READ_BYTES`, handing each call's
    /// bytes to `each` with the index of its first range, so that only one call's bytes are alive.
    /// `false` when there is no ring or a read failed (the caller then answers from RAM): never an
    /// error to the person asking.
    fn read_each(&self, ranges: &[(u64, u32)], mut each: impl FnMut(usize, &[u8])) -> bool {
        let Some(storage) = self.storage.as_ref() else {
            return false;
        };
        let mut start = 0;
        while start < ranges.len() {
            let mut bytes = 0usize;
            let mut end = start;
            while end < ranges.len()
                && (end == start || bytes + ranges[end].1 as usize <= MAX_RING_READ_BYTES)
            {
                bytes += ranges[end].1 as usize;
                end += 1;
            }
            match storage.ring_read(HISTORY_RING_FILE, &ranges[start..end]) {
                Ok(Some(got)) if got.len() == bytes => each(start, &got),
                Ok(_) => return false,
                Err(reason) => {
                    log::debug!("history: read failed: {reason}");
                    return false;
                }
            }
            start = end;
        }
        true
    }

    /// Calls `each` with the five-minute means of every hour of `first..=last` that exists, oldest
    /// first: the hours of the last 7 days and at or after the series' start; RAM's hours as they
    /// are, the others read from the file (an hour whose header is not the file's or not the
    /// hour's, or whose cell does not read, has none).
    fn for_each_hour(&self, first: u32, last: u32, mut each: impl FnMut(u32, &Means)) {
        let Some(place) = self.place else {
            return;
        };
        let current = hour_of(self.now);
        let first = first
            .max(self.since)
            .max(current.saturating_sub(HOURS_KEPT - 1));
        let last = last.min(current);
        if first > last {
            return;
        }
        let mut start = first;
        let mut broken = false;
        while start <= last {
            let end = last.min(start + HOURS_PER_CALL as u32 - 1);
            let from_file: Vec<u32> = (start..=end)
                .filter(|h| !self.ram.iter().any(|(r, _)| r == h))
                .collect();
            let ranges: Vec<(u64, u32)> = from_file
                .iter()
                .flat_map(|h| {
                    [
                        (hour_offset(*h), HOUR_HEADER as u32),
                        (hour_cell_offset(*h, place), HOUR_CELL as u32),
                    ]
                })
                .collect();
            let mut read: Vec<(u32, Means)> = Vec::new();
            if !broken && !ranges.is_empty() {
                let ok = self.read_each(&ranges, |first_range, bytes| {
                    for (i, chunk) in bytes.chunks_exact(HOUR_HEADER + HOUR_CELL).enumerate() {
                        let hour = from_file[first_range / 2 + i];
                        let (header, cell) = chunk.split_at(HOUR_HEADER);
                        if decode_hour_header(header, self.file_id) == Some(hour)
                            && let Some(means) = decode_hour_cell(cell, hour, place)
                        {
                            read.push((hour, means));
                        }
                    }
                });
                broken = !ok;
            }
            for hour in start..=end {
                if let Some((_, means)) = self.ram.iter().find(|(r, _)| *r == hour) {
                    each(hour, means);
                } else if let Some((_, means)) = read.iter().find(|(r, _)| *r == hour) {
                    each(hour, means);
                }
            }
            start = end + 1;
        }
    }

    /// The minimum, mean and maximum of `day` from its hours (the last week, today).
    fn day_from_hours(&self, day: u32) -> Option<[f32; 3]> {
        let first = day * 24;
        let (mut min, mut max, mut sum, mut count) =
            (f32::INFINITY, f32::NEG_INFINITY, 0.0f64, 0u32);
        self.for_each_hour(first, first + 23, |_, means| {
            for mean in means.iter().filter(|m| m.is_finite()) {
                min = min.min(*mean);
                max = max.max(*mean);
                sum += f64::from(*mean);
                count += 1;
            }
        });
        (count > 0).then(|| [min, (sum / f64::from(count)) as f32, max])
    }

    /// The day cells of `days` (ascending, all before today) as the file holds them: for each
    /// group the copy of the higher sequence, and where its cell does not read the other copy's.
    fn day_cells(&self, days: &[u32]) -> Vec<Option<[f32; 3]>> {
        let mut out = vec![None; days.len()];
        let (Some(place), true) = (self.place, !days.is_empty()) else {
            return out;
        };
        let mut groups: Vec<u32> = days.iter().map(|d| group_of(*d)).collect();
        groups.dedup();
        let ranges: Vec<(u64, u32)> = groups
            .iter()
            .flat_map(|g| {
                let day = g * super::ring::DAYS_PER_SECTOR;
                [
                    (day_offset(day, 0), DAY_HEADER_READ as u32),
                    (day_offset(day, 1), DAY_HEADER_READ as u32),
                ]
            })
            .collect();
        // For each group, its valid copies, the higher sequence first.
        let mut copies: Vec<Vec<usize>> = vec![Vec::new(); groups.len()];
        let mut sequences: Vec<[Option<u32>; 2]> = vec![[None; 2]; groups.len()];
        let ok = self.read_each(&ranges, |first, bytes| {
            for (i, header) in bytes.chunks_exact(DAY_HEADER_READ).enumerate() {
                let range = first + i;
                let group = groups[range / 2];
                sequences[range / 2][range % 2] = decode_day_header(header, self.file_id, group);
            }
        });
        if !ok {
            return out;
        }
        for (list, seq) in copies.iter_mut().zip(&sequences) {
            let mut valid: Vec<(u32, usize)> = (0..2)
                .filter_map(|copy| seq[copy].map(|s| (s, copy)))
                .collect();
            valid.sort_by(|a, b| a.0.wrapping_sub(b.0).cmp(&b.0.wrapping_sub(a.0)));
            *list = valid.into_iter().map(|(_, c)| c).collect();
        }
        // Rank 0 is each group's best copy, rank 1 the other; the second pass reads only the
        // cells the first did not find.
        for rank in 0..2 {
            let mut asked: Vec<usize> = Vec::new();
            let mut cell_ranges: Vec<(u64, u32)> = Vec::new();
            for (i, day) in days.iter().enumerate() {
                if out[i].is_some() {
                    continue;
                }
                let group = groups.binary_search(&group_of(*day)).unwrap_or(0);
                if let Some(copy) = copies[group].get(rank) {
                    cell_ranges.push((day_cell_offset(*day, *copy, place), DAY_CELL as u32));
                    asked.push(i);
                }
            }
            self.read_each(&cell_ranges, |first, bytes| {
                for (n, cell) in bytes.chunks_exact(DAY_CELL).enumerate() {
                    let i = asked[first + n];
                    out[i] = decode_day_cell(cell, days[i], place);
                }
            });
        }
        out
    }

    /// The points between `from` and `to` (milliseconds) at `resolution`, compact: the reads are
    /// all done here.
    fn items(&self, from: u64, to: u64, resolution: Resolution) -> Items {
        if self.place.is_none() || from > to {
            return Items::Aggregates(Vec::new(), 0);
        }
        match resolution {
            Resolution::Raw => {
                let mut hours = Vec::new();
                self.for_each_hour(hour_of(from), hour_of(to), |hour, means| {
                    hours.push((hour, *means));
                });
                Items::Raw(RawPoints::new(hours, from, to, self.now))
            }
            Resolution::Hour => {
                let mut list = Vec::new();
                self.for_each_hour(hour_of(from), hour_of(to), |hour, means| {
                    let time = hour_start(hour);
                    if time + HOUR_MS <= from || time > to || time > self.now {
                        return;
                    }
                    if let Some(stats) = mean_of(means.iter().copied()) {
                        list.push((time, [stats[0], stats[1], stats[2]]));
                    }
                });
                Items::Aggregates(list, 0)
            }
            Resolution::Day => Items::Aggregates(self.day_items(from, to), 0),
        }
    }

    fn day_items(&self, from: u64, to: u64) -> Vec<(u64, [f32; 3])> {
        let today = day_of(self.now);
        let first = day_of(from)
            .max(today.saturating_sub(DAYS_KEPT - 1))
            .max(self.since / 24);
        let last = day_of(to).min(today);
        let mut list = Vec::new();
        if first > last {
            return list;
        }
        let past: Vec<u32> = (first..=last).filter(|d| *d < today).collect();
        let cells = self.day_cells(&past);
        for (day, cell) in past.iter().zip(cells) {
            let stats = cell.or_else(|| {
                (*day + RECENT_DAYS >= today)
                    .then(|| self.day_from_hours(*day))
                    .flatten()
            });
            if let Some(stats) = stats {
                list.push((day_start(*day), stats));
            }
        }
        if last == today
            && let Some(stats) = self.day_from_hours(today)
        {
            list.push((day_start(today), stats));
        }
        list
    }

    /// Sowel's 24-hour sparkline: the means of the last 48 half hours (of the five-minute means),
    /// the oldest first, a half hour with no reading skipped.
    pub fn sparkline(&self) -> Vec<f64> {
        let current = self.now / HALF_HOUR_MS;
        let first = current.saturating_sub(47);
        let mut values = Vec::new();
        self.for_each_hour(
            hour_of(first * HALF_HOUR_MS),
            hour_of(self.now),
            |hour, means| {
                // The half hours of this hour that fall in the window.
                for half in 0..2u64 {
                    let start = hour_start(hour) + half * HALF_HOUR_MS;
                    if start / HALF_HOUR_MS < first || start / HALF_HOUR_MS > current {
                        continue;
                    }
                    let slot = (half as usize) * SLOTS_PER_HOUR / 2;
                    let part = means[slot..slot + SLOTS_PER_HOUR / 2].iter().copied();
                    if let Some(stats) = mean_of(part) {
                        values.push(round(stats[1]));
                    }
                }
            },
        );
        values
    }
}

fn aggregate(time: u64, stats: [f32; 3]) -> Point {
    Point {
        time,
        value: round(stats[1]),
        min: Some(round_f64(f64::from(stats[0]))),
        max: Some(round_f64(f64::from(stats[2]))),
    }
}
