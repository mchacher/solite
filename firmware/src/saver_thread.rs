//! The `saver` thread (spec 083): the periodic saves of the radio image run here, not in the
//! engine's loop, so the loop keeps reading the radio while a file is written (a save costs about
//! a second on the box, whatever its size). The engine's `Saver` is shared behind a mutex: this
//! thread ticks it every 200 ms until its stop flag is set; the stop, the last rung and the radio
//! ladder lock it too (`with_saver`, bounded). The thread is on the task watchdog, with its own
//! subscription; its stack is 12 KB in internal RAM, as it reads and writes the flash (D59), and
//! it is pinned to core 0 with the API workers. The decisions of what to write and when are the
//! core's `Saver`, tested on the Mac; this file gives it a thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use solite_core::engine::{LoadMeter, Saver};
use solite_core::home::Home;

use crate::job_thread::stack_unused;
use crate::radio_engine::wall_ms;
use crate::storage::FatStorage;
use crate::supervisor;

/// The engine's saver, shared with the `saver` thread.
pub type SharedSaver = Arc<Mutex<Saver<FatStorage>>>;

/// The thread's stack, in bytes, in internal RAM, made once and never freed.
pub const STACK_BYTES: usize = 12 * 1024;
/// The wait between two ticks.
const TICK: Duration = Duration::from_millis(200);
/// The stack's high-water mark is logged this often, and at the stop.
const STACK_LINE_EVERY: Duration = Duration::from_secs(60 * 60);
/// The most a caller waits for the saver while a tick is written (a tick writes every file due,
/// about a second each, 3.8 s for the largest): under the 20 s watchdog of the waiting thread,
/// which is fed while it waits.
const LOCK_WAIT: Duration = Duration::from_secs(15);
/// The most the stop waits for the thread to end: the tick in progress (the files then due).
const STOP_WAIT: Duration = Duration::from_secs(10);

/// The logged answer of a caller that did not get the saver in `LOCK_WAIT`.
const BUSY_LINE: &str = "saver: busy, going on without the save";

/// The thread, and the flag that ends it.
pub struct SaverThread {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

/// Starts the `saver` thread: it ticks `saver` against `home` every 200 ms and records each tick's
/// time as the `save` figure of `load`. `Err` when the thread cannot start.
pub fn spawn(
    saver: SharedSaver,
    home: Arc<Mutex<Home>>,
    load: &'static LoadMeter,
) -> Result<SaverThread, String> {
    let configured = ThreadSpawnConfiguration {
        name: Some(c"saver"),
        stack_size: STACK_BYTES,
        pin_to_core: Some(Core::Core0),
        stack_alloc_caps: MallocCap::Internal | MallocCap::Cap8bit,
        ..Default::default()
    }
    .set();
    if let Err(e) = configured {
        return Err(format!("saver: cannot configure its thread: {e}"));
    }
    let stop = Arc::new(AtomicBool::new(false));
    let ends = Arc::clone(&stop);
    let spawned = std::thread::Builder::new()
        .name("saver".into())
        .stack_size(STACK_BYTES)
        .spawn(move || body(&saver, &home, load, &ends));
    // Threads started later get the default configuration again.
    let _ = ThreadSpawnConfiguration::default().set();
    spawned
        .map(|handle| SaverThread { stop, handle })
        .map_err(|e| format!("saver: cannot start its thread: {e}"))
}

impl SaverThread {
    /// Asks the thread to end and waits for it (at most the tick in progress, `STOP_WAIT` at the
    /// outside), feeding the calling thread's watchdog. True when it ended.
    pub fn stop(self) -> bool {
        self.stop.store(true, Ordering::SeqCst);
        let asked = Instant::now();
        while !self.handle.is_finished() && asked.elapsed() < STOP_WAIT {
            supervisor::feed();
            std::thread::sleep(Duration::from_millis(20));
        }
        if self.handle.is_finished() {
            let _ = self.handle.join();
            true
        } else {
            log::warn!("saver: did not end within {} s", STOP_WAIT.as_secs());
            false
        }
    }
}

/// The thread's body: subscribed to the task watchdog, it feeds it at each tick and before each
/// file, and unsubscribes before it ends.
fn body(saver: &SharedSaver, home: &Mutex<Home>, load: &LoadMeter, stop: &AtomicBool) {
    supervisor::subscribe();
    let mut logged = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        supervisor::feed();
        let started = Instant::now();
        // A tick that is not a stop never returns an error: a failed write is logged and tried
        // again at its retry time.
        let result = with_feed(saver, |saver| saver.tick(home, wall_ms(), false));
        load.record_save(started.elapsed());
        if let Err(e) = result {
            log::warn!("{e}");
        }
        if logged.elapsed() >= STACK_LINE_EVERY {
            logged = Instant::now();
            log::info!("{}", stack_line());
        }
        std::thread::sleep(TICK);
    }
    log::info!("{}", stack_line());
    supervisor::unsubscribe();
}

fn stack_line() -> String {
    format!(
        "saver: thread stack {} of {STACK_BYTES} bytes never used",
        stack_unused()
    )
}

/// Runs `job` on the shared saver, waiting for it at most `LOCK_WAIT` (a tick in progress): past
/// that, the busy line is the error and `job` did not run, as the supervisor does for a stuck
/// thread. Feeds the calling thread's watchdog while it waits.
pub fn with_saver<T>(
    saver: &SharedSaver,
    job: impl FnOnce(&mut Saver<FatStorage>) -> T,
) -> Result<T, String> {
    let started = Instant::now();
    loop {
        match saver.try_lock() {
            Ok(mut guard) => return Ok(job(&mut guard)),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(job(&mut poisoned.into_inner())),
            Err(TryLockError::WouldBlock) => {}
        }
        if started.elapsed() >= LOCK_WAIT {
            return Err(BUSY_LINE.to_string());
        }
        supervisor::feed();
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs `job` on the shared saver, waiting for it as long as it takes (the other holder is the
/// stop, the last rung or the ladder, each bounded) and feeding the calling thread's watchdog
/// meanwhile, so the thread is never unfed for more than one file.
fn with_feed<T>(saver: &SharedSaver, job: impl FnOnce(&mut Saver<FatStorage>) -> T) -> T {
    loop {
        match saver.try_lock() {
            Ok(mut guard) => return job(&mut guard),
            Err(TryLockError::Poisoned(poisoned)) => return job(&mut poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => {}
        }
        supervisor::feed();
        std::thread::sleep(Duration::from_millis(20));
    }
}
