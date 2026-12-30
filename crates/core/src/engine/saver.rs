//! The saving of the home: the single writer, which decides when (`WritePolicy` for the devices'
//! values; the definitions at the next turn, or after the definition delay when one is set) and
//! writes through the `Storage`, taking the snapshots under the lock and writing them after the
//! lock is released. Saves can be held and flushed (`SaveControl`, spec 025).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::storage::{
    AUTH_FILE, DEVICE_VALUES_FILE, DEVICES_FILE, ENERGY_FILE, EQUIPMENTS_FILE, HEALTH_FILE,
    MODES_FILE, RECIPE_STATE_FILE, RECIPES_FILE, SETTINGS_FILE, SOWEL_FILE, Storage, ZONES_FILE,
};
use crate::backup::{BackupState, WriteMark};
use crate::devices::{STATE_WRITE_INTERVAL_MS, WritePolicy, lock};
use crate::home::{Home, ListCursor};

/// A zones, equipments, recipes, settings or auth file that could not be written is tried again after this, in
/// milliseconds (never in a tight loop).
pub const RETRY_MS: u64 = 60 * 1000;

/// A change of definitions (devices, zones, equipments, recipes, settings) is written this long after the
/// saver first sees it unsaved, in milliseconds, so that a burst of changes gives one write
/// (decision D40). Bound: at most this long, plus one turn of the engine's loop, a change of
/// definitions is in RAM only (lost on a power cut); a stop writes at once.
pub const DEFINITION_DELAY_MS: u64 = 2_000;

/// The state and log of the recipe instances (`recipe-state.json`, spec 066) are written at most
/// this often, in milliseconds, whatever the number of log lines and state changes: at most 1
/// write an hour, of at most 111 KB (decisions D93, D113). A stop or a flush writes at once.
/// Bound: a power cut loses the state and log of the last 60 minutes.
pub const RECIPE_STATE_INTERVAL_MS: u64 = 60 * 60 * 1000;

/// A change of what a start reads back (a timer's end, a running window: `recipes/kept.rs`) is
/// written `DEFINITION_DELAY_MS` after it is first seen, not at the interval above, at most this
/// many times in 24 hours; past it, it waits for the interval. Bound: 48 writes a day beside the
/// 24 hourly ones.
pub const MAX_EARLY_STATE_WRITES_PER_DAY: u32 = 48;

/// The energy counters (`energy.json`, spec 096) are written at most this often, in milliseconds,
/// when a meter moved: at most 48 writes a day of one 4 KB sector (decision D121), plus one for each
/// stop, flush, restart for an update and meter placed (R4.2). Bound: a power cut moves at most
/// the last 30 minutes of a meter's Wh into the period current at its next report, never loses one.
pub const ENERGY_WRITE_INTERVAL_MS: u64 = 30 * 60 * 1000;

/// The saves held and flushed from the box's serial console (spec 025 R1): two flags, in RAM only,
/// so a restart starts with saves not held. One `static` of it is shared by the console and the
/// engine's saver.
#[derive(Debug, Default)]
pub struct SaveControl {
    held: AtomicBool,
    flush: AtomicBool,
}

impl SaveControl {
    pub const fn new() -> Self {
        SaveControl {
            held: AtomicBool::new(false),
            flush: AtomicBool::new(false),
        }
    }

    /// Nothing is written from now on (but on stop), until a flush.
    pub fn hold(&self) {
        self.held.store(true, Ordering::SeqCst);
    }

    /// Asks the saver to write, at its next turn, every file with unsaved changes once, then to end
    /// the hold.
    pub fn ask_flush(&self) {
        self.flush.store(true, Ordering::SeqCst);
    }

    pub fn is_held(&self) -> bool {
        self.held.load(Ordering::SeqCst)
    }

    /// The flush asked, taken once; the hold ends with it.
    fn take_flush(&self) -> bool {
        let asked = self.flush.swap(false, Ordering::SeqCst);
        if asked {
            self.held.store(false, Ordering::SeqCst);
        }
        asked
    }
}

/// The console's answer to `saves hold`.
pub const HOLD_LINE: &str = "saves: held, nothing is written until saves flush or a restart";
/// The console's answer to `saves flush`.
pub const FLUSH_ASKED_LINE: &str = "saves: flush asked";

/// The engine's line once a flush is done.
pub fn flushed_line(files: usize) -> String {
    format!("saves: flushed, {files} files written")
}

/// The `writing` mark of a file's write, or `None` while an export reads the files.
fn write_mark(state: &Arc<BackupState>, stopping: bool) -> Option<WriteMark> {
    if stopping {
        Some(state.force_write())
    } else {
        state.try_write()
    }
}

/// A source of random bytes (the ring's file id).
type RandomSource = Box<dyn FnMut(&mut [u8]) -> Result<(), String> + Send>;

/// The single writer of the engine's files.
pub struct Saver<S: Storage> {
    store: S,
    policy: WritePolicy,
    /// `pair` writes the devices only: zones, equipments, recipes and settings are written by
    /// `--serve`.
    devices_only: bool,
    /// Not before this time are the zones and equipments tried again after a failure.
    retry_at: u64,
    /// Not before this time is a failed `devices.json` or `device-values.json` tried again.
    devices_retry_at: u64,
    /// The wait after the last failure of a device file: `RETRY_MS`, doubled on each consecutive
    /// failure up to `STATE_WRITE_INTERVAL_MS`, reset by a success (spec 082 R2).
    devices_backoff: u64,
    /// The same for the removal of the script files a factory reset asked (spec 042 R3.9).
    removal_retry_at: u64,
    /// Where a write failure is shown; the log until the caller gives its own.
    sink: Box<dyn FnMut(&str) + Send>,
    /// While it answers `false`, nothing is written but on stop (the box's clock wait, spec 023
    /// R3.2); `None`: always open.
    gate: Option<Box<dyn Fn() -> bool + Send>>,
    /// When `recipe-state.json` was last written (or the saver made), for its own interval.
    kept_at: u64,
    /// When an early write of it became due; the start of the day its early writes are counted
    /// in, and their count.
    urgent_since: Option<u64>,
    early_from: u64,
    early_count: u32,
    /// When `energy.json` was last written (or the saver made, or the gate opened), for its own
    /// interval.
    energy_at: u64,
    /// Not before this time is a failed `health.json` tried again.
    health_retry_at: u64,
    /// The history block (spec 116): the ring's directory, the hours written, the days closed.
    history: super::history_saver::HistoryWriter,
    /// Random bytes for the ring's file id; `None`: drawn from the clock.
    random: Option<RandomSource>,
    /// The hold and flush of the serial console; `None`: never held.
    control: Option<&'static SaveControl>,
    /// The definition delay, in milliseconds; 0: definitions written at the next turn.
    delay_ms: u64,
    /// When the saver first saw definitions unsaved (the wall clock it is given).
    pending_since: Option<u64>,
    /// The gate was closed at the last tick: at its opening the values' interval starts again,
    /// so a clock set from 1970 does not make the values due at once (one write saved per boot).
    gate_was_closed: bool,
    /// Feeds the calling thread's watchdog; called before each file is written (spec 036 R8); `None`: no
    /// feed.
    feed: Option<Box<dyn FnMut() + Send>>,
}

impl<S: Storage> Saver<S> {
    pub fn new(store: S, now: u64) -> Self {
        Saver {
            store,
            policy: WritePolicy::new(now),
            devices_only: false,
            retry_at: 0,
            devices_retry_at: 0,
            devices_backoff: RETRY_MS,
            removal_retry_at: 0,
            sink: Box::new(|message| log::warn!("{message}")),
            gate: None,
            control: None,
            health_retry_at: 0,
            history: super::history_saver::HistoryWriter::default(),
            random: None,
            delay_ms: 0,
            pending_since: None,
            gate_was_closed: false,
            kept_at: now,
            urgent_since: None,
            early_from: now,
            early_count: 0,
            energy_at: now,
            feed: None,
        }
    }

    /// A saver that writes the two device files only (`devices.json` and `device-values.json`).
    pub fn devices_only(store: S, now: u64) -> Self {
        Saver {
            devices_only: true,
            ..Saver::new(store, now)
        }
    }

    /// Shows write failures through `sink` instead of the log.
    #[must_use]
    pub fn with_sink(mut self, sink: impl FnMut(&str) + Send + 'static) -> Self {
        self.sink = Box::new(sink);
        self
    }

    /// Draws the history ring's file id from `random` (the program's random source, as the
    /// UUIDs'); without one the id falls back to the clock.
    #[must_use]
    pub fn with_random(
        mut self,
        random: impl FnMut(&mut [u8]) -> Result<(), String> + Send + 'static,
    ) -> Self {
        self.random = Some(Box::new(random));
        self
    }

    /// Holds the writes while `gate` answers `false`: every file stays due, nothing is shown or
    /// counted as failed and no retry delay starts; the first tick after it answers `true` writes
    /// what is due. A stop writes whatever it answers.
    #[must_use]
    pub fn with_gate(mut self, gate: impl Fn() -> bool + Send + 'static) -> Self {
        self.gate = Some(Box::new(gate));
        self
    }

    /// Calls `feed` before each file is written, so the calling thread's watchdog never waits for more
    /// than one file's write (spec 036 R8).
    #[must_use]
    pub fn with_feed(mut self, feed: impl FnMut() + Send + 'static) -> Self {
        self.feed = Some(Box::new(feed));
        self
    }

    /// Feeds the watchdog now (the engine's loop calls it at each turn); nothing without a feed.
    pub fn feed(&mut self) {
        if let Some(feed) = self.feed.as_mut() {
            feed();
        }
    }

    /// Follows the console's hold and flush (spec 025 R1).
    #[must_use]
    pub fn with_control(mut self, control: &'static SaveControl) -> Self {
        self.control = Some(control);
        self
    }

    /// Writes a change of definitions `delay_ms` after it is first seen unsaved (spec 025 R3);
    /// 0 gives back the write at the next turn.
    #[must_use]
    pub fn with_definition_delay(mut self, delay_ms: u64) -> Self {
        self.delay_ms = delay_ms;
        self
    }

    /// Writes what is due. A failure is shown and the write is tried again later, except on stop
    /// (`stopping`), where it is the error. A stop or a flush is forced: every file with unsaved
    /// changes is written, whatever the hold, the delay and the retry time. Each file is written
    /// chunk by chunk from a cursor: the home is taken for one chunk, then let go, then the chunk
    /// is written (memory ceiling, spec 010 R7.15).
    pub fn tick(&mut self, home: &Mutex<Home>, now: u64, stopping: bool) -> Result<(), String> {
        // Before anything is written: a date taken before the clock was set is moved first.
        lock(home).observe_wall(now);
        if !stopping && self.gate.as_ref().is_some_and(|open| !open()) {
            self.gate_was_closed = true;
            return Ok(());
        }
        if self.gate_was_closed && !stopping {
            self.gate_was_closed = false;
            self.policy.restart(now);
            self.kept_at = now;
            self.energy_at = now;
        }
        let flush = !stopping && self.control.is_some_and(SaveControl::take_flush);
        if !stopping && !flush && self.control.is_some_and(SaveControl::is_held) {
            return Ok(());
        }
        let forced = stopping || flush;
        if !forced && !self.definitions_settled(home, now) {
            return Ok(());
        }
        let (written, failed, skipped) = self.write_due(home, now, forced, stopping)?;
        let removed = !self.devices_only && self.remove_files(home, now, forced);
        // The storage figures are read here, on the thread that saves (the engine's loop, or the
        // box's `saver` thread, spec 083), never by an API worker, and kept (spec 042 R5.2).
        if (written > 0 || removed)
            && let Ok((used, total)) = self.store.usage()
        {
            lock(home).set_storage_figures(used, total);
        }
        // The wait ends with the writes (a change made while they ran waits its own delay). While
        // a failed file waits for its retry the wait stays over, so the retry comes at its own
        // time, never later (and a change meanwhile is written at the next turn).
        // A file left due because an export reads the files is written at the next turn after the
        // export, without a new wait.
        if !failed && !skipped && now >= self.retry_at && now >= self.devices_retry_at {
            self.pending_since = None;
        }
        if flush {
            log::info!("{}", flushed_line(written));
        }
        Ok(())
    }

    /// True when a change of definitions is not written yet.
    fn definitions_unsaved(&self, home: &Mutex<Home>) -> bool {
        let home = lock(home);
        let (zones, equipments) = home.changes();
        home.devices.changes().0
            || (!self.devices_only
                && (home.has_removals()
                    || zones
                    || equipments
                    || home.recipes_changed()
                    || home.settings_changed()
                    || home.modes_changed()
                    || home.auth_changed()
                    || home.sowel_changed()))
    }

    /// False while unsaved definitions wait for the delay; true when they may be written (or there
    /// are none). The wait counts from the first tick that sees them, and restarts from `now` when
    /// the clock went back.
    fn definitions_settled(&mut self, home: &Mutex<Home>, now: u64) -> bool {
        if self.delay_ms == 0 || !self.definitions_unsaved(home) {
            return true;
        }
        match self.pending_since {
            Some(since) if now >= since => now - since >= self.delay_ms,
            _ => {
                self.pending_since = Some(now);
                false
            }
        }
    }

    /// Writes the files due; the number written, whether one failed, and whether one was left due
    /// because an export is reading the files (spec 035, R4: the Saver starts no write then, the
    /// files stay due; a stop writes all the same, the program ends). Each file's write, from the
    /// taking of its cursor to its rename, holds the state's `writing` mark. `forced`: every file
    /// with unsaved changes; `stopping`: a failure is the error.
    fn write_due(
        &mut self,
        home: &Mutex<Home>,
        now: u64,
        forced: bool,
        stopping: bool,
    ) -> Result<(usize, bool, bool), String> {
        let (mut written, mut failed, mut skipped) = (0, false, false);
        let state = lock(home).backup_state();
        // A failed device file waits for its retry, except on a stop or a flush.
        let device_files_open = forced || now >= self.devices_retry_at;
        // `devices.json`: a definition changed; it carries the readings and so clears their flag.
        let devices_mark = write_mark(&state, stopping);
        skipped |= devices_mark.is_none();
        let devices = devices_mark
            .as_ref()
            .filter(|_| device_files_open)
            .and_then(|_| self.policy.devices_due_stream(&mut lock(home), now));
        if let Some(cursor) = devices {
            match self.write(home, cursor, DEVICES_FILE, now) {
                Ok(()) => {
                    written += 1;
                    self.devices_backoff = RETRY_MS;
                }
                Err(message) if stopping => return Err(message),
                Err(message) => {
                    failed = true;
                    (self.sink)(&message);
                    self.policy.devices_failed(&mut lock(home).devices);
                    self.devices_retry_at = now + self.devices_backoff;
                    self.devices_backoff = (self.devices_backoff * 2).min(STATE_WRITE_INTERVAL_MS);
                }
            }
        }
        drop(devices_mark);
        // `device-values.json`: states unsaved for 10 minutes, measures for 60, or a stop or a flush. A write of
        // `devices.json` just now carried them: nothing left to write.
        let values_due =
            device_files_open && self.policy.values_due(&lock(home).devices, now, forced);
        let values_mark = if values_due {
            write_mark(&state, stopping)
        } else {
            None
        };
        skipped |= values_due && values_mark.is_none();
        let values = values_mark
            .as_ref()
            .and_then(|_| self.policy.values_due_stream(&mut lock(home), now, forced));
        if let Some(cursor) = values {
            match self.write(home, cursor, DEVICE_VALUES_FILE, now) {
                Ok(()) => {
                    written += 1;
                    self.devices_backoff = RETRY_MS;
                }
                Err(message) if stopping => return Err(message),
                Err(message) => {
                    failed = true;
                    (self.sink)(&message);
                    self.policy.values_failed(&mut lock(home).devices);
                    self.devices_retry_at = now + self.devices_backoff;
                    self.devices_backoff = (self.devices_backoff * 2).min(STATE_WRITE_INTERVAL_MS);
                }
            }
        }
        drop(values_mark);
        // The history (spec 116): the directory read, the hour that ended written, a day closed;
        // on its own timing, a failure never the stop's error.
        if !self.devices_only {
            let Saver {
                history,
                store,
                feed,
                sink,
                random,
                ..
            } = self;
            let mut feeder = || {
                if let Some(feed) = feed.as_mut() {
                    feed();
                }
            };
            let mut draw = |bytes: &mut [u8]| match random.as_mut() {
                Some(random) => random(bytes),
                None => Err("no random source".to_string()),
            };
            let mut show = |message: &str| sink(message);
            let mut ctx = super::history_saver::Context {
                sink: &mut show,
                feed: &mut feeder,
                random: &mut draw,
            };
            // A failure is logged by the block and tried again by it: it does not hold the
            // definitions' wait.
            let (writes, _failed) = history.run(&*store, home, now, forced, &mut ctx);
            written += writes;
        }
        if self.devices_only || !(forced || now >= self.retry_at) {
            return Ok((written, failed, skipped));
        }
        type Take = fn(&mut Home) -> Option<ListCursor>;
        type Mark = fn(&mut Home);
        let files: [(&'static str, Take, Mark); 7] = [
            (
                ZONES_FILE,
                Home::take_zones_cursor,
                Home::mark_zones_changed,
            ),
            (
                EQUIPMENTS_FILE,
                Home::take_equipments_cursor,
                Home::mark_equipments_changed,
            ),
            (
                RECIPES_FILE,
                Home::take_recipes_cursor,
                Home::mark_recipes_changed,
            ),
            (
                MODES_FILE,
                Home::take_modes_cursor,
                Home::mark_modes_changed,
            ),
            (
                SETTINGS_FILE,
                Home::take_settings_cursor,
                Home::mark_settings_changed,
            ),
            (AUTH_FILE, Home::take_auth_cursor, Home::mark_auth_changed),
            (
                SOWEL_FILE,
                Home::take_sowel_cursor,
                Home::mark_sowel_changed,
            ),
        ];
        for (name, take, mark) in files {
            let Some(_writing) = write_mark(&state, stopping) else {
                skipped = true;
                continue;
            };
            // `sowel.json` is also written by the pairing and the detach themselves (D129).
            let _sowel = (name == SOWEL_FILE).then(super::storage::sowel_write_lock);
            let cursor = take(&mut lock(home));
            let Some(cursor) = cursor else {
                continue;
            };
            match self.write(home, cursor, name, now) {
                Ok(()) => written += 1,
                Err(message) if stopping => return Err(message),
                Err(message) => {
                    failed = true;
                    (self.sink)(&message);
                    mark(&mut lock(home));
                    self.retry_at = now + RETRY_MS;
                }
            }
        }
        // The recipes' state and log: on their own interval, never with the definitions (a log
        // line is not a reason to rewrite a file). A failure is tried again at the next interval.
        // A timer or a window that started or ended is written early (`kept_early`).
        let hourly = forced || now.saturating_sub(self.kept_at) >= RECIPE_STATE_INTERVAL_MS;
        let early = !hourly && self.kept_early(home, now);
        let kept_due = hourly || early;
        let kept_unsaved = kept_due && lock(home).recipe_state_unsaved();
        let kept_mark = if kept_unsaved {
            write_mark(&state, stopping)
        } else {
            None
        };
        if kept_mark.is_some() {
            // Taken on its own line: the home's lock is let go before the write locks it again.
            let cursor = lock(home).take_recipe_state_cursor();
            if let Some(cursor) = cursor {
                self.kept_at = now;
                self.urgent_since = None;
                self.early_count += u32::from(early);
                match self.write(home, cursor, RECIPE_STATE_FILE, now) {
                    Ok(()) => written += 1,
                    Err(message) if stopping => return Err(message),
                    Err(message) => {
                        failed = true;
                        (self.sink)(&message);
                        lock(home).mark_recipe_state_unsaved();
                    }
                }
            }
        } else if kept_unsaved {
            skipped = true;
        }
        // The energy counters: on their own interval, at the next turn when a meter took its place,
        // at once on a stop or a flush. A failure is tried again at the next interval.
        let energy_due = forced
            || lock(home).energy_urgent()
            || now.saturating_sub(self.energy_at) >= ENERGY_WRITE_INTERVAL_MS;
        let energy_unsaved = energy_due && lock(home).energy_unsaved();
        let energy_mark = if energy_unsaved {
            write_mark(&state, stopping)
        } else {
            None
        };
        if energy_mark.is_some() {
            let cursor = lock(home).take_energy_cursor();
            if let Some(cursor) = cursor {
                self.energy_at = now;
                match self.write(home, cursor, ENERGY_FILE, now) {
                    Ok(()) => written += 1,
                    Err(message) if stopping => return Err(message),
                    Err(message) => {
                        failed = true;
                        (self.sink)(&message);
                        lock(home).mark_energy_unsaved();
                    }
                }
            }
        } else if energy_unsaved {
            skipped = true;
        }
        // The health days (spec 112): once a day, when a day closed; on a stop or a flush with
        // today's so far, so a restart continues the day. A failure is tried again after
        // `RETRY_MS`.
        let health_unsaved =
            (forced || now >= self.health_retry_at) && lock(home).health_unsaved(forced);
        let health_mark = if health_unsaved {
            write_mark(&state, stopping)
        } else {
            None
        };
        if health_mark.is_some() {
            let cursor = lock(home).take_health_cursor(forced);
            if let Some(cursor) = cursor {
                match self.write(home, cursor, HEALTH_FILE, now) {
                    Ok(()) => written += 1,
                    Err(message) if stopping => return Err(message),
                    Err(message) => {
                        failed = true;
                        (self.sink)(&message);
                        lock(home).mark_health_unsaved();
                        self.health_retry_at = now + RETRY_MS;
                    }
                }
            }
        } else if health_unsaved {
            skipped = true;
        }
        Ok((written, failed, skipped))
    }

    /// Whether an early write of the recipes' state is due: something a start reads back changed
    /// `DEFINITION_DELAY_MS` ago, and the day's early writes are not used up.
    fn kept_early(&mut self, home: &Mutex<Home>, now: u64) -> bool {
        if !lock(home).recipe_state_urgent() {
            self.urgent_since = None;
            return false;
        }
        let since = match self.urgent_since {
            Some(since) if since <= now => since,
            _ => *self.urgent_since.insert(now),
        };
        if now < self.early_from || now - self.early_from >= 24 * 60 * 60 * 1000 {
            (self.early_from, self.early_count) = (now, 0);
        }
        now - since >= DEFINITION_DELAY_MS && self.early_count < MAX_EARLY_STATE_WRITES_PER_DAY
    }

    /// Removes the files a factory reset asked for (the installed script recipes'), at most one try
    /// a minute after a failure; true when one was removed.
    fn remove_files(&mut self, home: &Mutex<Home>, now: u64, forced: bool) -> bool {
        if !(forced || now >= self.removal_retry_at) || !lock(home).has_removals() {
            return false;
        }
        let names = lock(home).take_removals();
        let (mut removed, mut failed) = (false, Vec::new());
        for name in names {
            self.feed();
            match self.store.remove(&name) {
                Ok(()) => removed = true,
                Err(message) => {
                    (self.sink)(&format!("recipes: {name}: cannot remove: {message}"));
                    failed.push(name);
                }
            }
        }
        if !failed.is_empty() {
            self.removal_retry_at = now + RETRY_MS;
            lock(home).restore_removals(failed);
        }
        removed
    }

    fn write(
        &mut self,
        home: &Mutex<Home>,
        mut cursor: ListCursor,
        name: &'static str,
        now: u64,
    ) -> Result<(), String> {
        self.feed();
        let written = self
            .store
            .write(name, &mut || cursor.next_chunk(&lock(home)));
        match &written {
            Ok(()) => {
                let mut home = lock(home);
                home.save_succeeded(name);
                // `devices.json` carries the readings too.
                if name == DEVICES_FILE {
                    home.save_succeeded(DEVICE_VALUES_FILE);
                }
            }
            Err(_) => lock(home).save_failed(name, now),
        }
        written?;
        if name == AUTH_FILE || name == DEVICES_FILE {
            // Taken on its own line: the flash write of the flag is made with no lock held.
            let due = lock(home).witness_due();
            if let Some(due) = due {
                due.write();
            }
        }
        Ok(())
    }
}
