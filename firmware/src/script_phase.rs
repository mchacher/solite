//! The script phase of the image QEMU runs (feature `scripts`, spec 041 R6.2), after the engine's
//! own line (its gate, D27, is untouched: no script is loaded before it, the home's recipe
//! instances are kept stopped, spec 046). The image carries no script (spec 042 R3.10): the phase
//! reads `recipes/scripts/motion-light.js` at build time, for itself only. First it makes an
//! install (`install_step`): that file signed at boot with a throwaway key, installed through an
//! in-memory fetcher on a `recipe` thread, loaded again as at start into a home of no use, and
//! uninstalled; the thread logs `recipe: thread stack <n> of 20480 bytes never used`. On the
//! realistic home the engine just ran:
//!
//! 1. loads `motion-light`, starts the home's three kept `motion-light` instances (they were
//!    stopped for want of the recipe, as a box that has not installed it) with their own settings,
//!    and plays the scenario again (a motion event); the heap then (`heap peak` of the line below,
//!    taken before the depth script) is the figure the second gate reads, with the instances running;
//! 2. loads a script that recurses as deep as the stack limit allows and calls `get` and `order` at
//!    its deepest (`fixtures/depth-host.js`), and starts an instance of it twice: on this (the
//!    engine) thread, and on a `script` job thread, as the radio image's HTTP server runs a
//!    request that changes something (the router's frames included, `handle_stream`);
//! 3. logs `recipes: script motion-light ...` (the memory taken by the phase, the lowest free
//!    internal RAM, the two stacks), and the `scripts:` line the radio image prints.
//!
//! Then, outside that line's window, the same with `MAX_INSTANCES_PER_SCRIPT` instances (4, the most one
//! script recipe holds), to read the script's memory at the bound: `script sizes: ...`.
//!
//! `scripts/qemu.sh` fails when the line is missing, the three instances' peak (the `scripts:`
//! line's) passes 75 % of the script memory limit, the four instances' peak passes that limit, the
//! internal RAM's minimum is under 64 KB, the engine's stack keeps less than 4 KB unused, the `api`
//! thread's less than 4 KB, or the `script` thread's less than 2 KB.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ed25519_dalek::{Signer, SigningKey};
use solite_core::api::{MAX_JSON_DEPTH, Reach, Reply, Request, handle_stream};
use solite_core::backup::Pacing;
use solite_core::devices::lock;
use solite_core::engine::{self, Clocks, Doorbell, Saver, Storage};
use solite_core::home::Home;
use solite_core::radio::Radio;
use solite_core::recipes::ScriptSource;
use solite_core::recipes::install::catalogue::DEFAULT_CATALOGUE_URL;
use solite_core::recipes::install::file::{digest, signed_bytes};
use solite_core::recipes::install::{JobEnv, Op, RecipeInstalls};
use solite_core::recipes::runners::RecipeRunners;
use solite_core::recipes::script::steps::{LoadAnswer, LoadStep};
use solite_core::recipes::task::{RecipeTask, TaskClocks, TaskInbox, serve, write_wait};
use solite_core::script_phase_line;
use solite_core::update::release::{Fetched, Fetcher, Limits};
use solite_core::update::{HEADER_BYTES, Version};
use solite_core::{
    ScriptPhase,
    recipes::{MAX_INSTANCES_PER_SCRIPT, ScriptClock},
};
use solite_sim::Scenario;

use super::{
    BASE, FatStorage, MEMORY_NAME, RunStorage, SCENARIO, SCENARIO_NAME, SPEED, STACK_BYTES,
    SimTransport, WaitedClock, Watched, fill, measure, memory, wall_ms,
};
use crate::job_thread::{self, FETCH_STACK_BYTES, StackPlace};
use crate::script_alloc::StudyRuntimes;
use crate::scripts::{self, API_THREAD_STACK_BYTES, SCRIPT_THREAD_STACK_BYTES};

/// QEMU's emulated CPU runs the engine far slower than the box's (the first load of a script, which
/// takes a few ms on the box, passes 100 ms there): the scripts' time limits read a clock running
/// this many times slower, so that the phase measures memory and stacks, which do not depend on the
/// speed. The time limits themselves are tested on the Mac.
const QEMU_SLOWDOWN: u64 = 50;

const MOTION_SCRIPT: &str = "motion-light";
/// The script of the phase: read here, at build time, never carried by an image that is not this one.
const MOTION_SCRIPT_SOURCE: &str = include_str!("../../recipes/scripts/motion-light.js");
/// A script of about 32 KB (spec 053), `crates/core/tests/fixtures/scripts/big-recipe.js`: its memory
/// at the source bound, with `MAX_INSTANCES_PER_SCRIPT` instances (the `script sizes: big-recipe` line).
const BIG_SCRIPT: &str = include_str!("../../crates/core/tests/fixtures/scripts/big-recipe.js");
const DEPTH_SCRIPT: &str = include_str!("../fixtures/depth-host.js");
/// A recipe that fills its instance's book to every bound (spec 088), eight copies of it under other ids.
const BOOK_BOUNDS_SOURCE: &str =
    include_str!("../../crates/core/tests/fixtures/scripts/book-bounds.js");
/// The realistic home's zone and first light (`fixtures/recipes.json`): the depth script's slots.
const ZONE: &str = "00000191-5a5a-4a5a-9a5a-5a5a5a5a5a5a";
const LIGHT: &str = "000002ab-5a5a-4a5a-9a5a-5a5a5a5a5a5a";

/// The measuring code of spec 057, shared with `crates/core/tests/engine_layouts.rs`.
#[allow(dead_code)]
mod study {
    include!("../../crates/core/tests/fixtures/engine_study.rs");
}

const STATE_WATCH_SOURCE: &str = include_str!("../../recipes/scripts/state-watch.js");
const STATE_TRIGGER_SOURCE: &str = include_str!("../../recipes/scripts/state-trigger-light.js");

/// The engine study (spec 057): QuickJS's count after each part of the fixed cost and for the
/// three layouts of four recipes, on a `script` job thread, through the PSRAM allocator. Logs
/// `engine study: <part or layout> <bytes> (...)` lines; a failure is a line, never the run's.
fn engine_study() {
    use solite_core::recipes::script::ScriptRuntimes;
    let make = || -> Result<study::Made, String> {
        let made = StudyRuntimes.new_runtime()?;
        made.runtime.set_max_stack_size(16 * 1024);
        Ok(study::Made {
            runtime: made.runtime,
            held: made.held,
        })
    };
    let four = [
        (MOTION_SCRIPT, MOTION_SCRIPT_SOURCE),
        ("state-watch", STATE_WATCH_SOURCE),
        ("state-trigger-light", STATE_TRIGGER_SOURCE),
        (SCHEDULE_SCRIPT, SCHEDULE_SCRIPT_SOURCE),
    ];
    let mut emit = |name: &str, fig: &study::Fig| log::info!("engine study: {name} {}", fig.text());
    if let Err(e) = study::parts(&make, MOTION_SCRIPT_SOURCE, &mut emit) {
        log::warn!("engine study: parts failed: {e}");
    }
    match study::layout_runtimes(&make, &four, &mut emit) {
        Ok(notes) => log::info!("engine study: one runtime each, notes {notes:?}"),
        Err(e) => log::warn!("engine study: one runtime each failed: {e}"),
    }
    match study::layout_contexts(&make, &four, &mut emit) {
        Ok(notes) => log::info!("engine study: a context each, notes {notes:?}"),
        Err(e) => log::warn!("engine study: a context each failed: {e}"),
    }
    // The bytes the heap holds outside the runtime's own count: the heap's total less its free
    // bytes (internal RAM and PSRAM) less what the runtime's allocator counted.
    let rust_side = |made: &study::Made| -> i64 {
        let now = memory::read();
        let free = now.internal_free + now.psram.map_or(0, |p| p.free);
        let held = made
            .held
            .as_ref()
            .map_or(0, |h| h.load(std::sync::atomic::Ordering::Relaxed));
        -(free as i64) - held as i64
    };
    match study::shim_cost(&make, &rust_side) {
        Ok((first, next)) => {
            log::info!("engine study: shim first context {}", first.text());
            log::info!("engine study: shim next context {}", next.text());
        }
        Err(e) => log::warn!("engine study: shim cost failed: {e}"),
    }
    match next_context_drop(&make) {
        Ok(line) => log::info!("engine study: next context {line}"),
        Err(e) => log::warn!("engine study: next context heap drop failed: {e}"),
    }
    // The vendored QuickJS's owner bytes (spec 098, R4): the patch's own self-test, on this build.
    if rquickjs::qjs::solite_header_self_test() {
        log::info!("engine study: header self-test ok");
    } else {
        log::warn!("engine study: header self-test failed");
    }
    // The shim's compile depth (spec 098, R5): the shim and an empty recipe load under three
    // quarters of the box's 16 KB stack.
    match compiles_under(&make, SHIM_COMPILE_BYTES) {
        Ok(()) => log::info!("engine study: shim compiles under {SHIM_COMPILE_BYTES} B: ok"),
        Err(e) => {
            log::warn!("engine study: shim compiles under {SHIM_COMPILE_BYTES} B: failed: {e}")
        }
    }
}

/// Three quarters of the box's 16 KB script stack: what the shim's compile may need at most.
const SHIM_COMPILE_BYTES: usize = 12 * 1024;

/// Loads the shim and an empty recipe in a runtime held to `limit` bytes of stack.
fn compiles_under(
    make: &dyn Fn() -> Result<study::Made, String>,
    limit: usize,
) -> Result<(), String> {
    use rquickjs::context::intrinsic::{Date, Eval, Json, MapSet, Promise};
    let made = make()?;
    made.runtime.set_max_stack_size(limit);
    let ctx = rquickjs::Context::custom::<(Date, Eval, Json, MapSet, Promise)>(&made.runtime)
        .map_err(|e| format!("no context: {e}"))?;
    solite_core::recipes::script::study_install(&ctx)?;
    ctx.with(|ctx| {
        ctx.eval::<(), _>(
            "recipe({ id: 'empty', api: 1, version: '1.0.0', name: 'Empty', description: 'Empty', slots: {}, start: function () {} });",
        )
        .map_err(|e| format!("{e}"))?;
        ctx.eval::<String, _>("__solite_shim.def()")
            .map(|_| ())
            .map_err(|e| format!("{e}"))
    })
}

/// The PSRAM the heap loses for a next context of the shim against what the allocator counts for
/// it (spec 098, R4, R8): `heap drop <n> B, counted <m> B, blocks <b>`. The smallest drop of three
/// contexts made and dropped (another thread allocating during a reading only adds to it). The
/// heap's own header per block is what the drop holds beyond the count.
fn next_context_drop(make: &dyn Fn() -> Result<study::Made, String>) -> Result<String, String> {
    use rquickjs::context::intrinsic::{Date, Eval, Json, MapSet, Promise};
    let made = make()?;
    let psram = || memory::read().psram.map_or(0, |p| p.free);
    let counted = |made: &study::Made| {
        made.runtime.run_gc();
        made.held
            .as_ref()
            .map_or(0, |h| h.load(std::sync::atomic::Ordering::Relaxed))
    };
    let new_context = || -> Result<rquickjs::Context, String> {
        let ctx = rquickjs::Context::custom::<(Date, Eval, Json, MapSet, Promise)>(&made.runtime)
            .map_err(|e| format!("no context: {e}"))?;
        solite_core::recipes::script::study_install(&ctx)?;
        Ok(ctx)
    };
    let first = new_context()?;
    let mut best: Option<(usize, usize, i64)> = None;
    for _ in 0..3 {
        let before = (
            psram(),
            counted(&made),
            made.runtime.memory_usage().malloc_count,
        );
        let ctx = new_context()?;
        let after = (
            psram(),
            counted(&made),
            made.runtime.memory_usage().malloc_count,
        );
        let drop_bytes = before.0.saturating_sub(after.0);
        if best.is_none_or(|b| drop_bytes < b.0) {
            best = Some((
                drop_bytes,
                after.1.saturating_sub(before.1),
                after.2 - before.2,
            ));
        }
        drop(ctx);
        counted(&made);
    }
    drop(first);
    let (drop_bytes, count, blocks) = best.ok_or("no reading")?;
    Ok(format!(
        "heap drop {drop_bytes} B, counted {count} B, blocks {blocks}"
    ))
}

/// Plays the realistic scenario again on the home as it is, as the first run did (the radio is a
/// new simulated one; the saves are run and dropped).
fn replay(home: &Mutex<Home>, clocks: &Clocks, start: Instant) -> Result<(), String> {
    let scenario = Scenario::parse(SCENARIO, SCENARIO_NAME)?;
    let memory_file = format!("{BASE}/{MEMORY_NAME}");
    let stop = Arc::new(AtomicBool::new(false));
    let mut inner = SimTransport::for_scenario(
        &scenario,
        Some(Path::new(&memory_file)),
        SPEED,
        WaitedClock {
            waited_ms: Cell::new(0),
        },
    )?;
    inner.keep_memory_in_ram();
    inner.hold();
    let go = Arc::new(AtomicBool::new(false));
    let transport = Watched {
        inner,
        go: Arc::clone(&go),
        started: false,
        stop: Arc::clone(&stop),
    };
    let mut radio = Radio::new(transport, move || {
        u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
    });
    radio.identify().map_err(|e| format!("radio: {e}"))?;
    radio.listen().map_err(|e| format!("radio: {e}"))?;
    let mut saver = Saver::new(
        RunStorage {
            inner: FatStorage::new(),
            to_flash: Arc::new(AtomicBool::new(false)),
            dropped: Arc::new(AtomicUsize::new(0)),
        },
        wall_ms(),
    );
    go.store(true, std::sync::atomic::Ordering::SeqCst);
    engine::run(
        &mut radio,
        home,
        &mut saver,
        &mut Doorbell(scripts::inbox().clone()),
        clocks,
        &stop,
        &mut fill,
        false,
        &mut |_| {},
    )?;
    Ok(())
}

/// The version the script declares (`version: "x.y.z"`): the installed file's header must say it.
fn script_version(source: &str) -> Result<Version, String> {
    let at = source
        .find("version: \"")
        .ok_or("script phase: the script declares no version")?;
    let text = &source[at + "version: \"".len()..];
    let end = text.find('"').ok_or("script phase: bad version")?;
    Version::parse(&text[..end]).ok_or_else(|| "script phase: bad version".to_string())
}

/// The params text of each `motion-light` instance the home keeps, with their ids.
fn motion_light_instances(home: &Mutex<Home>) -> Vec<(String, String)> {
    lock(home)
        .recipes()
        .instances()
        .filter(|i| i.recipe_id == "motion-light")
        .map(|i| (i.id.to_string(), i.params.to_string()))
        .collect()
}

/// QuickJS's count `(blocks, bytes)`.
type Usage = (i64, i64);
/// What a runtime holds after every recipe was unloaded: `(beyond the base, anchor, books)`.
type AfterUnload = (usize, usize, usize);

/// The recipes' task of the phase (spec 099): its `script` thread runs from `run`'s start, and the
/// phase hands it what a program hands it: the router's tickets and the steps of a load.
struct Task {
    inbox: &'static TaskInbox,
}

impl Task {
    /// Loads a script given by `--recipe-script` (built in): logs its line, or why it was refused
    /// (a script that does not load is not the firmware's failure).
    fn load_one(
        &self,
        name: &str,
        source: &str,
        runtimes: &Arc<dyn solite_core::recipes::script::ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Option<solite_core::recipes::script::ScriptSummary> {
        let step = LoadStep::Load {
            source: source.to_string(),
            runtimes: Arc::clone(runtimes),
            clock: Arc::clone(clock),
            origin: ScriptSource::BuiltIn,
        };
        match self.inbox.run_step(step).map(LoadAnswer::script) {
            Some(Ok(summary)) => {
                log::info!(
                    "recipes: script {} {} from built in ({:.1} KB of source, {:.1} KB in its runtime)",
                    summary.id,
                    summary.version.as_deref().unwrap_or("-"),
                    summary.source_bytes as f64 / 1024.0,
                    summary.runtime_bytes as f64 / 1024.0,
                );
                Some(summary)
            }
            Some(Err(reason)) => {
                log::error!("recipes: script {name}: {reason}");
                None
            }
            None => {
                log::error!("recipes: script {name}: the recipes' task is not running");
                None
            }
        }
    }

    /// Takes a script out of the runtime, its instances stopped and kept.
    fn unload(&self, id: &str) -> bool {
        self.inbox
            .run_step(LoadStep::Unload { id: id.to_string() })
            .is_some_and(LoadAnswer::removed)
    }

    /// The enabled instances start (the boot's first unit).
    fn start_all(&self) {
        let _ = self.inbox.run_step(LoadStep::StartAll);
    }

    /// QuickJS's own count of the runtime, `(blocks, bytes)`, and what is left after every recipe was
    /// unloaded: read by the `script` thread.
    fn measure(&self) -> (Option<Usage>, Option<AfterUnload>) {
        match self.inbox.run_step(LoadStep::Measure) {
            Some(LoadAnswer::Measured {
                usage,
                after_unload,
            }) => (usage, after_unload),
            _ => (None, None),
        }
    }

    /// A write of the router, as a worker of the box does it: the router's answer, and when it is a
    /// ticket for an instance, the recipes' task's (5 s to be taken). (status, body)
    fn write(&self, home: &Mutex<Home>, method: &str, path: &str, body: &str) -> (u16, String) {
        let mut random = |bytes: &mut [u8]| fill(bytes);
        let request = Request {
            method,
            path,
            host: Some("localhost:80"),
            port: 80,
            reach: Reach::Lan {
                name: "solite",
                address: None,
            },
            content_type: Some("application/json"),
            authorization: None,
            content_length: Some(body.len() as u64),
            body: body.as_bytes(),
        };
        let reply = handle_stream(&mut lock(home), &request, wall_ms(), &mut random);
        let response = match reply {
            Reply::RecipeWrite(ticket) => self.inbox.submit_write(ticket, write_wait()),
            Reply::Whole(response) => response,
            _ => return (0, String::new()),
        };
        (response.status, response.body.unwrap_or_default())
    }
}

fn create(task: &Task, home: &Mutex<Home>, recipe: &str, params: &str) -> Result<String, String> {
    let body = format!(r#"{{"recipeId":"{recipe}","params":{params}}}"#);
    let (status, answer) = task.write(home, "POST", "/api/v1/recipe-instances", &body);
    if status != 201 {
        return Err(format!("script phase: {recipe}: {status} {answer}"));
    }
    let value: serde_json::Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
    value["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("script phase: {recipe}: no id"))
}

fn delete_all(task: &Task, home: &Mutex<Home>, recipe: &str) {
    let ids: Vec<String> = lock(home)
        .recipes()
        .instances()
        .filter(|i| i.recipe_id == recipe)
        .map(|i| i.id.to_string())
        .collect();
    for id in ids {
        let (status, answer) = task.write(
            home,
            "DELETE",
            &format!("/api/v1/recipe-instances/{id}"),
            "",
        );
        if status != 204 {
            log::warn!("script phase: delete {id}: {status} {answer}");
        }
    }
}

/// What the last instance of `recipe` logged (the depth script says how deep it went).
fn last_log(home: &Mutex<Home>, id: &str) -> String {
    lock(home)
        .recipes()
        .log(id, 1)
        .first()
        .map_or_else(String::new, |entry| entry.message.to_string())
}

/// The counters of `id`: what its runtime holds and the most it held.
fn stats_of(home: &Mutex<Home>, id: &str) -> Option<(usize, usize)> {
    lock(home)
        .script_stats()
        .into_iter()
        .find(|(name, _)| name == id)
        .map(|(_, s)| (s.held, s.peak))
}

// ---- The install step (spec 042) ----

/// The wall time the install step passes to the core: a clock that is set (the QEMU image's is not).
const INSTALL_WALL_MS: u64 = 1_795_252_323_120;
/// A recipe's address in the in-memory catalogue.
fn recipe_url(id: &str) -> String {
    format!("https://recipes.example.test/{id}.srs")
}
/// The recipes the install step installs: `motion-light` (the phase's own) and `schedule-on-off`
/// (the one with the most slots and texts, whose load once took 94 KB of the internal RAM).
/// The other recipes of the catalogue, for the eight scripts of spec 058 (`eight_scripts`): the
/// catalogue holds nine scripts with the 32 KB one, and the bound is eight loaded at once, so the
/// smallest of the catalogue (`switch-light`) is not loaded in the phase (spec 084).
const DIMMABLE_SOURCE: &str = include_str!("../../recipes/scripts/motion-light-dimmable.js");
const PRESENCE_SOURCE: &str = include_str!("../../recipes/scripts/presence-thermostat.js");
const HEATER_SOURCE: &str = include_str!("../../recipes/scripts/presence-heater.js");
const SCHEDULE_SCRIPT: &str = "schedule-on-off";
const SCHEDULE_SCRIPT_SOURCE: &str = include_str!("../../recipes/scripts/schedule-on-off.js");

/// The files of the install step, in memory: the flash is not the subject.
#[derive(Default)]
struct MemoryFiles {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
}

impl Storage for MemoryFiles {
    fn read(&self, _name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn write(
        &self,
        _name: &str,
        _next: &mut dyn FnMut() -> std::io::Result<Option<String>>,
    ) -> Result<(), String> {
        Err("the install step writes bytes only".to_string())
    }

    fn locate(&self, name: &str) -> String {
        format!("memory://{name}")
    }

    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(lock(&self.files).get(name).cloned())
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        lock(&self.files).insert(name.to_string(), bytes.to_vec());
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        lock(&self.files).remove(name);
        Ok(())
    }

    fn list(&self, folder: &str) -> Result<Vec<String>, String> {
        let prefix = format!("{folder}/");
        Ok(lock(&self.files)
            .keys()
            .filter_map(|key| key.strip_prefix(&prefix).map(str::to_string))
            .collect())
    }
}

/// The fetch adapter of the step: the catalogue and the signed file, in memory.
struct InMemory {
    catalogue: Vec<u8>,
    /// The files, by address.
    files: Vec<(String, Vec<u8>)>,
}

impl Fetcher for InMemory {
    fn get(&mut self, url: &str, _idle_ms: u64) -> Result<Fetched, String> {
        let body = |bytes: &[u8]| Fetched::Body {
            length: Some(bytes.len() as u64),
            etag: None,
            body: Box::new(Cursor::new(bytes.to_vec())),
        };
        if url == DEFAULT_CATALOGUE_URL {
            return Ok(body(&self.catalogue));
        }
        match self.files.iter().find(|(address, _)| address == url) {
            Some((_, file)) => Ok(body(file)),
            None => Ok(Fetched::Status(404)),
        }
    }
}

/// The clock and the pause of the step, on std (the box's kind).
struct StepPacing(Instant);

impl Pacing for StepPacing {
    fn now_ms(&mut self) -> u64 {
        u64::try_from(self.0.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn pause(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    fn wait_ms(&mut self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The answer's status of one recipe job on a `recipe` thread (`FETCH_STACK_BYTES`), the very
/// thread the radio image runs it on: it logs `recipe: thread stack <n> of 20480 bytes never
/// used`, which `scripts/qemu.sh` reads.
fn job(
    home: &Mutex<Home>,
    op: Op,
    files: &MemoryFiles,
    fetcher: InMemory,
    runtimes: &Arc<dyn solite_core::recipes::script::ScriptRuntimes>,
) -> Result<u16, String> {
    let ticket = lock(home)
        .recipe_ticket(op, INSTALL_WALL_MS)
        .map_err(|f| format!("script phase: install: {} {}", f.status, f.message))?;
    let runtimes = Arc::clone(runtimes);
    let ran = job_thread::run(
        c"recipe",
        FETCH_STACK_BYTES,
        StackPlace::Internal,
        move || {
            let mut fetcher = fetcher;
            let mut pacing = StepPacing(Instant::now());
            let mut env = JobEnv {
                fetcher: &mut fetcher,
                pacing: &mut pacing,
                storage: files,
                runtimes,
                clock: scripts::clock(),
                script_thread: scripts::inbox(),
                check_limits: Limits::CHECK,
                download_limits: Limits::DOWNLOAD,
            };
            let response = ticket.run(home, &mut env);
            if response.status >= 300 {
                log::error!(
                    "script phase: install: {} {}",
                    response.status,
                    response.body.as_deref().unwrap_or("")
                );
            }
            response.status
        },
    )?;
    ran.ok_or_else(|| "script phase: the recipe thread panicked".to_string())
}

/// Installs `motion-light` and `schedule-on-off`, signed now with a key made from the ESP32's
/// random numbers (no key in any file), from an in-memory catalogue that lists both, on a `recipe`
/// thread; loads each again as the start does, into a home of no use; uninstalls them. Logs
/// `script phase: install <id>: internal RAM dip <n> KB` for each (the lowest free internal RAM
/// below what was free before its install) and `script phase: install 200, boot load ok,
/// uninstall 200`. The home is left as it was: the script phase's own measures follow.
#[allow(unsafe_code)]
// Never inlined (spec 095): fat LTO put its locals (about 6.8 KB, measured in the ELF) into the
// frame of `run`, which stays on the engine thread's stack under the depth script below: the
// script at its stack limit then overran the thread's 32 KB into the heap.
#[inline(never)]
fn install_step(home: &Mutex<Home>) -> Result<(), String> {
    let mut seed = [0u8; 32];
    // SAFETY: `seed` is valid for writes of its length for the duration of the call.
    unsafe { esp_idf_svc::sys::esp_fill_random(seed.as_mut_ptr().cast(), seed.len()) };
    let key = SigningKey::from_bytes(&seed);
    let public_hex = hex(&key.verifying_key().to_bytes());
    let mut files_by_url = Vec::new();
    let mut entries = Vec::new();
    let mut versions = Vec::new();
    for (id, text) in [
        (MOTION_SCRIPT, MOTION_SCRIPT_SOURCE),
        (SCHEDULE_SCRIPT, SCHEDULE_SCRIPT_SOURCE),
    ] {
        let version = script_version(text)?;
        let source = text.as_bytes();
        let head = signed_bytes(
            version,
            u32::try_from(source.len()).map_err(|_| "script phase: script too large")?,
            &digest(source),
        );
        let mut file = head.to_vec();
        file.extend_from_slice(&key.sign(&head).to_bytes());
        file.extend_from_slice(source);
        debug_assert_eq!(file.len(), HEADER_BYTES + source.len());
        entries.push(format!(
            r#"{{"id":"{id}","version":"{version}","name":"Recipe","description":"The script recipe","size":{},"sha256":"{}","url":"{}"}}"#,
            file.len(),
            hex(&digest(&file)),
            recipe_url(id)
        ));
        files_by_url.push((recipe_url(id), file));
        versions.push((id, version));
    }
    let catalogue = format!(r#"{{"format":1,"recipes":[{}]}}"#, entries.join(",")).into_bytes();
    let (installs, line) =
        RecipeInstalls::from_key_text(Some(&public_hex), Arc::new(crate::memory::EspProbe));
    log::info!("script phase: {line}");
    let runtimes = scripts::runtimes();
    let files = MemoryFiles::default();
    // The home that runs is given the throwaway key for the step, and gets the real one back.
    let kept = lock(home).recipe_installs().clone();
    lock(home).set_recipe_installs(installs.clone());
    let fetcher = || InMemory {
        catalogue: catalogue.clone(),
        files: files_by_url.clone(),
    };
    let (mut installed, mut booted, mut removed) = (200, true, 200);
    for (id, version) in versions {
        // The install's own window of the lowest free internal RAM.
        measure::stop_local_minimum();
        measure::start_local_minimum();
        let free_before = memory::read().internal_free;
        let done = job(
            home,
            Op::Install {
                repo: format!("solite-recipes/{id}"),
            },
            &files,
            fetcher(),
            &runtimes,
        );
        let (lowest, _) = measure::local_minimums();
        log::info!(
            "script phase: install {id}: internal RAM dip {} KB",
            free_before.saturating_sub(lowest) / 1024
        );
        // As at start: the files read, checked again and loaded, into a home of no use.
        // On a `script`-sized thread: the engine's own stack no longer holds a script's load
        // (spec 099), and a load runs QuickJS's parser.
        let loaded = job_thread::run(
            c"script",
            SCRIPT_THREAD_STACK_BYTES,
            StackPlace::Psram,
            || {
                let mut scratch = Home::new(INSTALL_WALL_MS);
                scratch.set_recipe_installs(installs.clone());
                let mut runners = RecipeRunners::for_engine(scratch.recipes());
                let lines = scratch.load_installed_scripts(
                    &mut runners,
                    &files,
                    &runtimes,
                    &scripts::clock(),
                );
                lines
                    .iter()
                    .any(|l| l.starts_with(&format!("recipes: script {id} {version} installed")))
            },
        )?
        .unwrap_or(false);
        let gone = job(
            home,
            Op::Uninstall { id: id.to_string() },
            &files,
            fetcher(),
            &runtimes,
        );
        installed = match done {
            Ok(200) => installed,
            Ok(other) => other,
            Err(e) => {
                lock(home).set_recipe_installs(kept.clone());
                return Err(e);
            }
        };
        booted &= loaded;
        removed = match gone {
            Ok(200) => removed,
            Ok(other) => other,
            Err(e) => {
                lock(home).set_recipe_installs(kept.clone());
                return Err(e);
            }
        };
    }
    lock(home).set_recipe_installs(kept);
    log::info!(
        "script phase: install {installed}, boot load {}, uninstall {removed}",
        if booted { "ok" } else { "failed" }
    );
    if installed != 200 || !booted || removed != 200 {
        return Err("script phase: the install step failed".to_string());
    }
    Ok(())
}

/// Starts the `script` thread, the recipes' task, as the radio image does (spec 099, D124): core 1
/// below the engine, 32 KB of PSRAM. Returns once its first unit ran.
fn start_task(home: &Arc<Mutex<Home>>, clocks: &Clocks) -> Result<Task, String> {
    let runners = RecipeRunners::for_engine(lock(home).recipes());
    let mut recipes = RecipeTask::new(
        runners,
        TaskClocks {
            wall: Arc::new(wall_ms),
            mono: Arc::clone(&clocks.monotonic),
        },
        None,
    );
    let shared = Arc::clone(home);
    job_thread::spawn(
        c"script",
        SCRIPT_THREAD_STACK_BYTES,
        StackPlace::Psram,
        scripts::SCRIPT_PLACEMENT,
        move || {
            serve(
                &mut recipes,
                &*shared,
                scripts::inbox(),
                1,
                scripts::BURST_REST,
                &mut |_| scripts::note_stack(),
            );
        },
    )?;
    if !scripts::inbox().wait_started(std::time::Duration::from_secs(60)) {
        return Err("script phase: the recipes' task did not start".into());
    }
    Ok(Task {
        inbox: scripts::inbox(),
    })
}

/// A body nested to the depth guard's limit: the recipe's id, then `params` of `depth` levels.
fn nested_body(depth: usize) -> String {
    let mut params = String::new();
    for _ in 0..depth {
        params.push_str(r#"{"a":"#);
    }
    params.push('1');
    for _ in 0..depth {
        params.push('}');
    }
    format!(r#"{{"recipeId":"depth-host","params":{params}}}"#)
}

/// A probe stack for the `api` thread's measures: the stack a request needs is the same on any
/// stack, so the router's deepest write is measured on one that cannot overflow, and the gate is
/// read against the box's `api` stack (`API_THREAD_STACK_BYTES`): what it would have left.
const API_PROBE_STACK_BYTES: usize = 96 * 1024;

/// The router's handler for a request on an `api` thread (core 0, PSRAM, as the box's, on a probe
/// stack): the answer, and the bytes of stack the request used, the most the thread ever used.
fn on_api_thread<T: Send>(job: impl FnOnce() -> T + Send) -> Result<(T, usize), String> {
    let ran = job_thread::run(
        c"api",
        API_PROBE_STACK_BYTES,
        StackPlace::Psram,
        move || {
            let answer = job();
            (
                answer,
                API_PROBE_STACK_BYTES.saturating_sub(job_thread::stack_unused()),
            )
        },
    )?;
    ran.ok_or_else(|| "script phase: the api thread panicked".to_string())
}

pub fn run(
    home: &Arc<Mutex<Home>>,
    clocks: &Clocks,
    start: Instant,
    engine_before: usize,
) -> Result<(), String> {
    log::info!(
        "script phase: engine stack {} of {STACK_BYTES} bytes unused before it",
        job_thread::stack_unused()
    );
    // The recipes' task runs from here to the end of the phase: the home's recipes are its.
    let task = start_task(home, clocks)?;
    let task = &task;
    // The install step's uninstall deletes the recipe's instances (spec 042): the home's kept ones
    // are noted first and made again once the recipe is loaded.
    let kept_before = motion_light_instances(home);
    install_step(home)?;
    let runtimes = scripts::runtimes();
    let real = Arc::clone(&clocks.monotonic);
    let clock: ScriptClock = Arc::new(move || real() / QEMU_SLOWDOWN);
    // A window of its own: the monitor of the local minimum starts again.
    measure::stop_local_minimum();
    measure::start_local_minimum();
    let mut lows = measure::Lows::new();
    let before = memory::read();
    let psram_before = before.psram.map_or(0, |p| p.free);

    let file = format!("{MOTION_SCRIPT}.js");
    let began = Instant::now();
    let summary = task
        .load_one(&file, MOTION_SCRIPT_SOURCE, &runtimes, &clock)
        .ok_or("script phase: motion-light did not load")?;
    log::info!(
        "script phase: loaded in {} ms of QEMU's time",
        began.elapsed().as_millis()
    );

    // 1. The three kept `motion-light` instances start now that the recipe is loaded (they were
    // stopped with `Recipe not found`, as on a box that has not installed it), the scenario again.
    let mut originals = motion_light_instances(home);
    if originals.is_empty() {
        for (_, params) in &kept_before {
            create(task, home, MOTION_SCRIPT, params)?;
        }
        originals = motion_light_instances(home);
    }
    if originals.is_empty() {
        return Err("script phase: the home has no motion-light instance".into());
    }
    task.start_all();
    let stopped: Vec<String> = {
        let guard = lock(home);
        guard
            .recipes()
            .instances()
            .filter(|i| i.recipe_id == MOTION_SCRIPT && !guard.recipes().is_running(&i.id))
            .map(|i| i.id.to_string())
            .collect()
    };
    if !stopped.is_empty() {
        let why = stopped
            .first()
            .map(|id| last_log(home, id))
            .unwrap_or_default();
        return Err(format!(
            "script phase: {} kept instance(s) did not start: {why}",
            stopped.len()
        ));
    }
    replay(home, clocks, start)?;
    let (held3, peak3) = stats_of(home, MOTION_SCRIPT).ok_or("script phase: no counters")?;
    // The home with `motion-light` loaded and its three instances running, the scenario replayed:
    // the figure the script phase's gate reads (free before the engine started minus the lowest
    // free of the phase so far; the depth script and the `script` thread's stack come after it).
    lows.mark();
    let heap_peak = engine_before.saturating_sub(lows.total);
    for line in scripts::lines_of(&lock(home)) {
        log::info!("{line}");
    }

    // 2. The deep recursion, as the box runs a create (spec 099): the router on an `api` thread
    // gives back the ticket of the write, the recipes' task (the `script` thread) starts the
    // instance, the script recursing to the stack limit and calling the engine at its deepest.
    let depth_params = format!(r#"{{"zone":"{ZONE}","lights":["{LIGHT}"]}}"#);
    task.load_one("depth-host.js", DEPTH_SCRIPT, &runtimes, &clock)
        .ok_or("script phase: depth-host did not load")?;
    let body = format!(r#"{{"recipeId":"depth-host","params":{depth_params}}}"#);
    let request = |body: &str| -> (String, usize) { (body.to_string(), body.len()) };
    let (text, length) = request(&body);
    let (reply, api_create_used) = on_api_thread(|| {
        let mut random = |bytes: &mut [u8]| fill(bytes);
        let request = Request {
            method: "POST",
            path: "/api/v1/recipe-instances",
            host: Some("localhost:80"),
            port: 80,
            reach: Reach::Lan {
                name: "solite",
                address: None,
            },
            content_type: Some("application/json"),
            authorization: None,
            content_length: Some(length as u64),
            body: text.as_bytes(),
        };
        handle_stream(&mut lock(home), &request, wall_ms(), &mut random)
    })?;
    let status = match reply {
        Reply::RecipeWrite(ticket) => task.inbox.submit_write(ticket, write_wait()).status,
        Reply::Whole(response) => response.status,
        _ => 0,
    };
    // A second round trip: the `script` thread's loop turns once more, recording its stack.
    let _ = task.write(
        home,
        "DELETE",
        "/api/v1/recipe-instances/00000000-0000-4000-8000-000000000000",
        "",
    );
    let script_unused = scripts::script_stack().map_or(0, |(unused, _)| unused);
    let id = lock(home)
        .recipes()
        .instances()
        .find(|i| i.recipe_id == "depth-host")
        .map(|i| i.id.to_string())
        .unwrap_or_default();
    log::info!(
        "script phase: script thread, POST status {status}, {}",
        last_log(home, &id)
    );
    delete_all(task, home, "depth-host");
    // The deepest body the router admits (the depth guard's limit, spec 099), on the `api` thread: the
    // parse and the drop of the tree both recurse. The outer object is one level of the limit.
    let nested = nested_body(MAX_JSON_DEPTH - 1);
    let (nested_status, api_nested_used) = on_api_thread(|| {
        let mut random = |bytes: &mut [u8]| fill(bytes);
        let request = Request {
            method: "POST",
            path: "/api/v1/recipe-instances",
            host: Some("localhost:80"),
            port: 80,
            reach: Reach::Lan {
                name: "solite",
                address: None,
            },
            content_type: Some("application/json"),
            authorization: None,
            content_length: Some(nested.len() as u64),
            body: nested.as_bytes(),
        };
        match handle_stream(&mut lock(home), &request, wall_ms(), &mut random) {
            Reply::RecipeWrite(ticket) => {
                drop(ticket);
                202
            }
            Reply::Whole(response) => response.status,
            _ => 0,
        }
    })?;
    // What the box's `api` stack would have left after the deepest of the two.
    let api_used = api_create_used.max(api_nested_used);
    let api_unused = API_THREAD_STACK_BYTES.saturating_sub(api_used);
    log::info!(
        "script phase: api thread, POST status {status}, nested body status {nested_status}, create used {api_create_used} bytes, nested body {api_nested_used} bytes, of the {API_THREAD_STACK_BYTES} of the box's stack {api_unused} unused"
    );
    // The engine thread ran the realistic scenario and the replays, no script: its stack's mark.
    let engine_unused = job_thread::stack_unused();

    // 3. The line.
    lows.mark();
    let now = memory::read();
    let phase = ScriptPhase {
        source: summary.source_bytes,
        psram_used: psram_before.saturating_sub(now.psram.map_or(0, |p| p.free)),
        psram_peak: psram_before.saturating_sub(lows.psram),
        heap_peak,
        internal_used: before.internal_free.saturating_sub(now.internal_free),
        internal_min: lows.internal,
        engine_stack: (engine_unused, STACK_BYTES),
        script_stack: (script_unused, SCRIPT_THREAD_STACK_BYTES),
        api_stack: (api_unused, API_THREAD_STACK_BYTES),
    };
    log::info!("{}", script_phase_line(MOTION_SCRIPT, &phase));

    // The engine study (spec 057), on a `script` thread: before the last line the run waits for.
    if let Err(e) = job_thread::run_borrowed(
        c"script",
        SCRIPT_THREAD_STACK_BYTES,
        StackPlace::Psram,
        &mut engine_study,
    ) {
        log::warn!("engine study: {e}");
    }

    // 4. Each script at its bound of `MAX_INSTANCES_PER_SCRIPT` instances (4, the most one script
    // recipe holds), in one replay of the scenario (spec 076, D103; two replays before): four
    // `motion-light` instances, and a script at the source bound (32 KB) with as many, a third
    // script recipe beside `motion-light` and the depth script. Each share is counted to its own
    // recipe, so the two read as they did apart; `qemu.sh` holds both under the share.
    delete_all(task, home, MOTION_SCRIPT);
    for i in 0..MAX_INSTANCES_PER_SCRIPT {
        let (_, params) = &originals[i % originals.len()];
        create(task, home, MOTION_SCRIPT, params)?;
    }
    let big = task
        .load_one("big-recipe.js", BIG_SCRIPT, &runtimes, &clock)
        .ok_or("script phase: big-recipe did not load")?;
    for i in 0..MAX_INSTANCES_PER_SCRIPT {
        let (_, params) = &originals[i % originals.len()];
        create(task, home, "big-recipe", params)?;
    }
    replay(home, clocks, start)?;
    let (held_max, peak_max) = stats_of(home, MOTION_SCRIPT).ok_or("script phase: no counters")?;
    log::info!(
        "script sizes: {MOTION_SCRIPT} loaded {} B, 3 instances {held3} B (peak {peak3} B), {MAX_INSTANCES_PER_SCRIPT} instances {held_max} B (peak {peak_max} B)",
        summary.runtime_bytes,
    );
    for line in scripts::lines_of(&lock(home)) {
        log::info!("{line}");
    }
    let (held_big, peak_big) = stats_of(home, "big-recipe").ok_or("script phase: no counters")?;
    log::info!(
        "script sizes: big-recipe {} B of source, loaded {} B, {MAX_INSTANCES_PER_SCRIPT} instances {held_big} B (peak {peak_big} B)",
        big.source_bytes,
        big.runtime_bytes,
    );

    // 5. Eight scripts in the engine's one runtime (spec 058): seven of the catalogue's eight and the
    // 32 KB script, the 32 KB script with its 4 instances and `motion-light` with 1 (its four are gone).
    delete_all(task, home, MOTION_SCRIPT);
    eight_scripts(task, home, clocks, start, &runtimes, &clock, &originals)
}

/// A device announced, identified and configured as a radio would, and an equipment of `kind` made
/// from it through the API, in the realistic home's zone; its id.
fn synthetic(
    home: &Mutex<Home>,
    last: u8,
    manufacturer: &str,
    model: &str,
    clusters: &[u16],
    name: &str,
    kind: &str,
) -> Result<String, String> {
    let eui = [0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, last];
    let source = format!("0x00124b00123456{last:02x}");
    let device = {
        let mut guard = lock(home);
        let now = wall_ms();
        guard.devices.announced(eui, 0x8C, now);
        guard
            .devices
            .identified(eui, Some(manufacturer), Some(model), now, &mut fill)
            .map_err(|e| format!("script phase: {model}: {e}"))?;
        guard
            .devices
            .reporting_configured(eui, clusters, now, &mut fill)
            .map_err(|e| format!("script phase: {model}: {e}"))?;
        guard
            .devices
            .list()
            .iter()
            .find(|d| *d.device.source_device_id == *source)
            .map(|d| d.device.id.to_string())
            .ok_or_else(|| format!("script phase: {model}: the device is not listed"))?
    };
    let body = format!(
        r#"{{"name":"{name}","type":"{kind}","zoneId":"{ZONE}","deviceIds":["{device}"]}}"#
    );
    let mut random = |bytes: &mut [u8]| fill(bytes);
    let request = Request {
        method: "POST",
        path: "/api/v1/equipments",
        host: Some("localhost:80"),
        port: 80,
        reach: Reach::Lan {
            name: "solite",
            address: None,
        },
        content_type: Some("application/json"),
        authorization: None,
        content_length: Some(body.len() as u64),
        body: body.as_bytes(),
    };
    match handle_stream(&mut lock(home), &request, wall_ms(), &mut random) {
        Reply::Whole(response) if response.status == 201 => {
            let value: serde_json::Value =
                serde_json::from_str(response.body.as_deref().unwrap_or("null"))
                    .map_err(|e| e.to_string())?;
            value["id"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("script phase: {name}: no id"))
        }
        Reply::Whole(response) => Err(format!(
            "script phase: equipment {name}: {} {:?}",
            response.status, response.body
        )),
        _ => Err(format!("script phase: equipment {name}: no answer")),
    }
}

/// The eight scripts of spec 058 loaded together in the home's runtime, each share and the runtime's
/// total logged (`script phase: 8 scripts ...`), with the lowest free internal RAM while they load
/// and run, the PSRAM they take, and the room they leave above them, against the room before spec
/// 098 (R6).
fn eight_scripts(
    task: &Task,
    home: &Mutex<Home>,
    clocks: &Clocks,
    start: Instant,
    runtimes: &Arc<dyn solite_core::recipes::script::ScriptRuntimes>,
    clock: &ScriptClock,
    originals: &[(String, String)],
) -> Result<(), String> {
    task.unload("depth-host");
    measure::stop_local_minimum();
    measure::start_local_minimum();
    let internal_before = memory::read().internal_free;
    let psram_before = memory::read().psram.map_or(0, |p| p.free);
    let blocks_before = task.measure().0.map_or(0, |(blocks, _)| blocks);
    for (name, source) in [
        ("motion-light.js", MOTION_SCRIPT_SOURCE),
        ("state-watch.js", STATE_WATCH_SOURCE),
        ("state-trigger-light.js", STATE_TRIGGER_SOURCE),
        ("schedule-on-off.js", SCHEDULE_SCRIPT_SOURCE),
        ("motion-light-dimmable.js", DIMMABLE_SOURCE),
        ("presence-thermostat.js", PRESENCE_SOURCE),
        ("presence-heater.js", HEATER_SOURCE),
    ] {
        // `motion-light` may still be loaded: a second load is refused, which is fine.
        if lock(home)
            .recipes()
            .recipe_info(&name.replace(".js", ""))
            .is_some()
        {
            continue;
        }
        task.load_one(name, source, runtimes, clock)
            .ok_or_else(|| format!("script phase: {name} did not load"))?;
    }
    // One instance of each of the other recipes, on synthetic equipments made here (a gate, a
    // thermostat, a dimmable lamp, a heater): the realistic home has none of them.
    let gate = synthetic(
        home,
        0x71,
        "SONOFF",
        "ZBMINIR2",
        &[0x0006],
        "Gate",
        "switch",
    )?;
    let thermostat = synthetic(
        home,
        0x72,
        "TEST",
        "THM01",
        &[0x0201],
        "Thermostat",
        "thermostat",
    )?;
    let lamp = synthetic(
        home,
        0x73,
        "TEST",
        "DIM01",
        &[0x0006, 0x0008],
        "Lamp",
        "light_dimmable",
    )?;
    let heater = synthetic(
        home,
        0x74,
        "SONOFF",
        "ZBMINIR2",
        &[0x0006],
        "Heater",
        "heater",
    )?;
    let instances = [
        (MOTION_SCRIPT, originals[0].1.clone()),
        (
            "state-watch",
            format!(
                r#"{{"zone":"{ZONE}","equipment":"{gate}","dataKey":"state","watchValue":"true"}}"#
            ),
        ),
        (
            "state-trigger-light",
            format!(
                r#"{{"zone":"{ZONE}","trigger":"{gate}","stateValue":"true","lights":["{LIGHT}"]}}"#
            ),
        ),
        (
            "schedule-on-off",
            format!(
                r#"{{"zone":"{ZONE}","equipments":["{LIGHT}"],"slot1_start_time":"08:00","slot1_end_time":"09:00"}}"#
            ),
        ),
        (
            "motion-light-dimmable",
            format!(r#"{{"zone":"{ZONE}","lights":["{lamp}"]}}"#),
        ),
        (
            "presence-thermostat",
            format!(
                r#"{{"zone":"{ZONE}","thermostat":"{thermostat}","comfortTemp":21,"ecoTemp":17,"timeout":"10m"}}"#
            ),
        ),
        (
            "presence-heater",
            format!(r#"{{"zone":"{ZONE}","heaters":["{heater}"],"timeout":"10m"}}"#),
        ),
    ];
    for (recipe, params) in &instances {
        create(task, home, recipe, params)?;
    }
    replay(home, clocks, start)?;
    let (lowest, _) = measure::local_minimums();
    // Read on the `script` thread before the home is held: the task needs the lock for each unit,
    // and a step the phase waits for under the lock would wait for it for good.
    let (usage, _) = task.measure();
    let guard = lock(home);
    let stats = guard.script_stats();
    let (total, limit) = guard
        .recipes()
        .script_runtime_figures()
        .ok_or("script phase: no runtime")?;
    let blocks = usage.map_or(0, |(blocks, _)| blocks);
    let shares: Vec<String> = stats
        .iter()
        .map(|(id, s)| format!("{id}={} B ({} instances)", s.held, s.instances))
        .collect();
    log::info!(
        "script phase: 8 scripts {} loaded, runtime {total} B of {limit} B, shares {}",
        stats.len(),
        shares.join(", ")
    );
    // The install rule's criterion (spec 088, R9): the last of the eight is admitted when the
    // runtime without it held at most the limit less the admission room; the smallest share is the
    // strictest test of it (the largest runtime it can leave).
    let smallest = stats.iter().map(|(_, s)| s.held).min().unwrap_or(0);
    log::info!(
        "script phase: admission runtime - smallest share {} B, limit - 160 KB {} B",
        total.saturating_sub(smallest),
        limit.saturating_sub(solite_core::recipes::SCRIPT_ADMISSION_ROOM)
    );
    log::info!(
        "script phase: 8 scripts internal RAM {} KB free at the lowest ({} KB dip)",
        lowest / 1024,
        internal_before.saturating_sub(lowest) / 1024
    );
    log::info!(
        "script phase: 8 scripts psram free drop {} B, blocks {}",
        psram_before.saturating_sub(memory::read().psram.map_or(0, |p| p.free)),
        blocks - blocks_before
    );
    // The room above the 8 scripts, counted honestly (spec 098, R6): the heap's own block header
    // is in the count now (`HEAP_BLOCK_OVERHEAD` a block) and the books are inside the limit.
    // The room before is a constant measured at the spec's step 1, never recomputed from this run
    // (a figure taken from the same run could not fail). It is taken at the limit of this run: a
    // limit lowered on purpose (spec 111, D139) lowers the room by the same bytes, and the gate
    // still fails when the eight scripts themselves take more.
    log::info!(
        "script phase: room above the 8 scripts {} B, honest before {} B",
        limit.saturating_sub(total),
        room_before_at(limit)
    );
    log::info!(
        "script phase: runtime anchor (the empty context kept first) {} B",
        guard.recipes().script_anchor_bytes().unwrap_or(0)
    );
    let ids: Vec<String> = stats.iter().map(|(id, _)| id.clone()).collect();
    drop(guard);
    books_at_every_bound(task, home, runtimes, clock, &ids)?;
    Ok(())
}

/// The room above the 8 scripts before spec 098, the heap's headers counted as they are now: the
/// figure the room line of the QEMU log printed on 2026-12-02 at main's code (spec 098's plan step
/// 1), 171,880 B. The parts that log gave (798,720 B of limit, 595,796 B of runtime, 7,442 blocks of
/// 4 bytes) add up to 173,156 B: the 1,276 B between them are not explained, and the gate keeps the
/// lower, measured figure (the stricter baseline would be the higher one; the gate's margin is
/// larger than the gap).
const ROOM_BEFORE_SPEC_098: usize = 171_880;

/// The script memory limit of the run that measured `ROOM_BEFORE_SPEC_098` (798,720 B).
const LIMIT_AT_SPEC_098: usize = 798_720;

/// The room before spec 098 at another limit: the same runtime, so the room moves with the limit.
fn room_before_at(limit: usize) -> usize {
    (ROOM_BEFORE_SPEC_098 + limit).saturating_sub(LIMIT_AT_SPEC_098)
}

/// The books of 16 instances at every bound of the script API (spec 088): the 8 scripts go, 8 copies
/// of `book-bounds.js` take their places with 2 instances each, and the internal RAM's lowest is
/// read with the books full (their blocks of 512 bytes or less are internal RAM).
fn books_at_every_bound(
    task: &Task,
    home: &Mutex<Home>,
    runtimes: &Arc<dyn solite_core::recipes::script::ScriptRuntimes>,
    clock: &ScriptClock,
    ids: &[String],
) -> Result<(), String> {
    for id in ids {
        delete_all(task, home, id);
        task.unload(id);
    }
    // Everything returned (spec 098, R8): once every recipe is unloaded, its instances stopped
    // first, the runtime holds the empty context kept first and nothing more, no book is charged,
    // and no block was freed under an owner nobody was given.
    let (beyond, anchor, books) = task.measure().1.ok_or("script phase: no runtime")?;
    log::info!(
        "script phase: after unload runtime {beyond} B, anchor {anchor} B, books {books} B, foreign owners {}",
        crate::script_alloc::foreign_owner_frees()
    );
    measure::stop_local_minimum();
    measure::start_local_minimum();
    let internal_before = memory::read().internal_free;
    let params = format!(r#"{{"zone":"{ZONE}","light":"{LIGHT}","fill":true}}"#);
    for k in 0..8 {
        let id = format!("book-bounds-{k}");
        let source = BOOK_BOUNDS_SOURCE.replace("id: \"book-bounds\"", &format!("id: \"{id}\""));
        task.load_one(&format!("{id}.js"), &source, runtimes, clock)
            .ok_or_else(|| format!("script phase: {id} did not load"))?;
        for _ in 0..2 {
            create(task, home, &id, &params)?;
        }
    }
    let (lowest, _) = measure::local_minimums();
    log::info!(
        "script phase: books of 16 instances at every bound internal RAM {} KB free at the lowest ({} KB dip)",
        lowest / 1024,
        internal_before.saturating_sub(lowest) / 1024
    );
    Ok(())
}
