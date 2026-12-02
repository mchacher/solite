//! Script recipes on the firmware (feature `scripts`, spec 041, 042): no script is built into any
//! image; the installed files of `scripts/` are loaded when the engine starts (or when the safe mode
//! starts, where each is shown refused), each logging `recipes: script <id> <version> installed
//! (<KB> KB of source, <KB> KB in its runtime)`; and the `scripts:` lines printed with each
//! `heap:` line of the radio image (R6.3). The runtimes live in PSRAM (`script_alloc.rs`).

#[cfg(feature = "radio")]
use std::sync::Mutex;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use solite_core::home::Home;
use solite_core::recipes::ScriptClock;
use solite_core::recipes::script::ScriptRuntimes;
use solite_core::scripts_lines;

use crate::script_alloc::EspRuntimes;

/// The recipe key of this build (spec 042 R1.5): 64 hexadecimal characters, or absent.
#[cfg(feature = "radio")]
const RECIPE_PUBLIC_KEY: Option<&str> = option_env!("SOLITE_RECIPE_PUBLIC_KEY");

/// The monotonic clock of the scripts' time limits, in milliseconds since its first reading
/// (taken at start-up): the engine's loads and the recipe jobs' share it.
pub fn monotonic_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The clock the script runtimes are given.
pub fn clock() -> ScriptClock {
    Arc::new(monotonic_ms)
}

/// The stack of the `script` thread (the recipes' task, spec 099): the JavaScript stack's 16 KB
/// (`SCRIPT_STACK_BYTES`) and the C frames of QuickJS and of the task around it. The QEMU image
/// measures it (`script_phase.rs`): its line must show at least 2 KB unused with a script at its
/// depth limit.
pub const SCRIPT_THREAD_STACK_BYTES: usize = 32 * 1024;

/// The `api` thread's stack, in PSRAM (spec 099, D124): the router's frames for the deepest write
/// and a body nested to the router's depth guard (`MAX_JSON_DEPTH`, 16 levels: 10,128 bytes
/// measured). The QEMU image measures it (`script_phase.rs`): its line must show at least 4 KB
/// unused (6,256 bytes at 16 KB).
pub const API_THREAD_STACK_BYTES: usize = 16 * 1024;

/// The core and the priority of the `script` thread (spec 099, D124): core 1 with the engine, below
/// its priority (the engine keeps ESP-IDF's default, 5), above the idle task's 0. Core 1's idle
/// task is watched (the two-core rule of 2026-11-22): the thread rests a tick after a burst.
#[cfg(any(feature = "radio", feature = "sim"))]
pub const SCRIPT_PLACEMENT: crate::job_thread::Placement = crate::job_thread::Placement {
    core: esp_idf_svc::hal::cpu::Core::Core1,
    priority: Some(2),
};

/// The rest after a burst of calls (`SCRIPT_TURN_LIMIT_MS`): one tick, 10 ms.
#[cfg(any(feature = "radio", feature = "sim"))]
pub const BURST_REST: std::time::Duration = std::time::Duration::from_millis(10);

/// The recipes' task's doorbell and mailbox, made once and shared by the engine's loop (the bell),
/// the API's workers (the writes), the `recipe` thread (the load steps) and the task itself.
pub fn inbox() -> &'static solite_core::recipes::task::TaskInbox {
    static INBOX: OnceLock<solite_core::recipes::task::TaskInbox> = OnceLock::new();
    INBOX.get_or_init(solite_core::recipes::task::TaskInbox::new)
}

/// The `script` thread's unused stack at its last turn, in bytes (its high-water mark: the least
/// it has ever left), for the `heap:` line; `usize::MAX` before it runs.
static STACK_UNUSED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);

/// Records the calling thread's stack (the `script` thread's, at each turn of its loop).
pub fn note_stack() {
    STACK_UNUSED.store(
        crate::job_thread::stack_unused(),
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// The `script` thread's least unused stack and its stack, once it has run.
pub fn script_stack() -> Option<(usize, usize)> {
    let unused = STACK_UNUSED.load(std::sync::atomic::Ordering::Relaxed);
    (unused != usize::MAX).then_some((unused, SCRIPT_THREAD_STACK_BYTES))
}

/// The runtimes every script recipe of the firmware is made from.
pub fn runtimes() -> Arc<dyn ScriptRuntimes> {
    Arc::new(EspRuntimes)
}

/// Gives the home the recipe key and the memory probe, then loads the installed files of
/// `scripts/` as the start does (spec 042 R3.7): in the order of their ids, each logged, before the
/// instances start. In the safe mode each is shown refused (`Safe mode: not loaded`). Reads the
/// storage figures last. The runners that hold the scripts are returned: the `script` thread owns
/// them from `start_task` on (spec 099).
#[cfg(feature = "radio")]
pub fn load_installed(home: &mut Home) -> solite_core::recipes::runners::RecipeRunners {
    let (mut installs, line) = solite_core::recipes::install::RecipeInstalls::from_key_text(
        RECIPE_PUBLIC_KEY,
        Arc::new(crate::memory::EspProbe),
    );
    log::info!("{line}");
    // The `recipe` thread is made once, here, before the admission is told it is kept (spec 045).
    installs.set_job_thread_kept(crate::http_server::start_recipe_thread());
    home.set_recipe_installs(installs);
    // The modes' impacts are read from their file when needed, never held (spec 071), through a
    // storage that runs each call on the permanent `impacts` thread's internal-RAM stack (D128):
    // the callers' stacks are in PSRAM.
    crate::storage::start_impacts_thread();
    home.set_impact_storage(Arc::new(crate::storage::JobStorage));
    // An installed script's source is not kept in PSRAM: its file is read again when needed, by the
    // `script` thread whose stack is in PSRAM too, so through the same permanent thread (spec 099).
    home.set_script_files(Arc::new(solite_core::recipes::script::StorageFiles(
        crate::storage::JobStorage,
    )));
    let mut runners = solite_core::recipes::runners::RecipeRunners::for_engine(home.recipes());
    let clock = clock();
    for line in home.load_installed_scripts(
        &mut runners,
        &crate::storage::FatStorage::new(),
        &runtimes(),
        &clock,
    ) {
        log::info!("{line}");
    }
    runners
}

/// Starts the `script` thread: the recipes' task (spec 099, D124), the only one that calls a
/// script, on core 1 below the engine, its stack in PSRAM. It owns `runners`, serves the writes
/// and the recipe jobs' steps of `inbox()`, and starts the enabled instances as its first unit;
/// this function returns once that unit is done, so that the interest is known before the engine's
/// first event. When the thread cannot start it is logged, the recipes do not run, the writes
/// answer 503 `Recipes busy` and the radio and the API run on.
#[cfg(feature = "radio")]
pub fn start_task(
    home: &Arc<Mutex<Home>>,
    runners: solite_core::recipes::runners::RecipeRunners,
    wall: solite_core::orders::Clock,
    mono: solite_core::orders::Clock,
    meter: &'static solite_core::engine::LoadMeter,
) {
    use solite_core::recipes::task::{RecipeTask, TaskClocks, serve};
    use solite_core::supervisor::Watched;

    let home = Arc::clone(home);
    let mut task = RecipeTask::new(runners, TaskClocks { wall, mono }, Some(meter));
    let started = crate::job_thread::spawn(
        c"script",
        SCRIPT_THREAD_STACK_BYTES,
        crate::job_thread::StackPlace::Psram,
        SCRIPT_PLACEMENT,
        move || {
            serve(&mut task, &*home, inbox(), 1, BURST_REST, &mut |busy| {
                // The test hook (`watch-hooks`): a hung thread parks at its next turn.
                crate::liveness::park_if_hung(Watched::Script);
                note_stack();
                crate::liveness::beat(Watched::Script);
                crate::liveness::script_busy(busy);
            });
        },
    );
    match started {
        Ok(()) => {
            if !inbox().wait_started(std::time::Duration::from_secs(60)) {
                log::error!("script: the recipes' task did not start its instances in 60 s");
            }
        }
        Err(e) => log::error!("script: cannot start its thread: {e}, recipes do not run"),
    }
}

/// Ends the `script` thread after the unit in progress (the engine's stop, before the last save of
/// the instances' state): waits for it a few seconds.
#[cfg(feature = "radio")]
pub fn stop_task() {
    inbox().stop();
    if !inbox().wait_ended(std::time::Duration::from_secs(5)) {
        log::warn!("script: the recipes' task did not end in 5 s");
    }
}

#[cfg(feature = "radio")]
static WATCHED: OnceLock<Arc<Mutex<Home>>> = OnceLock::new();

/// The home whose script recipes the `scripts:` lines report.
#[cfg(feature = "radio")]
pub fn watch_home(home: &Arc<Mutex<Home>>) {
    let _ = WATCHED.set(Arc::clone(home));
}

/// The `scripts:` lines, one per loaded script recipe. Nothing when the home is busy at this
/// moment (the line comes again with the next `heap:` line): the radio loop that logs them never
/// waits for the home's lock.
#[cfg(feature = "radio")]
pub fn lines() -> Vec<String> {
    let Some(home) = WATCHED.get() else {
        return Vec::new();
    };
    match home.try_lock() {
        Ok(guard) => scripts_lines(&guard.script_stats()),
        Err(_) => Vec::new(),
    }
}

/// The `scripts:` lines of a home the caller holds.
#[cfg(feature = "sim")]
pub fn lines_of(home: &Home) -> Vec<String> {
    scripts_lines(&home.script_stats())
}
