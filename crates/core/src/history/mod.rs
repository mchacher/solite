//! A year of history (spec 116, decision D145): the numeric data of the equipments, kept as one mean
//! per five minutes for 7 days and one minimum, mean and maximum per UTC day for 371 days, in the
//! ring file `history.ring` of the data partition, for at most `MAX_SERIES` series. Sowel keeps its
//! history in InfluxDB (`src/history/*`, `src/shared/history-defaults.ts`); the box serves the
//! subset of its read routes that fits (`api/history.rs`).
//!
//! What lives in RAM, inside the home, in one allocation: the places (a hash, a short check, the
//! hour the series started and the 12 five-minute means of the hour in progress, 64 bytes each,
//! about 2 KB for 32), and while the saver has not written it, the hour just ended (the closed
//! hour, 1.5 KB). The names of the series live in the ring's directory on the flash. Nothing here
//! does I/O: the saver (`engine/history_saver.rs`) takes an hour with the home's lock and writes
//! it with the lock released; a route copies what it needs into a [`HistoryTicket`] and reads the
//! file with the lock released (`query.rs`). The file's layout is `ring.rs`.

pub mod query;
pub mod ring;

use std::sync::atomic::{AtomicU32, Ordering};

pub use query::{Ask, HistoryTicket, Plan, Point};
pub use ring::{HourCells, MAX_SERIES, Means};

use crate::devices::Id;
use crate::equipments::Alias;
use ring::{Directory, SLOTS_PER_HOUR, hour_of, hour_start};

/// Series kept: one per (equipment, alias). Past it a new series is not recorded (a series whose
/// binding is gone is freed first). The worst case of the engine counts all of them (D145).
pub const MAX_HISTORY_SERIES: usize = MAX_SERIES;
/// The longest answer, in points (a 48-hour `raw` is 576).
pub const MAX_ANSWER_POINTS: usize = 600;
/// A `raw` range longer than this is answered as `1h`.
pub const MAX_RAW_HOURS: u64 = 48;

const FIVE_MIN_MS: u64 = 300_000;
const HOUR_MS: u64 = 3_600_000;

/// A test hook: the 64-bit hash is ANDed with this, so a test can force two series to collide.
/// Only a test binary of its own sets it; all ones everywhere else.
static HASH_MASK_HIGH: AtomicU32 = AtomicU32::new(u32::MAX);
static HASH_MASK_LOW: AtomicU32 = AtomicU32::new(u32::MAX);

/// Forces the series' hash to `hash & mask` (a hash collision on demand); `u64::MAX` restores it.
/// For the test that checks a collision never records both series.
#[doc(hidden)]
pub fn set_hash_mask_for_tests(mask: u64) {
    // Two 32-bit halves: the ESP32 has no 64-bit atomics.
    HASH_MASK_HIGH.store((mask >> 32) as u32, Ordering::SeqCst);
    HASH_MASK_LOW.store(mask as u32, Ordering::SeqCst);
}

/// The 64-bit FNV-1a of an equipment id's 16 bytes and the alias, and a 16-bit check (the low bits
/// of an independent CRC-32 of the same bytes), which a collision of the hash would have to meet
/// too.
pub fn hash_series(equipment: &Id, alias: &str) -> (u64, u16) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut crc = crc32fast::Hasher::new();
    for byte in equipment.as_bytes().iter().chain(alias.as_bytes()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    crc.update(equipment.as_bytes());
    crc.update(alias.as_bytes());
    (
        hash & ((u64::from(HASH_MASK_HIGH.load(Ordering::SeqCst)) << 32)
            | u64::from(HASH_MASK_LOW.load(Ordering::SeqCst))),
        crc.finalize() as u16,
    )
}

/// Sowel's `CATEGORY_DEFAULTS_ON` (`src/shared/history-defaults.ts`), less `energy` (the Wh delta,
/// the Energy row's).
const CATEGORY_DEFAULTS_ON: &[&str] = &[
    "temperature",
    "temperature_outdoor",
    "temperature_device",
    "temperature_water",
    "temperature_soil",
    "temperature_other",
    "humidity",
    "humidity_outdoor",
    "humidity_soil",
    "humidity_other",
    "pressure",
    "luminosity",
    "power",
    "rain",
    "wind",
    "co2",
    "voc",
    "noise",
    "voltage",
    "current",
    "shutter_position",
    "battery",
    "motion",
    "on_off_state",
    "pilot_wire_mode",
    "contact_door",
    "contact_window",
];
/// Sowel's `ALIAS_DEFAULTS_ON`.
const ALIAS_DEFAULTS_ON: &[&str] = &["setpoint", "power"];
/// Sowel's `ALIAS_DEFAULTS_OFF`.
const ALIAS_DEFAULTS_OFF: &[&str] = &[
    "demand_30min",
    "energy_forward",
    "energy_reverse",
    "sum_rain_1",
    "sum_rain_24",
    "rain_today",
    "wind_angle",
    "gust_strength",
    "gust_angle",
];

/// Whether a numeric data bound under `alias`, of `category`, is recorded: Sowel's default rule
/// (`resolveHistorize` with no override), less the category `energy` and the alias `energy_total`
/// (the Energy row's).
pub fn recorded(alias: &str, category: &str) -> bool {
    if category == "energy" || alias == "energy_total" || ALIAS_DEFAULTS_OFF.contains(&alias) {
        return false;
    }
    // Sowel's forecast bindings (`j0_...`): not historized.
    if let Some(rest) = alias.strip_prefix('j')
        && rest.starts_with(|c: char| c.is_ascii_digit())
        && rest
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .starts_with('_')
    {
        return false;
    }
    ALIAS_DEFAULTS_ON.contains(&alias) || CATEGORY_DEFAULTS_ON.contains(&category)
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

/// What a query asks for, Sowel's `aggregation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aggregation {
    Raw,
    Hour,
    Day,
    Auto,
}

/// A series' place: who it is (the hash and check of its equipment and alias), when it started,
/// and the 12 five-minute means of the hour in progress (the one being filled is a running mean
/// of `count` readings). 64 bytes.
#[derive(Debug, Clone, Copy)]
struct Place {
    hash: u64,
    since: u32,
    count: u16,
    check: u16,
    means: Means,
}

const NO_MEANS: Means = [f32::NAN; SLOTS_PER_HOUR];

impl Place {
    const EMPTY: Place = Place {
        hash: 0,
        since: 0,
        count: 0,
        check: 0,
        means: NO_MEANS,
    };
}

/// What a lookup of a series among the places found.
enum Found {
    Place(usize),
    /// A place with the same hash and another check: the series that took it keeps it.
    Collision,
    Missing,
}

/// A change to the directory the saver writes: the place's entry, or `None` to clear it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirChange {
    pub place: usize,
    pub entry: Option<ring::Entry>,
}

/// An hour (or two) and the directory's changes, taken from the home for the saver to write.
#[derive(Debug)]
pub struct Taken {
    /// The history's generation when taken: a factory reset since drops what the saver holds.
    pub generation: u32,
    /// The ring's file id when taken (0: no ring yet, to be made).
    pub file_id: u32,
    /// The hour that ended, written as it is (the days are closed apart, by the saver's catch-up).
    pub ended: Option<(u32, Box<HourCells>)>,
    /// The hour in progress, written as it is (a stop, a flush), never an end.
    pub partial: Option<(u32, Box<HourCells>)>,
    /// The directory's changes since it was written.
    pub changes: Vec<DirChange>,
    added: u32,
    freed: u32,
}

/// The history in the home.
#[derive(Debug)]
pub struct History {
    places: Option<Box<[Place; MAX_SERIES]>>,
    /// Bits of the places in use.
    used: u32,
    /// Bits of the places taken (or reused) since the directory was written.
    added: u32,
    /// Bits of the places in the directory that were freed since it was written.
    freed: u32,
    /// The hour in progress and the five-minute slot in it; `None` until a reading starts one.
    hour: Option<u32>,
    slot: u8,
    /// The time of the last reading taken, to tell a small step back from a big one.
    seen: u64,
    /// The hour that ended, waiting for the saver.
    closed: Option<Box<(u32, HourCells)>>,
    /// Every place is taken and none can be freed: the check is spared until something is removed.
    full: bool,
    full_warned: bool,
    /// Nothing is recorded before: the directory read, the clock set, the hour in progress loaded.
    ready: bool,
    /// The ring's file id; 0: no ring.
    file_id: u32,
    /// Raised by the factory reset.
    generation: u32,
}

impl Default for History {
    fn default() -> History {
        History::new()
    }
}

impl History {
    pub fn new() -> History {
        History {
            places: None,
            used: 0,
            added: 0,
            freed: 0,
            hour: None,
            slot: 0,
            seen: 0,
            closed: None,
            full: false,
            full_warned: false,
            ready: false,
            file_id: 0,
            generation: 0,
        }
    }

    /// Places in use.
    pub fn len(&self) -> usize {
        self.used.count_ones() as usize
    }

    pub fn is_empty(&self) -> bool {
        self.used == 0
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn file_id(&self) -> u32 {
        self.file_id
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// The hour in progress, if any.
    pub fn hour(&self) -> Option<u32> {
        self.hour
    }

    fn places(&self) -> &[Place; MAX_SERIES] {
        static EMPTY: [Place; MAX_SERIES] = [Place::EMPTY; MAX_SERIES];
        self.places.as_deref().unwrap_or(&EMPTY)
    }

    fn places_mut(&mut self) -> &mut [Place; MAX_SERIES] {
        self.places
            .get_or_insert_with(|| Box::new([Place::EMPTY; MAX_SERIES]))
    }

    fn is_used(&self, index: usize) -> bool {
        self.used & (1 << index) != 0
    }

    fn locate(&self, hash: u64, check: u16) -> Found {
        let places = self.places();
        for (index, place) in places.iter().enumerate() {
            if self.is_used(index) && place.hash == hash {
                return if place.check == check {
                    Found::Place(index)
                } else {
                    Found::Collision
                };
            }
        }
        Found::Missing
    }

    /// The place of a series, if it has one.
    pub fn place_of(&self, equipment: &Id, alias: &str) -> Option<usize> {
        let (hash, check) = hash_series(equipment, alias);
        match self.locate(hash, check) {
            Found::Place(index) => Some(index),
            _ => None,
        }
    }

    /// The hour a place's series started.
    pub fn since_of(&self, place: usize) -> u32 {
        self.places()[place].since
    }

    /// Something was removed (an equipment, a binding): a "full" store looks for a place to free
    /// again.
    pub fn removal_seen(&mut self) {
        self.full = false;
    }

    // ------------------------------------------------------------------ recording

    /// Records a reading at `now` (milliseconds) of the series (`equipment`, `alias`). Nothing
    /// before the history is ready, or for a value that is not finite. When every place is taken,
    /// the places whose binding `alive` (asked with a place's hash and check) no longer finds are
    /// freed; if none is, the new series is not recorded.
    pub fn record(
        &mut self,
        equipment: &Id,
        alias: &Alias,
        value: f64,
        now: u64,
        alive: &dyn Fn(u64, u16) -> bool,
    ) {
        // Finite as an `f32` too: a reading over 3.4e38 would be stored as infinity.
        if !self.ready || !(value as f32).is_finite() {
            return;
        }
        if alias.len() > ring::MAX_STORED_ALIAS_BYTES {
            log::debug!("history: alias of {} bytes not recorded", alias.len());
            return;
        }
        let (hash, check) = hash_series(equipment, alias);
        let index = match self.locate(hash, check) {
            Found::Place(index) => index,
            Found::Collision => {
                log::warn!(
                    "history: {equipment}/{} has the hash of another series, not recorded",
                    &**alias
                );
                return;
            }
            Found::Missing => {
                if self.full {
                    log::debug!(
                        "history: 32 series taken, {equipment}/{} not recorded",
                        &**alias
                    );
                    return;
                }
                let Some(index) = self.take_place(alive) else {
                    self.full = true;
                    if !self.full_warned {
                        self.full_warned = true;
                        log::warn!(
                            "history: {MAX_SERIES} series taken, {equipment}/{} not recorded",
                            &**alias
                        );
                    } else {
                        log::debug!(
                            "history: {MAX_SERIES} series taken, {equipment}/{} not recorded",
                            &**alias
                        );
                    }
                    return;
                };
                if !self.advance(now) {
                    return;
                }
                let since = self.hour.unwrap_or_else(|| hour_of(now));
                self.places_mut()[index] = Place {
                    hash,
                    since,
                    count: 0,
                    check,
                    means: NO_MEANS,
                };
                self.used |= 1 << index;
                self.added |= 1 << index;
                index
            }
        };
        if !self.advance(now) {
            return;
        }
        let slot = usize::from(self.slot);
        let place = &mut self.places_mut()[index];
        if place.means[slot].is_nan() || place.count == 0 {
            place.means[slot] = value as f32;
            place.count = 1;
        } else {
            place.count = place.count.saturating_add(1);
            // In `f64`: the step of two far apart readings does not overflow an `f32`.
            let mean = f64::from(place.means[slot]);
            place.means[slot] = (mean + (value - mean) / f64::from(place.count)) as f32;
        }
    }

    /// A free place, freeing the series whose binding is gone when none is free.
    fn take_place(&mut self, alive: &dyn Fn(u64, u16) -> bool) -> Option<usize> {
        let free = |used: u32| (0..MAX_SERIES).find(|i| used & (1 << i) == 0);
        if let Some(index) = free(self.used) {
            return Some(index);
        }
        for index in 0..MAX_SERIES {
            let place = self.places()[index];
            if !alive(place.hash, place.check) {
                self.release(index);
            }
        }
        free(self.used)
    }

    /// Frees a place; its directory entry is cleared at the next write, unless it is reused.
    fn release(&mut self, index: usize) {
        let bit = 1 << index;
        self.used &= !bit;
        if self.added & bit == 0 {
            self.freed |= bit;
        }
        self.added &= !bit;
        self.places_mut()[index] = Place::EMPTY;
    }

    /// Moves the hour in progress to `now`'s: the hour that ended becomes the closed hour; a clock
    /// that went back a little drops the reading (false), over an hour it restarts the hour.
    fn advance(&mut self, now: u64) -> bool {
        let new_hour = hour_of(now);
        let new_slot = ((now % HOUR_MS) / FIVE_MIN_MS) as u8;
        match self.hour {
            None => self.start_hour(new_hour, new_slot),
            Some(hour) if new_hour == hour => {
                if new_slot < self.slot {
                    return false;
                }
                if new_slot > self.slot {
                    self.slot = new_slot;
                    for place in self.places_mut().iter_mut() {
                        place.count = 0;
                    }
                }
            }
            Some(hour) if new_hour > hour => {
                if self.has_data() {
                    let cells = self.cells();
                    if let Some(lost) = self.closed.replace(Box::new((hour, cells))) {
                        log::warn!(
                            "history: hour {} lost: not written before the next hour ended",
                            lost.0
                        );
                    }
                }
                self.start_hour(new_hour, new_slot);
            }
            Some(_) => {
                if now + HOUR_MS > self.seen {
                    return false;
                }
                // A wrong time corrected: the hour in progress is of a time that did not happen.
                self.start_hour(new_hour, new_slot);
                for index in 0..MAX_SERIES {
                    if self.is_used(index) {
                        let place = &mut self.places_mut()[index];
                        place.since = place.since.min(new_hour);
                    }
                }
            }
        }
        self.seen = now;
        true
    }

    fn start_hour(&mut self, hour: u32, slot: u8) {
        self.hour = Some(hour);
        self.slot = slot;
        for place in self.places_mut().iter_mut() {
            place.means = NO_MEANS;
            place.count = 0;
        }
    }

    /// True when a place holds a mean in the hour in progress.
    fn has_data(&self) -> bool {
        self.places()
            .iter()
            .enumerate()
            .any(|(i, p)| self.is_used(i) && p.means.iter().any(|m| !m.is_nan()))
    }

    /// The cells of the hour in progress.
    fn cells(&self) -> HourCells {
        let mut cells = [NO_MEANS; MAX_SERIES];
        for (index, place) in self.places().iter().enumerate() {
            if self.is_used(index) {
                cells[index] = place.means;
            }
        }
        cells
    }

    // ------------------------------------------------------------------ the file's life

    /// The directory read at the start (`None`: no ring, or neither copy valid): the places named
    /// there come back with their hash and `since`, and the ring's file id is the directory's.
    /// A place whose hash an earlier one has is left out.
    pub fn set_directory(&mut self, directory: Option<&Directory>) {
        self.used = 0;
        self.added = 0;
        self.freed = 0;
        self.places_mut().fill(Place::EMPTY);
        let Some(directory) = directory else {
            self.file_id = 0;
            return;
        };
        self.file_id = directory.file_id;
        for (index, entry) in directory.entries.iter().enumerate().take(MAX_SERIES) {
            let Some(entry) = entry else { continue };
            let (hash, check) = hash_series(&entry.id, &entry.alias);
            if self.locate(hash, check).is_found() {
                continue;
            }
            self.places_mut()[index] = Place {
                hash,
                since: entry.since,
                count: 0,
                check,
                means: NO_MEANS,
            };
            self.used |= 1 << index;
        }
    }

    /// The history is ready: the hour in progress loaded back (`loaded`: the cells of the hour
    /// `now` is in, as the file holds them), the clock set. A place the file has no cell for
    /// starts empty.
    pub fn set_ready(&mut self, now: u64, loaded: Option<&[Option<Means>; MAX_SERIES]>) {
        let hour = hour_of(now);
        let slot = ((now % HOUR_MS) / FIVE_MIN_MS) as u8;
        // A `since` in the future (the clock went back after the directory was written) is the
        // current hour: the series' data is not hidden until the clock passes it.
        for index in 0..MAX_SERIES {
            if self.is_used(index) {
                let place = &mut self.places_mut()[index];
                place.since = place.since.min(hour);
            }
        }
        if let Some(loaded) = loaded {
            self.start_hour(hour, slot);
            let slot = usize::from(slot);
            for (index, kept) in loaded.iter().enumerate() {
                if !self.is_used(index) {
                    continue;
                }
                if let Some(means) = *kept {
                    let place = &mut self.places_mut()[index];
                    if place.since <= hour {
                        place.means = means;
                        place.count = u16::from(!means[slot].is_nan());
                    }
                }
            }
            self.seen = now;
        }
        self.ready = true;
    }

    /// The ring has this file id from now on (it was just made, or its directory was read).
    pub fn adopt_file(&mut self, file_id: u32) {
        self.file_id = file_id;
    }

    /// The factory reset: the places emptied, the hours held dropped, the file forgotten, and the
    /// generation raised so that an hour the saver took before is not written.
    pub fn reset(&mut self) {
        self.places = None;
        self.used = 0;
        self.added = 0;
        self.freed = 0;
        self.hour = None;
        self.closed = None;
        self.full = false;
        self.full_warned = false;
        self.file_id = 0;
        self.generation = self.generation.wrapping_add(1);
    }

    /// The ring turned out unusable (no valid directory where one was read): started again, with
    /// the places emptied and the file forgotten, as a reset does.
    pub fn restart_ring(&mut self) {
        self.reset();
    }

    /// True when there is an hour to take: one ended, the closed hour, or (`forced`) one in
    /// progress.
    pub fn due(&self, now: u64, forced: bool) -> bool {
        if !self.ready {
            return false;
        }
        let ended = self.closed.is_some()
            || (self.hour.is_some_and(|h| h < hour_of(now)) && self.has_data());
        ended
            || (forced && (self.hour.is_some() && self.has_data() || self.added | self.freed != 0))
    }

    /// Takes the hour that ended (the closed hour, or the hour in progress when `now` is past it),
    /// and, when `forced`, the hour in progress as it is; with the directory's changes. `resolve`
    /// finds the name of a place added since the directory was written, by its hash and check,
    /// among the bindings; a place it does not find is freed.
    pub fn take(
        &mut self,
        now: u64,
        forced: bool,
        resolve: &dyn Fn(u64, u16) -> Option<(Id, String)>,
    ) -> Option<Taken> {
        if !self.ready {
            return None;
        }
        let new_hour = hour_of(now);
        let mut ended = self.closed.take().map(|c| (c.0, Box::new(c.1)));
        if ended.is_none()
            && let Some(hour) = self.hour
            && hour < new_hour
            && self.has_data()
        {
            ended = Some((hour, Box::new(self.cells())));
            self.start_hour(new_hour, ((now % HOUR_MS) / FIVE_MIN_MS) as u8);
            self.hour = None;
        }
        let partial = match self.hour {
            Some(hour) if forced && self.has_data() => Some((hour, Box::new(self.cells()))),
            _ => None,
        };
        if ended.is_none() && partial.is_none() && !forced {
            return None;
        }
        // The directory's changes: the names of the places added are found by their hash.
        let mut changes = Vec::new();
        let (added, freed) = (self.added, self.freed);
        for index in 0..MAX_SERIES {
            let bit = 1 << index;
            if added & bit != 0 && self.is_used(index) {
                let place = self.places()[index];
                match resolve(place.hash, place.check) {
                    Some((id, alias)) => changes.push(DirChange {
                        place: index,
                        entry: Some(ring::Entry {
                            id,
                            alias,
                            since: place.since,
                        }),
                    }),
                    None => {
                        // Its binding is gone: the place is freed, nothing was ever written for it.
                        self.release(index);
                        self.freed &= !bit;
                        changes.push(DirChange {
                            place: index,
                            entry: None,
                        });
                    }
                }
            } else if freed & bit != 0 || added & bit != 0 {
                changes.push(DirChange {
                    place: index,
                    entry: None,
                });
            }
        }
        self.added = 0;
        self.freed = 0;
        if ended.is_none() && partial.is_none() && changes.is_empty() {
            return None;
        }
        Some(Taken {
            generation: self.generation,
            file_id: self.file_id,
            ended,
            partial,
            changes,
            added,
            freed,
        })
    }

    /// What the saver took but could not write is given back: the hour that ended waits again as
    /// the closed hour (lost, logged, when a newer one already took its place) and the directory's
    /// changes are due again. Nothing, when a reset happened since.
    pub fn give_back(&mut self, taken: Taken, reason: &str) {
        if taken.generation != self.generation {
            return;
        }
        if let Some((hour, cells)) = taken.ended {
            if self.closed.is_none() {
                self.closed = Some(Box::new((hour, *cells)));
            } else {
                log::warn!("history: hour {hour} lost: {reason}");
            }
        }
        self.added |= taken.added & self.used;
        self.freed |= taken.freed;
        for change in taken.changes.iter().filter(|c| c.entry.is_none()) {
            if !self.is_used(change.place) {
                self.freed |= 1 << change.place;
            }
        }
    }

    // ------------------------------------------------------------------ queries

    /// The five-minute means of a place for the hours held in RAM: the closed hour and the hour in
    /// progress, oldest first.
    pub fn ram_hours(&self, place: usize) -> Vec<(u32, Means)> {
        let mut hours = Vec::with_capacity(2);
        if let Some(closed) = &self.closed {
            hours.push((closed.0, closed.1[place]));
        }
        if let Some(hour) = self.hour {
            hours.push((hour, self.places()[place].means));
        }
        hours
    }

    /// The hour each place started, `None` for a free place.
    pub fn sinces(&self) -> [Option<u32>; MAX_SERIES] {
        let mut since = [None; MAX_SERIES];
        for (index, slot) in since.iter_mut().enumerate() {
            if self.is_used(index) {
                *slot = Some(self.places()[index].since);
            }
        }
        since
    }

    /// The start of the hour in progress, in milliseconds.
    pub fn hour_start_ms(&self) -> Option<u64> {
        self.hour.map(hour_start)
    }
}

impl Found {
    fn is_found(&self) -> bool {
        !matches!(self, Found::Missing)
    }
}

/// A mean as a number of the answer: three decimals, so a reading of 21.4 stays 21.4 after the
/// `f32`.
pub(crate) fn round(value: f32) -> f64 {
    round_f64(f64::from(value))
}

pub(crate) fn round_f64(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}
