//! The supervisor on the radio image (spec 036, D58): the RTC record that survives a software
//! restart, the adapter the core's `Supervisor` needs, the engine thread's task watchdog, and
//! the restart. The decisions (cause, mode, boot-loop guard, retry) are the core's, tested on
//! the Mac; this file gives them the hardware.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use esp_idf_svc::sys::{esp_restart, esp_task_wdt_add, esp_task_wdt_delete, esp_task_wdt_reset};
use solite_core::devices::lock;
use solite_core::home::Home;
use solite_core::supervisor::{
    Mode, RECORD_WORDS, Reason, Status, Supervisor, SupervisorAdapter, Turn, Watch, Watched,
    last_rung,
};

use crate::radio_engine::{STOP, STOPPED, reset_reason};

/// The record, in RTC slow memory that no boot clears (`.rtc_noinit`): it survives a software
/// restart, a panic and a watchdog reset, and holds garbage after a power-on (the core tells
/// the two apart). Plain loads and stores only: the atomic read-modify-write instructions
/// (`S32C1I`) do not work on RTC memory.
#[allow(unsafe_code)]
#[unsafe(link_section = ".rtc_noinit")]
static RECORD: [AtomicU32; RECORD_WORDS] = [const { AtomicU32::new(0) }; RECORD_WORDS];

// True once the calling thread is subscribed to the task watchdog (each task has its own
// subscription, spec 083: the engine thread and the `saver` thread): a feed before that, or after
// the unsubscribe, is not made (the watchdog would log an error). The initializer is already
// `const`: the Xtensa toolchain's clippy asks for it all the same.
thread_local! {
    #[allow(clippy::missing_const_for_thread_local)]
    static SUBSCRIBED: Cell<bool> = const { Cell::new(false) };
}

/// The supervisor and the instant of its boot, set once by `boot`.
static SUPERVISOR: OnceLock<Mutex<Supervisor>> = OnceLock::new();
static BOOTED: OnceLock<Instant> = OnceLock::new();
/// The home the API serves, once `watch_home` has run: its copy of the status is refreshed by
/// the tick, so the hour and day counts follow the clock.
static HOME: OnceLock<Arc<Mutex<Home>>> = OnceLock::new();
/// The tick refreshes the home's status this often, in seconds.
const STATUS_REFRESH_S: u64 = 60;
/// The tick's run time at the last refresh, in seconds.
static REFRESHED_S: AtomicU32 = AtomicU32::new(0);

/// The watch of the other threads (spec 081), moved once a second by `tick`. Only the tick locks
/// it.
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

/// What the core's supervisor gets: the RTC words, the watchdog's feed, the restart.
pub struct Adapter;

impl SupervisorAdapter for Adapter {
    fn load(&mut self) -> [u32; RECORD_WORDS] {
        let mut words = [0; RECORD_WORDS];
        for (word, cell) in words.iter_mut().zip(RECORD.iter()) {
            *word = cell.load(Ordering::Relaxed);
        }
        words
    }

    fn store(&mut self, words: &[u32; RECORD_WORDS]) {
        for (cell, word) in RECORD.iter().zip(words.iter()) {
            cell.store(*word, Ordering::Relaxed);
        }
    }

    fn feed(&mut self) {
        feed();
    }

    #[allow(unsafe_code)]
    fn restart(&mut self) {
        // The line just logged gets out of the serial port first.
        std::thread::sleep(Duration::from_secs(1));
        // SAFETY: takes no argument; restarts the chip, never returns.
        unsafe { esp_restart() }
    }
}

/// Reads the record and the reset reason, logs the boot lines, and returns the mode. The first
/// call of a run; the console, the OTA thread and the engine use the supervisor after it.
pub fn boot() -> Mode {
    let supervisor = Supervisor::boot(&mut Adapter, reset_reason());
    for line in supervisor.lines() {
        if supervisor.mode() == Mode::Normal {
            log::info!("{line}");
        } else {
            log::warn!("{line}");
        }
    }
    let mode = supervisor.mode();
    let _ = BOOTED.set(Instant::now());
    let _ = SUPERVISOR.set(Mutex::new(supervisor));
    mode
}

/// The status the API shows, or the default one before `boot`.
pub fn status() -> Status {
    SUPERVISOR
        .get()
        .map(|supervisor| lock(supervisor).status())
        .unwrap_or_default()
}

/// Gives the home the supervisor's status (the API's `GET /system/supervisor` and the safe-mode
/// refusals read it).
pub fn set_supervision(home: &mut Home) {
    home.set_supervision(status());
}

/// Gives the home this start's place among the box's (spec 112), once, at the engine's start: the
/// health days count from it the starts that ended before their first sample.
pub fn set_boot_run(home: &mut Home) {
    if let Some(supervisor) = SUPERVISOR.get() {
        let run = lock(supervisor).boot_run();
        home.set_boot_run(run);
    }
}

/// Keeps the served home's status current: the tick refreshes it every `STATUS_REFRESH_S`.
pub fn watch_home(home: &Arc<Mutex<Home>>) {
    let _ = HOME.set(Arc::clone(home));
}

/// Writes the supervisor's current status into the watched home. The supervisor's lock is
/// released before the home's is taken (the order elsewhere is home, then supervisor).
fn refresh_home() {
    let Some(home) = HOME.get() else {
        return;
    };
    let current = status();
    // Not `lock`: a stuck thread may hold the home, and the watch after this must still run.
    if let Ok(mut home) = home.try_lock() {
        home.set_supervision(current);
    }
}

/// Called about once a second by the OTA thread: moves the supervisor's clock and, in safe mode,
/// restarts the box when the retry is due. Does nothing before `boot`.
pub fn tick() {
    let (Some(supervisor), Some(booted)) = (SUPERVISOR.get(), BOOTED.get()) else {
        return;
    };
    let run_ms = u64::try_from(booted.elapsed().as_millis()).unwrap_or(u64::MAX);
    lock(supervisor).tick(&mut Adapter, run_ms, &mut |line| log::warn!("{line}"));
    let run_s = u32::try_from(run_ms / 1000).unwrap_or(u32::MAX);
    if run_s.saturating_sub(REFRESHED_S.load(Ordering::Relaxed)) >= STATUS_REFRESH_S as u32 {
        REFRESHED_S.store(run_s, Ordering::Relaxed);
        refresh_home();
    }
    watch_threads();
}

/// One step of the threads' watch (spec 081): the beats and the waiting callers, and the health
/// call's figures. A thread found stuck is logged and the box restarts with its reason, without a
/// save (the engine's state is not what is stuck, and the save may be what waits). The watch is
/// latched by the core after the first find. A restart a client of the network can cause is spaced
/// out by the core (`stuck_wait`): held, it is said once and nothing stops.
fn watch_threads() {
    let turn = {
        let mut guard = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
        let watch = guard.get_or_insert_with(Watch::new);
        watch.turn(
            crate::liveness::snapshot(),
            crate::health::figures(),
            &|reason| lock(SUPERVISOR.get()?).stuck_wait(reason),
        )
    };
    let (stuck, held_ms) = match turn {
        Turn::Quiet => return,
        Turn::Held { stuck, wait_ms } => (stuck, Some(wait_ms)),
        Turn::Restart(stuck) => (stuck, None),
    };
    let thread = stuck.watched.name();
    let detail = if stuck.watched == Watched::Server {
        let failures = crate::health::figures().failures;
        format!(
            "{thread} stuck: {failures} health calls failed, {} s of silence",
            stuck.still_ticks
        )
    } else {
        format!(
            "{thread} stuck: no progress for {} s with {} waiting",
            stuck.still_ticks, stuck.waiting
        )
    };
    if let Some(wait_ms) = held_ms {
        let automations = if status().mode == Mode::Normal {
            ", the automations keep running"
        } else {
            ""
        };
        log::warn!(
            "supervisor: {detail}; no restart for {} min{automations}",
            wait_ms.div_ceil(60_000)
        );
        return;
    }
    log::warn!("supervisor: {detail}");
    last_rung_restart(stuck.reason, &detail, &mut || Ok(()));
}

/// Writes `asked` as the reason of the restart that follows (the console, an update, a restore,
/// the rollback); the caller restarts. Without a booted supervisor it does nothing.
pub fn asked_restart() {
    if let Some(supervisor) = SUPERVISOR.get() {
        lock(supervisor).asked(&mut Adapter);
    }
}

/// True when the box restarted for a lost cable since the power-on (spec 109 R8) and has not tried
/// the cable again since: the choice `auto` stays on Wi-Fi without a cable test.
pub fn cable_lost_earlier() -> bool {
    SUPERVISOR
        .get()
        .is_some_and(|supervisor| lock(supervisor).cable_lost_earlier())
}

/// The wait before the next try of the cable, for a box a lost cable put on Wi-Fi (the core's
/// `cable_retry_wait`).
pub fn cable_retry_wait() -> Option<u64> {
    lock(SUPERVISOR.get()?).cable_retry_wait()
}

/// The lost cable's restart (spec 109 R4): the engine is stopped (its files saved by its forced
/// save) and waited for at most `STOP_WAIT`, then the reason `cable-lost` is written and the box
/// restarts (not a power-on: no hotspot, no first-account window). Returns only on a box whose
/// supervisor was not booted.
pub fn cable_lost_restart(detail: &str) {
    if let Some(supervisor) = SUPERVISOR.get() {
        stop_engine();
        lock(supervisor).incident(&mut Adapter, Reason::CableLost, detail, &mut |line| {
            log::warn!("{line}")
        });
    }
}

/// As `cable_lost_restart`, for the restart that tries the cable again: the next boot runs the
/// cable test.
pub fn cable_retry_restart(detail: &str) {
    if let Some(supervisor) = SUPERVISOR.get() {
        stop_engine();
        lock(supervisor).cable_retry(&mut Adapter, detail, &mut |line| log::warn!("{line}"));
    }
}

/// Asks the engine to stop and waits for it, at most `STOP_WAIT`.
fn stop_engine() {
    const STOP_WAIT: Duration = Duration::from_secs(10);
    STOP.store(true, Ordering::SeqCst);
    let asked = Instant::now();
    while !STOPPED.load(Ordering::SeqCst) && asked.elapsed() < STOP_WAIT {
        std::thread::sleep(Duration::from_millis(100));
    }
    if !STOPPED.load(Ordering::SeqCst) {
        log::warn!("supervisor: the engine did not stop within 10 s, restarting anyway");
    }
}

/// Takes back an `asked` whose restart did not happen (a refused rollback).
pub fn cancel_asked() {
    if let Some(supervisor) = SUPERVISOR.get() {
        lock(supervisor).cancel_asked(&mut Adapter);
    }
}

/// The last rung of the engine's restart ladder, and any error that ends the engine: `save` runs
/// once, the reason is written, the box restarts. Returns when a stop was asked meanwhile (the
/// asked restart wins), and on a box whose supervisor was not booted.
pub fn last_rung_restart(
    reason: Reason,
    detail: &str,
    save: &mut dyn FnMut() -> Result<(), String>,
) {
    let Some(supervisor) = SUPERVISOR.get() else {
        return;
    };
    last_rung(
        supervisor,
        &mut Adapter,
        reason,
        detail,
        &STOP,
        save,
        &mut |line| log::error!("{line}"),
    );
}

/// Feeds the calling thread's watchdog, when it is subscribed.
#[allow(unsafe_code)]
pub fn feed() {
    if SUBSCRIBED.get() {
        // SAFETY: takes no argument; resets the timer of the calling task's subscription.
        unsafe { esp_task_wdt_reset() };
    }
}

/// Subscribes the calling task (the engine thread, the `saver` thread) to the task watchdog. An
/// error is logged and the feeds stay off.
#[allow(unsafe_code)]
pub fn subscribe() {
    // SAFETY: a null handle means the calling task; the task is not subscribed yet.
    let code = unsafe { esp_task_wdt_add(std::ptr::null_mut()) };
    if code == 0 {
        SUBSCRIBED.set(true);
    } else {
        log::error!("supervisor: cannot subscribe a thread to the watchdog (error {code})");
    }
}

/// Takes the calling task off the watchdog, before its thread ends.
#[allow(unsafe_code)]
pub fn unsubscribe() {
    if SUBSCRIBED.replace(false) {
        // SAFETY: a null handle means the calling task, which is subscribed.
        let code = unsafe { esp_task_wdt_delete(std::ptr::null_mut()) };
        if code != 0 {
            log::error!("supervisor: cannot unsubscribe a thread from the watchdog (error {code})");
        }
    }
}
