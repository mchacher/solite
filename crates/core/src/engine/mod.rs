//! The engine's loop, shared by the Mac and the ESP32: poll the radio, apply activity, routes and
//! measures, recompute, tick, ring the recipes, run the orders, save what is due. The recipes run
//! on their own task (spec 099): the loop only rings it. Radio, storage,
//! clocks and random source reach it as a transport, a `Storage` and closures; what it shows goes
//! to a sink, never to the terminal. Its load meter (`load`) times the loop with std's monotonic
//! clock (`Instant`), which needs no adapter.

pub mod load;
mod saver;
pub mod slots;
mod storage;

use std::fmt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

mod history_saver;
pub use history_saver::HistorySaver;

pub use saver::{
    DEFINITION_DELAY_MS, ENERGY_WRITE_INTERVAL_MS, FLUSH_ASKED_LINE, HOLD_LINE,
    RECIPE_STATE_INTERVAL_MS, RETRY_MS, SaveControl, Saver, flushed_line,
};
pub use storage::{
    AUTH_FILE, DASHBOARD_FILE, DEVICE_VALUES_FILE, DEVICES_FILE, Damaged, ENERGY_FILE,
    EQUIPMENTS_FILE, HEALTH_FILE, HISTORY_RING_FILE, MAX_VALUES_FILE_BYTES, MODE_IMPACTS_FILE,
    MODES_FILE, RECIPE_STATE_FILE, RECIPES_FILE, RING_MISSING, SCRIPT_EXTENSION, SCRIPTS_DIR,
    SET_ASIDE_FILES, SETTINGS_FILE, SOWEL_FILE, Storage, USERS_FILE, WriteCounter, ZONES_FILE,
    complete_name, drop_foreign_users, flash_line, home_installed, load_auth, load_devices,
    load_energy, load_equipments, load_health, load_home, load_home_as, load_modes,
    load_recipe_state, load_recipes, load_settings, load_sowel_link, load_zones,
    recover_interrupted_save, save_sowel_link, script_file, set_aside_name, temporary_name,
    warn_over_cap_once,
};

pub use slots::{
    ENERGY_REGIONS, ENERGY_SLOTS_FILE, HEALTH_REGIONS, HEALTH_SLOTS_FILE, PROBE_REGIONS,
    PROBE_SLOTS_FILE, Region, SLOT_SECTOR, STATE_REGIONS, STATE_SLOTS_FILE, SlotMedium, Slots,
    file_bytes, first_sector_offsets, read_slotted, remove_slotted, save_slotted,
    save_slotted_from,
};

pub use load::{LoadMeter, LoadSnapshot, load_line};

use crate::devices::lock;
use crate::home::{Home, Phase};
use crate::orders::{Clock, OrderRunner};
use crate::radio::{
    Activity, PairingEvent, Radio, RadioError, RadioTransport, RouteUpdate, cut_short_line,
};
use crate::recipes::task::{INLINE_UNITS_PER_TURN, RecipeTask, Step, TaskInbox};

pub use crate::home::CLOSE_GRACE_MS;

/// The two clocks the engine runs on.
pub struct Clocks {
    /// Milliseconds since 1970: the timestamps of data. It can jump.
    pub now: Clock,
    /// Milliseconds on a monotonic clock: the recipes' timers and the orders' deadlines.
    pub monotonic: Clock,
}

/// Why the loop ended: the radio failed (a firmware can reset it and run again) or anything else
/// did (storage, the home's data), which a reset of the radio would not mend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    Radio(RadioError),
    Other(String),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::Radio(e) => write!(f, "radio: {e}"),
            RunError::Other(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for RunError {}

impl From<String> for RunError {
    fn from(message: String) -> Self {
        RunError::Other(message)
    }
}

impl From<RadioError> for RunError {
    fn from(e: RadioError) -> Self {
        RunError::Radio(e)
    }
}

impl From<RunError> for String {
    fn from(e: RunError) -> Self {
        e.to_string()
    }
}

/// What the engine's loop does about the saves, at each turn (spec 083). `Saver` is the usual
/// one: it feeds the watchdog and writes what is due in the loop (the host and the QEMU image).
/// The box's loop gets one that writes nothing, its `saver` thread ticking the shared `Saver`.
pub trait LoopSaves {
    /// Called at the start of each turn: the engine thread's watchdog.
    fn feed(&mut self);
    /// Called at the end of each turn, with the wall clock; an error ends the loop.
    fn tick(&mut self, home: &Mutex<Home>, now: u64) -> Result<(), String>;
}

impl<S: Storage> LoopSaves for Saver<S> {
    fn feed(&mut self) {
        Saver::feed(self);
    }

    /// Writes what is due; a tick that is not a stop never returns an error (a failed write is
    /// shown and tried again at its retry time).
    fn tick(&mut self, home: &Mutex<Home>, now: u64) -> Result<(), String> {
        Saver::tick(self, home, now, false)
    }
}

/// What the engine's loop does about the recipes, at the end of each turn, once the home's lock is
/// released (spec 099, like `LoopSaves`): the loop never calls a recipe itself. `Doorbell` rings the
/// task's thread (the box, the QEMU image and the host's `--serve`); `InlineRecipes` runs the units
/// on the loop's own thread, no lock held (the tests and the host's CLI without `--serve`).
pub trait LoopRecipes {
    /// Called at the end of each turn, after the home's lock is released.
    fn after_turn(&mut self, home: &Mutex<Home>);
}

/// Rings the recipes' task: a flag and a notify, nothing grows, the loop never waits.
pub struct Doorbell(pub TaskInbox);

impl LoopRecipes for Doorbell {
    fn after_turn(&mut self, _home: &Mutex<Home>) {
        self.0.ring();
    }
}

/// Runs the recipes' units on the loop's own thread after the lock is released: until the task is
/// idle or has run a burst, at most `INLINE_UNITS_PER_TURN` units, so that a unit that keeps
/// answering `Worked` cannot hold the loop.
pub struct InlineRecipes(pub RecipeTask);

impl LoopRecipes for InlineRecipes {
    fn after_turn(&mut self, home: &Mutex<Home>) {
        for _ in 0..INLINE_UNITS_PER_TURN {
            match self.0.step(home) {
                Step::Worked => {}
                Step::Yield | Step::Idle { .. } => return,
            }
        }
    }
}

/// No recipes run: the events wait in the home's queue (bounded, the oldest dropped). A loop with
/// no recipe loaded, and the tests that do not look at recipes.
pub struct NoRecipes;

impl LoopRecipes for NoRecipes {
    fn after_turn(&mut self, _home: &Mutex<Home>) {}
}

/// Runs the loop until `stop` is set; `Ok(true)` then. The radio's network is started and the
/// radio only listens: the caller did it, and shows what it wants of it. `fill` is the random
/// source. With `verbose`, the lines of the measures received go to `sink`, one call per line; the
/// lines of pairing (`pairing: open for 30 s`, `joined:`, `device:`, `reporting:`...) always do.
/// A radio or storage error ends the loop (`RunError::Radio` or `RunError::Other`). The files due are written each turn, and by the caller
/// on stop (`Saver::tick` with `stopping`).
///
/// The pairing window (spec 017) lives in the home: the API records a request, this loop takes
/// it between two polls, opens joining on the radio, follows the devices that join until the time
/// is over and their setups are done (at most the window's grace later), then only listens again.
#[allow(clippy::too_many_arguments)]
pub fn run<T: RadioTransport, C: FnMut() -> u64, S: Storage>(
    radio: &mut Radio<T, C>,
    home: &Mutex<Home>,
    saver: &mut Saver<S>,
    recipes: &mut dyn LoopRecipes,
    clocks: &Clocks,
    stop: &AtomicBool,
    fill: &mut dyn FnMut(&mut [u8]) -> Result<(), String>,
    verbose: bool,
    sink: &mut dyn FnMut(&str),
) -> Result<bool, RunError> {
    run_metered(
        radio,
        home,
        saver,
        recipes,
        clocks,
        stop,
        fill,
        verbose,
        sink,
        &LoadMeter::new(),
    )
}

/// `run`, recording in `load` the longest times of the loop (spec 080): the wait for the home
/// lock, the hold of it, the stretch away from the radio (from the end of one `poll_pairing` to
/// the start of the next; the first turn of a call records none, so no stretch spans a restart)
/// and the save step (the `saves`' tick: on the box, which saves on its own thread, one that
/// writes nothing).
#[allow(clippy::too_many_arguments)]
pub fn run_metered<T: RadioTransport, C: FnMut() -> u64>(
    radio: &mut Radio<T, C>,
    home: &Mutex<Home>,
    saver: &mut dyn LoopSaves,
    recipes: &mut dyn LoopRecipes,
    clocks: &Clocks,
    stop: &AtomicBool,
    fill: &mut dyn FnMut(&mut [u8]) -> Result<(), String>,
    verbose: bool,
    sink: &mut dyn FnMut(&str),
    load: &LoadMeter,
) -> Result<bool, RunError> {
    // The orders of the API (and of the core) wait in this queue; the radio loop is the only one
    // that sends them.
    let orders = lock(home).orders().clone();
    orders.set_clock(clocks.monotonic.clone());
    lock(home).pairing_mut().set_clock(clocks.monotonic.clone());
    let mut runner = OrderRunner::new();
    // The end of the last `poll_pairing`; none before the first one of this call.
    let mut polled_at: Option<Instant> = None;
    // The monotonic time of the last check of the motion sensors' timeout (spec 097, R7).
    let mut motion_checked: Option<u64> = None;
    while !stop.load(Ordering::SeqCst) {
        // The watchdog of the box's engine thread (spec 036 R8): fed at each turn.
        saver.feed();
        pairing_step(radio, home, clocks, sink)?;
        if let Some(at) = polled_at {
            load.record_away(at.elapsed());
        }
        let polled = radio.poll_pairing();
        polled_at = Some(Instant::now());
        let events = polled?;
        let activity = radio.take_activity();
        let routes = radio.take_routes();
        let now = (clocks.now)();
        let busy = radio.busy_devices();
        let waiting = Instant::now();
        let (pings, held) = {
            let mut guard = lock(home);
            let held = Instant::now();
            load.record_lock_wait(held.duration_since(waiting));
            // The "motion" of the Aqara sensors runs out 90 s after the last report: checked at
            // most once a second, its events as a measure's.
            let monotonic = (clocks.monotonic)();
            let check_motion = motion_checked.is_none_or(|at| monotonic >= at + 1000);
            if check_motion {
                motion_checked = Some(monotonic);
            }
            apply_batch(
                &mut guard,
                now,
                &activity,
                &events,
                &routes,
                &busy,
                check_motion,
                fill,
                sink,
            )?;
            // The health sample, once a minute (spec 112): the memories, the minute's longest
            // lock wait, the link.
            if guard.health_sample_due(monotonic) {
                guard.sample_health(now, monotonic, Some(load.take_lock_wait_window()));
            }
            (guard.devices.due_pings(now), held)
        };
        load.record_lock_held(held.elapsed());
        // The recipes get the events of this batch and the timers that are due fire, on their own
        // task (spec 099): the lock is released, the loop goes on reading the radio. Their orders
        // join the queue below.
        recipes.after_turn(home);
        // A quiet mains device is pinged before it is called offline; the answer comes through
        // the polls as any message. Best effort: a ping that fails is logged, the loop goes on
        // (a dead radio link is caught by the next poll).
        for target in pings {
            match radio.ping(target) {
                Ok(true) => {}
                Ok(false) => log::debug!("ping: no address for a device"),
                Err(e) => log::warn!("ping: {e}"),
            }
        }
        // After the measures: the answer of an order (and the state it makes the device read
        // back) comes through the same polls.
        runner.step(radio, &orders, (clocks.monotonic)());
        if verbose {
            for event in &events {
                if let PairingEvent::Measures(measures) = event {
                    for line in measures.lines() {
                        sink(&line);
                    }
                }
            }
        }
        let saving = Instant::now();
        let saved = saver.tick(home, now);
        load.record_save(saving.elapsed());
        saved?;
    }
    // Joining is never left open: closed on stop too (best effort).
    let open = matches!(lock(home).pairing().phase(), Phase::Open { .. });
    if open {
        let _ = radio.close_joining();
        sink("pairing: closed");
        lock(home).pairing_mut().finished();
    }
    Ok(true)
}

/// One batch of the radio into the home, under its lock: the clock, the announces, the events,
/// the routes, the busy devices, the status, the zones and what goes stale with time.
///
/// Never inlined (spec 095): the recipes run right after it, on the same thread, and a script may
/// use its whole stack limit (`SCRIPT_STACK_BYTES`) below the loop's frame. Inlined by fat LTO, the
/// locals of this batch (about 4.5 KB, measured in the radio image's ELF) stayed in the loop's
/// frame while the scripts ran, and a script at its limit could overrun the engine thread's 32 KB
/// stack into the heap. Out of line, this frame is gone before the recipes run.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_batch(
    guard: &mut Home,
    now: u64,
    activity: &[Activity],
    events: &[PairingEvent],
    routes: &[RouteUpdate],
    busy: &[[u8; 8]],
    check_motion: bool,
    fill: &mut dyn FnMut(&mut [u8]) -> Result<(), String>,
    sink: &mut dyn FnMut(&str),
) -> Result<(), RunError> {
    // The clock first: a date taken while it was not set moves before anything reads it.
    guard.observe_wall(now);
    // The announces first: a device's power source is known when it is added.
    for item in activity {
        guard.devices.apply_activity(item, now);
    }
    for event in events {
        match event {
            PairingEvent::Measures(measures) => guard.measures(measures, now, fill)?,
            other => {
                sink(&other.line());
                for note in guard.devices.apply(other, now, fill)? {
                    sink(&note);
                }
            }
        }
    }
    // After the events: a device is in the store once it was identified.
    for update in routes {
        guard.devices.set_route(update);
    }
    guard.pairing_mut().set_busy(busy);
    let status_changed = guard.devices.refresh_status(now);
    let motion_changed = check_motion && guard.expire_motion(now);
    // The zone aggregation (and the motion times) after each batch of measures, and
    // when silence alone turned a device offline.
    if status_changed || motion_changed || !events.is_empty() || !activity.is_empty() {
        guard.recompute(now);
    }
    // What goes stale with time alone is seen at least once a minute.
    guard.tick(now);
    Ok(())
}

/// One turn of the pairing window: the request of the API, the end of the time, the end of the
/// setups that follow it. The radio is called outside the home's lock.
fn pairing_step<T: RadioTransport, C: FnMut() -> u64>(
    radio: &mut Radio<T, C>,
    home: &Mutex<Home>,
    clocks: &Clocks,
    sink: &mut dyn FnMut(&str),
) -> Result<(), RunError> {
    let now = (clocks.monotonic)();
    let (request, phase, grace) = {
        let mut guard = lock(home);
        let window = guard.pairing_mut();
        (window.take_request(), window.phase(), window.grace_ms())
    };
    let mut phase = phase;
    match request {
        // Closing what is not open does nothing; an open window ends like any other.
        Some(0) => {
            if matches!(phase, Phase::Open { .. }) {
                end_window(radio, home, now, grace, sink);
                phase = lock(home).pairing().phase();
            }
        }
        Some(seconds) => {
            // A window opening lets go of the devices whose pairing finished earlier, and keeps
            // the ones still being set up.
            radio.forget_finished();
            radio.set_following(true);
            match radio.permit_join(seconds) {
                Ok(()) => {
                    lock(home)
                        .pairing_mut()
                        .opened(now + u64::from(seconds) * 1000);
                    sink(&format!("pairing: open for {seconds} s"));
                }
                Err(error @ RadioError::Refused { .. }) => {
                    let reason = error.to_string();
                    sink(&format!("pairing: failed: {reason}"));
                    let mut guard = lock(home);
                    guard.pairing_mut().refused(&reason);
                    if radio.pairing_busy() {
                        guard.pairing_mut().ended(now + grace);
                    } else {
                        radio.set_following(false);
                    }
                }
                Err(other) => return Err(other.into()),
            }
            phase = lock(home).pairing().phase();
        }
        None => {}
    }
    match phase {
        Phase::Open { ends_at } if now >= ends_at => end_window(radio, home, now, grace, sink),
        Phase::Finishing { until } => {
            let busy = radio.pairing_busy();
            if !busy || now >= until {
                // The time cap cut the setups in progress short: say which.
                for eui64 in radio.setups_in_progress() {
                    sink(&cut_short_line(&eui64));
                }
                radio.abandon_setups();
                radio.set_following(false);
                lock(home).pairing_mut().finished();
            }
        }
        _ => {}
    }
    Ok(())
}

/// Closes joining (a failure is only a warning: the radio closes it by itself when its time is
/// over) and leaves the devices of the window time to finish.
fn end_window<T: RadioTransport, C: FnMut() -> u64>(
    radio: &mut Radio<T, C>,
    home: &Mutex<Home>,
    now: u64,
    grace: u64,
    sink: &mut dyn FnMut(&str),
) {
    if let Err(error) = radio.close_joining() {
        log::warn!("pairing: closing joining failed: {error}");
    }
    sink("pairing: closed");
    lock(home).pairing_mut().ended(now + grace);
}
