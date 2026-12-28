//! The saver's history block (spec 116, D145): at its first tick the directory of `history.ring`
//! is read, then, the clock set, the hour in progress is loaded back and the history is ready;
//! once an hour (at the first tick after it ends) the hour that ended is taken from the home with
//! its lock, the lock is let go, and the directory (when places came or went) and the hour's
//! sector are written in one `ring_write`. The days are closed apart, on a quiet tick (no hour
//! waiting, no write failed): every day before today, back to `CLOSE_DAYS_BACK`, that is not
//! closed yet (the last closed day is kept in RAM, started by the first pass after the file is
//! known, which is the catch-up of a box that was off at midnight) has its 24 hour records read
//! back, one at a time, a minimum, mean and maximum per place written to the day sector's other
//! copy; a day with no hour record needs none. A failing close has its own retry time and never
//! holds the hour writes. A stop or a flush writes the hour that ended and the hour in progress
//! as they are. A write that fails is given back to the home and tried again after `RETRY_MS`; a
//! failure at a stop is logged, never the stop's error. The file is never made again for an I/O
//! error: it is made when it is missing (or of the wrong size, removed first), a making that fails
//! is tried again after a day at the earliest.
//!
//! Bounds: the saver holds at most one taken hour and the hour in progress (3 KB) and the sectors
//! of one write (the directory, the hour that ended, the hour in progress: up to 12 KiB, dropped
//! before a day closes); a day closes with its two sector copies (8 KiB), the sector it writes
//! (4 KiB) and one hour record (1.7 KB) alive, never together with the slot files' 8 KiB (it
//! writes one file at a time). The worst-case test measures the pass with every client alive.

use std::sync::Mutex;
use std::time::Instant;

use super::saver::RETRY_MS;
use super::storage::{HISTORY_RING_FILE, RING_MISSING, Storage};
use crate::devices::lock;
use crate::history::Taken;
use crate::history::ring::{
    DAY_CELL, DayStats, Directory, FILE_BYTES, HOUR_HEADER, HOUR_USED, MAX_SERIES, SECTOR,
    day_cell_offset, day_offset, day_start, decode_day_cell, decode_directory, decode_hour,
    decode_hour_header, dir_offset, encode_directory, encode_hour, hour_of, hour_offset,
    merge_day_sector, pick_directory,
};
use crate::home::{CLOCK_SET_AFTER_MS, Home};

/// A making that failed is tried again after this, in milliseconds: a day.
const MAKE_RETRY_MS: u64 = 24 * 60 * 60 * 1000;
/// The partition keeps this much free beyond the ring's size when it is made.
const FREE_MARGIN_BYTES: u64 = 64 * 1024;
/// Days back (before today) a day is closed: the 7 days the hour records hold. The hours of day
/// `d` share their sectors with day `d + 7`'s, so a day 7 back may have its first hours
/// overwritten already: `day_missing` then leaves it alone (a record made of part of its hours
/// would be wrong, and it was closed when it ended, unless a close kept failing).
pub const CLOSE_DAYS_BACK: u32 = 7;

/// What the block needs from the saver: a way to show a failure, to feed the watchdog and to draw
/// a file id.
pub struct Context<'a> {
    pub sink: &'a mut dyn FnMut(&str),
    pub feed: &'a mut dyn FnMut(),
    pub random: &'a mut dyn FnMut(&mut [u8]) -> Result<(), String>,
}

/// The block's own state, in the saver.
#[derive(Debug, Default)]
pub struct HistoryWriter {
    /// The directory was read (`set_directory` called).
    directory_read: bool,
    /// Not before this time is a directory that could not be dealt with read again.
    directory_retry_at: u64,
    /// The ring file is known to exist.
    present: bool,
    /// Not before this time is a failed hour write tried again.
    retry_at: u64,
    /// Not before this time is a failed making tried again.
    make_retry_at: u64,
    /// Every day up to this one is closed or needs no record; `None` until a pass has run for the
    /// file (the catch-up of the days the box was off over).
    closed_through: Option<u32>,
    /// The (generation, file id) `closed_through` is about: a reset or a new file starts it again.
    closed_for: (u32, u32),
    /// Not before this time is a failed day close tried again (apart from the hour writes').
    day_retry_at: u64,
}

impl HistoryWriter {
    /// Runs the block; the number of `ring_write` calls made (each is a flash write) and whether
    /// one failed.
    pub(super) fn run(
        &mut self,
        store: &dyn Storage,
        home: &Mutex<Home>,
        now: u64,
        forced: bool,
        ctx: &mut Context<'_>,
    ) -> (usize, bool) {
        let mut writes = 0;
        if !self.directory_read
            && (now < self.directory_retry_at || !self.read_directory(store, home, now, ctx))
        {
            return (0, false);
        }
        if !lock(home).history_ready()
            && (now < CLOCK_SET_AFTER_MS || !self.load_hour(store, home, now))
        {
            return (0, false);
        }
        let mut failed = false;
        if (forced || now >= self.retry_at) && lock(home).history_due(now, forced) {
            let taken = lock(home).take_history(now, forced);
            if let Some(taken) = taken {
                match self.write_taken(store, home, now, taken, ctx) {
                    Ok(wrote) => writes += wrote,
                    Err(()) => failed = true,
                }
            }
        }
        // The days, on a quiet tick only: no hour written wrongly, none waiting (a day closed
        // before its last hour is written would miss it).
        if !failed && (forced || now >= self.retry_at) && !lock(home).history_due(now, false) {
            let (wrote, day_failed) = self.close_days(store, home, now, forced, ctx);
            writes += wrote;
            failed |= day_failed;
        }
        (writes, failed)
    }

    /// Reads the directory; false when the storage failed (tried again at the next tick).
    fn read_directory(
        &mut self,
        store: &dyn Storage,
        home: &Mutex<Home>,
        now: u64,
        ctx: &mut Context<'_>,
    ) -> bool {
        let size = match store.ring_size(HISTORY_RING_FILE) {
            Ok(size) => size,
            Err(reason) => {
                log::debug!("history: ring size unknown: {reason}");
                return false;
            }
        };
        match size {
            None => {}
            Some(size) if size != FILE_BYTES => {
                log::warn!("history: ring of {size} bytes, not {FILE_BYTES}: removed, made again");
                if let Err(reason) = store.remove(HISTORY_RING_FILE) {
                    // Tried again after `RETRY_MS`, not at every tick.
                    self.directory_retry_at = now + RETRY_MS;
                    (ctx.sink)(&format!("history: ring not removed: {reason}"));
                    return false;
                }
            }
            Some(_) => {
                let ranges = [
                    (dir_offset(0), SECTOR as u32),
                    (dir_offset(1), SECTOR as u32),
                ];
                match store.ring_read(HISTORY_RING_FILE, &ranges) {
                    Err(reason) => {
                        log::debug!("history: directory not read: {reason}");
                        return false;
                    }
                    Ok(None) => {}
                    Ok(Some(bytes)) => {
                        let picked = pick_directory(
                            decode_directory(&bytes[..SECTOR]),
                            decode_directory(&bytes[SECTOR..]),
                        );
                        self.present = true;
                        self.directory_read = true;
                        match picked {
                            Some((directory, _)) => {
                                log::info!(
                                    "history: {} series, ring {}",
                                    directory.entries.iter().flatten().count(),
                                    directory.file_id
                                );
                                lock(home).history_set_directory(Some(&directory));
                            }
                            None => {
                                log::warn!("history: no valid directory, the ring starts again");
                                lock(home).history_set_directory(None);
                            }
                        }
                        return true;
                    }
                }
            }
        }
        log::info!("history: no ring yet");
        self.present = false;
        self.directory_read = true;
        lock(home).history_set_directory(None);
        true
    }

    /// Loads the record of the hour `now` is in (if the file has one) and sets the history ready;
    /// false when the read failed (tried again at the next tick).
    fn load_hour(&mut self, store: &dyn Storage, home: &Mutex<Home>, now: u64) -> bool {
        let file_id = lock(home).history().file_id();
        let hour = hour_of(now);
        let mut loaded = None;
        if self.present && file_id != 0 {
            let range = [(hour_offset(hour), HOUR_USED as u32)];
            match store.ring_read(HISTORY_RING_FILE, &range) {
                Err(reason) => {
                    log::debug!("history: hour {hour} not read: {reason}");
                    return false;
                }
                Ok(None) => self.present = false,
                Ok(Some(bytes)) => loaded = decode_hour(&bytes, file_id, hour),
            }
        }
        lock(home).history_set_ready(now, loaded.as_ref());
        true
    }

    /// Closes the days before today that are not closed (back to `CLOSE_DAYS_BACK`): the first
    /// pass after the file is known is the catch-up of a box that was off at midnight, the
    /// following ones close yesterday at the first quiet tick of the day, whether or not a reading
    /// came in its last hour. Returns the writes made and whether a close failed (retried after
    /// `RETRY_MS`, apart from the hour writes).
    fn close_days(
        &mut self,
        store: &dyn Storage,
        home: &Mutex<Home>,
        now: u64,
        forced: bool,
        ctx: &mut Context<'_>,
    ) -> (usize, bool) {
        let (file_id, generation, since) = {
            let home = lock(home);
            (
                home.history().file_id(),
                home.history().generation(),
                home.history_sinces(),
            )
        };
        if !self.present || file_id == 0 {
            return (0, false);
        }
        if self.closed_for != (generation, file_id) {
            // A new file or a reset: what was closed is another file's.
            self.closed_for = (generation, file_id);
            self.closed_through = None;
        }
        let today = now_day(now);
        if self.closed_through.is_some_and(|day| day >= today) {
            // The clock went back after a wrong time ahead: start again from `oldest` (a day
            // already closed is found so by `day_missing`, read, not written).
            self.closed_through = None;
        }
        let oldest = today.saturating_sub(CLOSE_DAYS_BACK);
        let first = self.closed_through.map_or(oldest, |d| d + 1).max(oldest);
        if first >= today || (!forced && now < self.day_retry_at) {
            return (0, false);
        }
        let mut writes = 0;
        for day in first..today {
            (ctx.feed)();
            let closed = day_missing(store, day, file_id).and_then(|missing| {
                if missing {
                    close_day(store, day, file_id, &since, ctx)
                } else {
                    Ok(false)
                }
            });
            match closed {
                Ok(wrote) => {
                    writes += usize::from(wrote);
                    self.closed_through = Some(day);
                }
                Err(reason) => {
                    (ctx.sink)(&format!("history: day {day} not closed: {reason}"));
                    self.day_retry_at = now + RETRY_MS;
                    if reason == RING_MISSING {
                        log::warn!("history: the ring is missing, started again");
                        self.present = false;
                        lock(home).history_restart_ring(generation);
                    }
                    return (writes, true);
                }
            }
        }
        (writes, false)
    }

    /// Writes what was taken. `Ok`: the writes made; `Err`: logged, given back.
    fn write_taken(
        &mut self,
        store: &dyn Storage,
        home: &Mutex<Home>,
        now: u64,
        taken: Taken,
        ctx: &mut Context<'_>,
    ) -> Result<usize, ()> {
        let first = taken
            .ended
            .as_ref()
            .or(taken.partial.as_ref())
            .map_or(0, |h| h.0);
        let fail = |this: &mut Self, ctx: &mut Context<'_>, taken: Taken, reason: String| {
            (ctx.sink)(&format!("history: cannot write hour {first}: {reason}"));
            this.retry_at = now + RETRY_MS;
            lock(home).give_back_history(taken, "the write failed");
        };
        (ctx.feed)();
        if lock(home).history().generation() != taken.generation {
            // A factory reset came since the hour was taken: dropped, not written.
            return Ok(0);
        }
        let making = taken.file_id == 0;
        let (file_id, mut sectors, started) = if making {
            if now < self.make_retry_at {
                // A making that failed waits for its day; the hour stays in RAM.
                lock(home).give_back_history(taken, "the ring cannot be made");
                return Err(());
            }
            let Ok(file_id) = self.make_ready(store, now, ctx) else {
                lock(home).give_back_history(taken, "the ring cannot be made");
                return Err(());
            };
            let mut directory = Directory::empty(file_id, 1);
            apply(&mut directory, &taken);
            (
                file_id,
                vec![(dir_offset(0), encode_directory(&directory))],
                Some(Instant::now()),
            )
        } else {
            let mut sectors = Vec::new();
            if !taken.changes.is_empty() {
                match self.updated_directory(store, &taken) {
                    Ok(Some((copy, directory))) => {
                        sectors.push((dir_offset(copy), encode_directory(&directory)));
                    }
                    Ok(None) => {
                        // The ring is gone, or its directory is not the one in force: started
                        // again; this hour is dropped by the generation.
                        log::warn!("history: the ring is not usable, started again");
                        self.present = false;
                        lock(home).history_restart_ring(taken.generation);
                        return Err(());
                    }
                    Err(reason) => {
                        fail(self, ctx, taken, reason);
                        return Err(());
                    }
                }
            }
            (taken.file_id, sectors, None)
        };
        if let Some((hour, cells)) = &taken.ended {
            sectors.push((hour_offset(*hour), encode_hour(file_id, *hour, cells)));
        }
        if let Some((hour, cells)) = &taken.partial {
            sectors.push((hour_offset(*hour), encode_hour(file_id, *hour, cells)));
        }
        if sectors.is_empty() {
            return Ok(0);
        }
        if lock(home).history().generation() != taken.generation {
            // A reset came while the sectors were built: dropped, not written.
            return Ok(0);
        }
        let mut pieces: Vec<(u64, &[u8])> =
            sectors.iter().map(|(o, b)| (*o, b.as_slice())).collect();
        if making {
            // A file made by a seek keeps what its sectors held: an older ring's second directory
            // copy, newer by its sequence, would win. Both copies get the new directory, from the
            // same bytes (no buffer more); copy 1 goes right after copy 0, sectors in order.
            pieces.insert(1, (dir_offset(1), sectors[0].1.as_slice()));
        }
        let result = store.ring_write(HISTORY_RING_FILE, FILE_BYTES, &pieces, making);
        drop(pieces);
        match result {
            Ok(()) => {
                self.present = true;
                if making {
                    let took = started.map_or(0, |s| s.elapsed().as_millis());
                    log::info!("history: ring made in {took} ms");
                    if !lock(home).history_adopt_file(taken.generation, file_id) {
                        // A factory reset came while it was written: the next write removes this
                        // file and makes another.
                        return Ok(1);
                    }
                }
                Ok(1)
            }
            Err(reason) if reason == RING_MISSING && !making => {
                log::warn!("history: the ring is missing, started again");
                self.present = false;
                lock(home).history_restart_ring(taken.generation);
                Err(())
            }
            Err(reason) => {
                if making {
                    self.make_retry_at = now + MAKE_RETRY_MS;
                    (ctx.sink)(&format!("history: cannot make the ring: {reason}"));
                    lock(home).give_back_history(taken, "the ring cannot be made");
                } else {
                    fail(self, ctx, taken, reason);
                }
                Err(())
            }
        }
    }

    /// Before a making: no stale file in the way, room on the partition; a new file id.
    fn make_ready(
        &mut self,
        store: &dyn Storage,
        now: u64,
        ctx: &mut Context<'_>,
    ) -> Result<u32, ()> {
        let refuse = |this: &mut Self, ctx: &mut Context<'_>, reason: String| {
            this.make_retry_at = now + MAKE_RETRY_MS;
            (ctx.sink)(&format!("history: cannot make the ring: {reason}"));
        };
        if let Ok((used, Some(total))) = store.usage()
            && total.saturating_sub(used) < FILE_BYTES + FREE_MARGIN_BYTES
        {
            refuse(self, ctx, "the partition is full".to_string());
            return Err(());
        }
        match store.ring_size(HISTORY_RING_FILE) {
            Ok(Some(_)) => {
                // A file whose id is forgotten (a factory reset that could not remove it, a
                // directory that did not read): removed, made again.
                if let Err(reason) = store.remove(HISTORY_RING_FILE) {
                    refuse(self, ctx, format!("the old ring is not removed: {reason}"));
                    return Err(());
                }
            }
            Ok(None) => {}
            Err(reason) => {
                refuse(self, ctx, reason);
                return Err(());
            }
        }
        Ok(file_id(now, ctx))
    }

    /// The directory in force with the changes put, to be written to the other copy; `None` when
    /// the ring is missing or no valid copy is of this file.
    #[allow(clippy::type_complexity)]
    fn updated_directory(
        &self,
        store: &dyn Storage,
        taken: &Taken,
    ) -> Result<Option<(usize, Directory)>, String> {
        let ranges = [
            (dir_offset(0), SECTOR as u32),
            (dir_offset(1), SECTOR as u32),
        ];
        let Some(bytes) = store.ring_read(HISTORY_RING_FILE, &ranges)? else {
            return Ok(None);
        };
        let picked = pick_directory(
            decode_directory(&bytes[..SECTOR]),
            decode_directory(&bytes[SECTOR..]),
        );
        let Some((mut directory, copy)) = picked.filter(|(d, _)| d.file_id == taken.file_id) else {
            return Ok(None);
        };
        apply(&mut directory, taken);
        directory.sequence = directory.sequence.wrapping_add(1);
        Ok(Some((1 - copy, directory)))
    }
}

/// Puts the taken directory changes into a directory.
fn apply(directory: &mut Directory, taken: &Taken) {
    for change in &taken.changes {
        if let Some(slot) = directory.entries.get_mut(change.place) {
            *slot = change.entry.clone();
        }
    }
}

/// A file id: random, never 0.
fn file_id(now: u64, ctx: &mut Context<'_>) -> u32 {
    let mut bytes = [0u8; 4];
    let id = if (ctx.random)(&mut bytes).is_ok() {
        u32::from_le_bytes(bytes)
    } else {
        // No random source (a test): the clock, mixed.
        let x = now ^ (now >> 29) ^ 0x9E37_79B9_7F4A_7C15;
        (x.wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 32) as u32
    };
    id.max(1)
}

fn now_day(now: u64) -> u32 {
    crate::history::ring::day_of(now)
}

/// True when the hours of `day` are in the file, whole (none taken by a later week), but its day
/// record is not (any place).
fn day_missing(store: &dyn Storage, day: u32, file_id: u32) -> Result<bool, String> {
    let first = day * 24;
    let ranges: Vec<(u64, u32)> = (0..24)
        .map(|h| (hour_offset(first + h), HOUR_HEADER as u32))
        .collect();
    let Some(headers) = store.ring_read(HISTORY_RING_FILE, &ranges)? else {
        return Ok(false);
    };
    let mut hours = false;
    for h in 0..24 {
        let at = h as usize * HOUR_HEADER;
        match decode_hour_header(&headers[at..at + HOUR_HEADER], file_id) {
            Some(hour) if hour == first + h => hours = true,
            // A later week's hour took this sector: the day can no longer be closed whole.
            Some(hour) if hour > first + h => {
                log::debug!("history: day {day} has hours overwritten, not closed");
                return Ok(false);
            }
            _ => {}
        }
    }
    if !hours {
        return Ok(false);
    }
    let sectors = [
        (day_offset(day, 0), SECTOR as u32),
        (day_offset(day, 1), SECTOR as u32),
    ];
    let Some(bytes) = store.ring_read(HISTORY_RING_FILE, &sectors)? else {
        return Ok(false);
    };
    for copy in 0..2 {
        let sector = &bytes[copy * SECTOR..(copy + 1) * SECTOR];
        if crate::history::ring::decode_day_header(
            sector,
            file_id,
            crate::history::ring::group_of(day),
        )
        .is_none()
        {
            continue;
        }
        for place in 0..MAX_SERIES {
            let at = (day_cell_offset(day, copy, place) - day_offset(day, copy)) as usize;
            if decode_day_cell(&sector[at..at + DAY_CELL], day, place).is_some() {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Closes `day`: its 24 hour records read one at a time, a minimum, mean and maximum of the
/// five-minute means at or after each place's start, written to the day sector's other copy.
/// `Ok(false)` when no place has data that day (nothing written).
fn close_day(
    store: &dyn Storage,
    day: u32,
    file_id: u32,
    since: &[Option<u32>; MAX_SERIES],
    ctx: &mut Context<'_>,
) -> Result<bool, String> {
    // (min, max, sum, count) per place.
    let mut acc = [(f32::INFINITY, f32::NEG_INFINITY, 0.0f64, 0u32); MAX_SERIES];
    for hour in day * 24..day * 24 + 24 {
        (ctx.feed)();
        let range = [(hour_offset(hour), HOUR_USED as u32)];
        let Some(bytes) = store.ring_read(HISTORY_RING_FILE, &range)? else {
            return Err(RING_MISSING.to_string());
        };
        let Some(cells) = decode_hour(&bytes, file_id, hour) else {
            continue;
        };
        for (place, cell) in cells.iter().enumerate() {
            let (Some(means), Some(start)) = (cell, since[place]) else {
                continue;
            };
            if hour < start {
                continue;
            }
            for mean in means.iter().filter(|m| m.is_finite()) {
                let a = &mut acc[place];
                a.0 = a.0.min(*mean);
                a.1 = a.1.max(*mean);
                a.2 += f64::from(*mean);
                a.3 += 1;
            }
        }
    }
    let mut closed: [Option<DayStats>; MAX_SERIES] = [None; MAX_SERIES];
    let mut places = 0;
    for (place, (min, max, sum, count)) in acc.iter().enumerate() {
        if *count > 0 {
            closed[place] = Some([*min, (*sum / f64::from(*count)) as f32, *max]);
            places += 1;
        }
    }
    if places == 0 {
        return Ok(false);
    }
    (ctx.feed)();
    let ranges = [
        (day_offset(day, 0), SECTOR as u32),
        (day_offset(day, 1), SECTOR as u32),
    ];
    let Some(bytes) = store.ring_read(HISTORY_RING_FILE, &ranges)? else {
        return Err(RING_MISSING.to_string());
    };
    let (sector, copy) = merge_day_sector(
        Some(&bytes[..SECTOR]),
        Some(&bytes[SECTOR..]),
        file_id,
        day,
        &closed,
    );
    store.ring_write(
        HISTORY_RING_FILE,
        FILE_BYTES,
        &[(day_offset(day, copy), sector.as_slice())],
        false,
    )?;
    log::debug!(
        "history: day {} closed ({places} series)",
        iso_date(day_start(day))
    );
    Ok(true)
}

fn iso_date(ms: u64) -> String {
    crate::devices::format_iso(ms)[..10].to_string()
}

/// The history block on its own: what the saver's tick runs for the history, callable apart from
/// the saver's other files (the worst-case test, the demo's tools). Failures are logged; the
/// result is the number of `ring_write` calls made.
#[derive(Debug, Default)]
pub struct HistorySaver(HistoryWriter);

impl HistorySaver {
    pub fn new() -> HistorySaver {
        HistorySaver::default()
    }

    /// One pass at `now` (`forced`: as a stop or a flush).
    pub fn run(
        &mut self,
        store: &dyn Storage,
        home: &Mutex<Home>,
        now: u64,
        forced: bool,
        random: &mut dyn FnMut(&mut [u8]) -> Result<(), String>,
    ) -> usize {
        let mut show = |message: &str| log::warn!("{message}");
        let mut feed = || {};
        let mut ctx = Context {
            sink: &mut show,
            feed: &mut feed,
            random,
        };
        self.0.run(store, home, now, forced, &mut ctx).0
    }
}
