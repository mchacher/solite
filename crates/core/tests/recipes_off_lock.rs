//! Recipes never hold up the radio (spec 099, D124): the recipes' task calls a recipe with no lock
//! held, the engine's loop and the API wait at most for one short read of the home, a write of an
//! instance goes to the task and is answered when it is done (or `503 Recipes busy` when the task
//! does not take it within 5 s), and the queues of the task are bounded and counted.
//!
//! The threaded tests run the task on a thread of its own (`serve`), the engine's loop as a thread
//! that takes the lock for a batch of measures as `engine::run` does, and time what each waits.
//! They run one at a time (`SERIAL`): their bounds are milliseconds.

mod support;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, drain, handle_stream};
use solite_core::devices::lock;
use solite_core::engine::{Doorbell, LoadMeter, LoopRecipes};
use solite_core::home::Home;
use solite_core::recipes::locked_host::HomeAccess;
use solite_core::recipes::script::SystemRuntimes;
use solite_core::recipes::script::steps::{LoadAnswer, LoadStep};
use solite_core::recipes::task::{RecipeTask, TaskClocks, TaskInbox, serve, write_wait};
use solite_core::recipes::{MAX_INSTANCES_PER_SCRIPT, ScriptClock, ScriptSource};
use support::*;

const SLOW_190: &str = include_str!("fixtures/scripts/slow-190.js");
const LOOP_200: &str = include_str!("fixtures/scripts/loop-200.js");
const READS_190: &str = include_str!("fixtures/scripts/reads-190.js");
const COUNT_STATE: &str = include_str!("fixtures/scripts/count-state.js");
const SPEED_TIMER: &str = include_str!("fixtures/scripts/speed-timer.js");

/// How many turns of `source`'s loop (the word `word`) make one call take about `target` ms on this
/// machine now: `Date` is pinned inside a call, so the time is spent by counting. One call of `PROBE`
/// turns is timed and the count scaled. Measured again by each test, under the load of its own
/// moment: a count found once for the whole run gave calls of a third or three times the target on a
/// loaded machine (CI runners, `validate.sh` runs three test binaries at a time), so a test read
/// "during the call" after it had ended, or the call met its 200 ms limit.
fn busy_count(source: &str, id: &str, word: &str, target: f64) -> usize {
    const PROBE: usize = 100_000;
    let mut rig = Rig::new();
    rig.garage();
    let text = source
        .replace(word, &PROBE.to_string())
        .replace(&format!("id: \"{id}\""), &format!("id: \"{id}-0\""));
    rig.home
        .load_installed_script_recipe(
            rig.task.runners_mut(),
            &text,
            solite_core::update::Version::new(1, 0, 0),
            Arc::new(SystemRuntimes),
            calibrated_clock(),
        )
        .unwrap();
    let (status, body) = rig.post(
        "/api/v1/recipe-instances",
        json!({"recipeId": format!("{id}-0"), "params": {"zone": ROOT}}),
    );
    assert_eq!(status, 201, "{body}");
    let began = Instant::now();
    rig.report(&motion(PIR, true));
    let ms = began.elapsed().as_secs_f64() * 1000.0;
    ((PROBE as f64) * target / ms.max(0.5)) as usize
}

/// The slow script, its count measured now for calls of about 60 ms.
fn slow() -> String {
    SLOW_190.replace(
        "ITERATIONS",
        &busy_count(SLOW_190, "slow-190", "ITERATIONS", 60.0).to_string(),
    )
}

/// The reading script, its count measured now. The reads are slower with the engine taking the
/// lock too: a fraction of the time, still longer than the 10 ms between two engine turns, so that a
/// call runs across turns (checked by the test).
fn reading() -> String {
    READS_190.replace(
        "READS",
        &busy_count(READS_190, "reads-190", "READS", 15.0).to_string(),
    )
}

/// The timing tests share the machine: one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ---- The program's side: the home in a mutex, the task on its thread ----

/// The real clocks of a program: wall and monotonic, in milliseconds.
fn real_clocks() -> TaskClocks {
    let start = Instant::now();
    TaskClocks {
        wall: Arc::new(|| {
            u64::try_from(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis()),
            )
            .unwrap_or(0)
        }),
        mono: Arc::new(move || u64::try_from(start.elapsed().as_millis()).unwrap_or(0)),
    }
}

fn real_script_clock() -> ScriptClock {
    let start = Instant::now();
    Arc::new(move || u64::try_from(start.elapsed().as_millis()).unwrap_or(0))
}

/// The engine's clock the calibrated scripts (`slow`, `reading`) run on: a sixteenth of the real
/// time. Their call limit of 200 ms of this clock is then 3.2 s of real time, so a call slowed by a
/// loaded machine is not stopped (the reads, each waiting for the lock between the engine's turns,
/// went past 800 ms with every core busy): these tests are about who waits for a call, not about the
/// limit. The looping recipes keep the real clock, their test is the limit.
fn calibrated_clock() -> ScriptClock {
    let start = Instant::now();
    Arc::new(move || u64::try_from(start.elapsed().as_millis() / 16).unwrap_or(0))
}

/// The task of a rig, the runners the rig loaded, on real clocks.
fn live_task(rig: &mut Rig, meter: &'static LoadMeter) -> RecipeTask {
    let runners = std::mem::replace(
        &mut rig.task,
        task_for(&Home::new(T0), &Arc::default(), &Arc::default()),
    )
    .into_runners();
    RecipeTask::new(runners, real_clocks(), Some(meter))
}

/// A program: the home in a mutex and the recipes' task serving it on a thread.
struct Live {
    home: Arc<Mutex<Home>>,
    inbox: TaskInbox,
    meter: &'static LoadMeter,
    thread: Option<JoinHandle<()>>,
}

impl Live {
    /// Starts the task over the home of `rig` (its scripts loaded with `real_script_clock`); the
    /// first unit, the start of the enabled instances, has run when this returns.
    fn start(rig: Rig) -> Live {
        Live::start_with(rig, |_| {})
    }

    /// The same with a hook called at each turn of the task's loop (busy or not).
    fn start_with(mut rig: Rig, mut hook: impl FnMut(bool) + Send + 'static) -> Live {
        let meter: &'static LoadMeter = Box::leak(Box::new(LoadMeter::new()));
        let mut task = live_task(&mut rig, meter);
        let home = Arc::new(Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0))));
        let inbox = TaskInbox::new();
        let thread = {
            let (home, inbox) = (Arc::clone(&home), inbox.clone());
            thread::Builder::new()
                .name("recipes".into())
                .stack_size(8 * 1024 * 1024)
                .spawn(move || {
                    serve(
                        &mut task,
                        &*home,
                        &inbox,
                        1,
                        Duration::from_millis(10),
                        &mut hook,
                    );
                })
                .unwrap()
        };
        assert!(
            inbox.wait_started(Duration::from_secs(10)),
            "the task starts"
        );
        Live {
            home,
            inbox,
            meter,
            thread: Some(thread),
        }
    }

    /// A request as a worker of the program answers it: the router under the lock, then the ticket
    /// of an instance write to the task (5 s to be taken), a list drained.
    fn ask(&self, method: &str, path: &str, body: &str) -> (u16, Value) {
        let request = Request {
            method,
            path,
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: body.as_bytes(),
        };
        let mut random = unique_random();
        let reply = {
            let mut guard = lock(&self.home);
            handle_stream(&mut guard, &request, now_ms(), &mut random)
        };
        let response = match reply {
            Reply::RecipeWrite(ticket) => self.inbox.submit_write(ticket, write_wait()),
            other => drain(&mut lock(&self.home), other),
        };
        let body = response
            .body
            .map_or(Value::Null, |text| serde_json::from_str(&text).unwrap());
        (response.status, body)
    }

    fn stop(&mut self) {
        self.inbox.stop();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Random bytes that differ from call to call and from thread to thread (every id is distinct).
fn unique_random() -> impl FnMut(&mut [u8]) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    |buffer: &mut [u8]| {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        buffer.fill(0x5A);
        buffer[..8].copy_from_slice(&n.to_be_bytes());
        Ok(())
    }
}

fn now_ms() -> u64 {
    real_clocks().wall.as_ref()()
}

/// What the engine's loop saw of the lock over its turns, in milliseconds.
#[derive(Debug, Default)]
struct Turns {
    wait: f64,
    held: f64,
    away: f64,
}

/// The engine's loop without a radio: `turns` batches of one motion report each, applied under the
/// lock as `engine::run` does (the measure, the zones, the tick), the doorbell rung after it, and a
/// short pause in place of the radio's poll. The longest wait for the lock, the longest hold and the
/// longest stretch between two turns.
fn engine_turns(live: &Live, turns: usize, rig_random: &mut Random) -> Turns {
    let mut seen = Turns::default();
    let mut bell = Doorbell(live.inbox.clone());
    let mut last_end: Option<Instant> = None;
    for turn in 0..turns {
        thread::sleep(Duration::from_millis(10));
        let now = now_ms();
        if let Some(end) = last_end {
            seen.away = seen.away.max(end.elapsed().as_secs_f64() * 1000.0);
        }
        let asked = Instant::now();
        let mut guard = lock(&live.home);
        let held = Instant::now();
        seen.wait = seen
            .wait
            .max(held.duration_since(asked).as_secs_f64() * 1000.0);
        guard.observe_wall(now);
        guard
            .measures(&motion(PIR, turn % 2 == 0), now, rig_random)
            .unwrap();
        guard.recompute(now);
        guard.tick(now);
        drop(guard);
        seen.held = seen.held.max(held.elapsed().as_secs_f64() * 1000.0);
        bell.after_turn(&live.home);
        last_end = Some(Instant::now());
    }
    seen
}

/// A garage rig with `recipes` copies of `source` loaded under other ids (a script recipe holds at
/// most 4 instances) and `per` instances of each, on the root zone, on the engine's clock `clock`.
fn garage_with(
    source: &str,
    id: &str,
    copies: usize,
    per: usize,
    clock: &ScriptClock,
) -> (Rig, Vec<String>) {
    let mut rig = Rig::new();
    rig.garage();
    let runtimes: Arc<dyn solite_core::recipes::script::ScriptRuntimes> = Arc::new(SystemRuntimes);
    let mut ids = Vec::new();
    for k in 0..copies {
        let name = format!("{id}-{k}");
        let text = source.replace(&format!("id: \"{id}\""), &format!("id: \"{name}\""));
        rig.home
            .load_installed_script_recipe(
                rig.task.runners_mut(),
                &text,
                solite_core::update::Version::new(1, 0, 0),
                Arc::clone(&runtimes),
                Arc::clone(clock),
            )
            .unwrap();
        for _ in 0..per {
            let (status, body) = rig.post(
                "/api/v1/recipe-instances",
                json!({"recipeId": name, "params": {"zone": ROOT}}),
            );
            assert_eq!(status, 201, "{body}");
            ids.push(body["id"].as_str().unwrap().to_string());
        }
    }
    (rig, ids)
}

/// Waits (at most `limit`) until `done` is true, polling.
fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    done()
}

fn log_of(live: &Live, id: &str) -> Vec<String> {
    let (_, body) = live.ask("GET", &format!("/api/v1/recipe-instances/{id}/log"), "");
    body.as_array()
        .unwrap()
        .iter()
        .map(|e| e["message"].as_str().unwrap().to_string())
        .collect()
}

// ---- The engine and the API while sixteen recipes are busy ----

/// 16 instances of a recipe busy 60 ms per call, woken by one motion, while the radio sends 50
/// frames and a client reads the equipments 20 times: nothing waits for a call.
fn the_load_scenario(
    source: &str,
    id: &str,
    clock: &ScriptClock,
) -> (Turns, f64, Live, Vec<String>) {
    let (mut rig, ids) = garage_with(source, id, 4, MAX_INSTANCES_PER_SCRIPT, clock);
    assert_eq!(ids.len(), 16);
    let mut random = counter();
    let live = Live::start(rig_take(&mut rig));
    let reader = {
        let live_home = Arc::clone(&live.home);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            let mut longest: f64 = 0.0;
            let mut random = counter();
            for _ in 0..20 {
                thread::sleep(Duration::from_millis(100));
                let asked = Instant::now();
                let request = Request {
                    method: "GET",
                    path: "/api/v1/equipments",
                    host: Some(HOST),
                    port: PORT,
                    reach: Reach::Loopback,
                    content_type: None,
                    authorization: None,
                    content_length: None,
                    body: b"",
                };
                let mut guard = lock(&live_home);
                let reply = handle_stream(&mut guard, &request, now_ms(), &mut *random);
                let response = drain(&mut guard, reply);
                drop(guard);
                assert_eq!(response.status, 200);
                longest = longest.max(asked.elapsed().as_secs_f64() * 1000.0);
                if flag.load(Ordering::SeqCst) {
                    break;
                }
            }
            longest
        });
        (handle, stop)
    };
    // The first frame wakes the 16 (the zone's motion changes); the 50 frames go on meanwhile.
    let turns = engine_turns(&live, 50, &mut random);
    reader.1.store(true, Ordering::SeqCst);
    let longest_get = reader.0.join().unwrap();
    (turns, longest_get, live, ids)
}

/// The rig's pieces for a live program: the rig, its home and runners taken by `Live::start`.
fn rig_take(rig: &mut Rig) -> Rig {
    let mut taken = Rig::new();
    std::mem::swap(&mut taken.home, &mut rig.home);
    std::mem::swap(&mut taken.task, &mut rig.task);
    taken
}

#[test]
fn sixteen_busy_recipes_never_hold_up_the_radios_loop_or_the_api() {
    let _one = serial();
    let (turns, longest_get, live, ids) =
        the_load_scenario(&slow(), "slow-190", &calibrated_clock());
    // All 16 calls run (the task works through them after the frames: 16 x 60 ms), then the lines.
    assert!(
        wait_until(Duration::from_secs(30), || ids.iter().all(|id| log_of(
            &live, id
        )
        .iter()
        .any(|m| m == "done"))),
        "every instance ran its call"
    );
    let snapshot = live.meter.snapshot();
    println!("{turns:?}, longest GET {longest_get:.1} ms, load {snapshot:?}");
    assert!(
        turns.wait < 20.0,
        "the engine waited {:.1} ms for the lock",
        turns.wait
    );
    assert!(
        turns.held < 20.0,
        "the engine held the lock {:.1} ms",
        turns.held
    );
    assert!(
        turns.away < 100.0,
        "away from the radio {:.1} ms",
        turns.away
    );
    assert!(longest_get < 100.0, "a GET took {longest_get:.1} ms");
    assert!(
        // Calls of about 60 ms, the count measured for this test: a margin for a machine that runs
        // faster now than when it was measured.
        snapshot.recipe_call_us >= 30_000,
        "recipe call {} us",
        snapshot.recipe_call_us
    );
    assert!(
        snapshot.recipe_lock_us < 20_000,
        "the task held the lock {} us at most",
        snapshot.recipe_lock_us
    );
}

#[test]
fn sixteen_looping_recipes_fail_as_before_and_the_same_bounds_hold() {
    let _one = serial();
    let (turns, longest_get, live, ids) =
        the_load_scenario(LOOP_200, "loop-200", &real_script_clock());
    assert!(
        wait_until(Duration::from_secs(30), || ids.iter().all(|id| log_of(
            &live, id
        )
        .iter()
        .any(|m| m.starts_with("Script recipe failed")))),
        "every recipe failed at its limit"
    );
    assert!(turns.wait < 20.0, "the engine waited {:.1} ms", turns.wait);
    assert!(
        turns.held < 20.0,
        "the engine held the lock {:.1} ms",
        turns.held
    );
    assert!(
        turns.away < 100.0,
        "away from the radio {:.1} ms",
        turns.away
    );
    assert!(longest_get < 100.0, "a GET took {longest_get:.1} ms");
}

/// A home access that holds the lock for a whole unit, as the calls did before spec 099: the
/// baseline the measures are compared with.
struct HeldMutex<'a> {
    guard: std::cell::RefCell<MutexGuard<'a, Home>>,
}

impl HomeAccess for HeldMutex<'_> {
    fn with<R>(&self, f: impl FnOnce(&mut Home) -> R) -> R {
        f(&mut self.guard.borrow_mut())
    }
}

#[test]
fn baseline_a_call_under_the_lock_holds_it_60_ms_and_the_measure_sees_it() {
    let _one = serial();
    let (mut rig, _ids) = garage_with(&slow(), "slow-190", 1, 1, &calibrated_clock());
    let meter: &'static LoadMeter = Box::leak(Box::new(LoadMeter::new()));
    let mut task = live_task(&mut rig, meter);
    let home = Arc::new(Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0))));
    let (go, ready) = mpsc::channel();
    let held = {
        let home = Arc::clone(&home);
        thread::spawn(move || {
            let guard = lock(&home);
            let taken = Instant::now();
            let access = HeldMutex {
                guard: std::cell::RefCell::new(guard),
            };
            go.send(()).unwrap();
            // A motion event reaches the recipe: its 60 ms call runs with the lock held.
            access.guard.borrow_mut().observe_wall(now_ms());
            access
                .guard
                .borrow_mut()
                .measures(&motion(PIR, true), now_ms(), &mut counter())
                .unwrap();
            access.guard.borrow_mut().recompute(now_ms());
            task.step_all(&access);
            // The call has ended; the lock is let go when this thread ends.
            (taken, Instant::now())
        })
    };
    ready.recv_timeout(Duration::from_secs(10)).unwrap();
    // The engine's turn, asked during the call, gets the lock only once the whole call has ended.
    // Compared as instants, not as a waited time: on a loaded machine this thread may wake late in
    // the call, and a wait measured from here would be shorter than the call.
    let asked = Instant::now();
    drop(lock(&home));
    let got = Instant::now();
    let (taken, ended) = held.join().unwrap();
    // The measure sees the call, and the call ran inside the stretch the lock was held.
    let call = Duration::from_micros(meter.snapshot().recipe_call_us);
    assert!(call > Duration::ZERO, "the meter saw the call");
    assert!(
        ended.duration_since(taken) >= call,
        "the lock was held {:?}, less than the call of {call:?}",
        ended.duration_since(taken)
    );
    assert!(
        asked < ended,
        "the engine asked for the lock {:?} after the call had ended: nothing measured",
        asked.duration_since(ended)
    );
    assert!(
        got >= ended,
        "the engine got the lock {:?} before the call under it ended",
        ended.duration_since(got)
    );
}

// ---- The writes of an instance ----

#[test]
fn a_recipe_write_during_a_call_answers_after_it_under_a_second_with_the_same_body() {
    let _one = serial();
    let (rig, ids) = garage_with(&slow(), "slow-190", 1, 1, &calibrated_clock());
    let live = Live::start(rig);
    // Wake the recipe: its call runs 60 ms.
    {
        let mut guard = lock(&live.home);
        let now = now_ms();
        guard
            .measures(&motion(PIR, true), now, &mut counter())
            .unwrap();
        guard.recompute(now);
    }
    live.inbox.ring();
    thread::sleep(Duration::from_millis(15));
    let asked = Instant::now();
    let (status, body) = live.ask(
        "POST",
        "/api/v1/recipe-instances",
        &json!({"recipeId": "slow-190-0", "params": {"zone": ROOT}}).to_string(),
    );
    let took = asked.elapsed();
    if status != 201 {
        eprintln!("DEBUG log: {:?}", log_of(&live, &ids[0]));
    }
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["recipeId"], "slow-190-0");
    assert_eq!(body["enabled"], true);
    assert!(took < Duration::from_secs(1), "{took:?}");
    assert_eq!(ids.len(), 1);
}

#[test]
fn a_light_order_answers_at_once_while_a_recipe_write_waits_behind_a_call() {
    let _one = serial();
    let (mut rig, _ids) = garage_with(&slow(), "slow-190", 1, 1, &calibrated_clock());
    let (_, equipments) = rig.get("/api/v1/equipments");
    let light = equipments
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "Garage light")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let live = Live::start(rig);
    {
        let mut guard = lock(&live.home);
        let now = now_ms();
        guard
            .measures(&motion(PIR, true), now, &mut counter())
            .unwrap();
        guard.recompute(now);
    }
    live.inbox.ring();
    thread::sleep(Duration::from_millis(10));
    let write = {
        let (home, inbox) = (Arc::clone(&live.home), live.inbox.clone());
        thread::spawn(move || {
            let text = json!({"recipeId": "slow-190-0", "params": {"zone": ROOT}}).to_string();
            let request = Request {
                method: "POST",
                path: "/api/v1/recipe-instances",
                host: Some(HOST),
                port: PORT,
                reach: Reach::Loopback,
                content_type: Some("application/json"),
                authorization: None,
                content_length: None,
                body: text.as_bytes(),
            };
            let reply = handle_stream(&mut lock(&home), &request, now_ms(), &mut *counter());
            match reply {
                Reply::RecipeWrite(ticket) => inbox.submit_write(ticket, write_wait()).status,
                _ => 0,
            }
        })
    };
    thread::sleep(Duration::from_millis(10));
    // The order's route answers with the order queued: the lock is free, whatever the write waits for.
    let asked = Instant::now();
    let request = Request {
        method: "POST",
        path: &format!("/api/v1/equipments/{light}/orders/state"),
        host: Some(HOST),
        port: PORT,
        reach: Reach::Loopback,
        content_type: Some("application/json"),
        authorization: None,
        content_length: None,
        body: br#"{"value":true}"#,
    };
    let reply = handle_stream(&mut lock(&live.home), &request, now_ms(), &mut *counter());
    let took = asked.elapsed();
    assert!(matches!(reply, Reply::Order(_)), "{reply:?}");
    assert!(took < Duration::from_millis(100), "{took:?}");
    assert_eq!(write.join().unwrap(), 201);
}

#[test]
fn a_write_the_task_does_not_take_within_5_s_answers_503_busy_and_makes_nothing() {
    let _one = serial();
    let (rig, _) = garage_with(&slow(), "slow-190", 1, 0, &calibrated_clock());
    // The task's loop is blocked for good at its next turn (the hook), before it can take a write.
    let block = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    let live = {
        let (block, release) = (Arc::clone(&block), Arc::clone(&release));
        Live::start_with(rig, move |_| {
            if block.load(Ordering::SeqCst) {
                while !release.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(10));
                }
            }
        })
    };
    block.store(true, Ordering::SeqCst);
    // The task is idle: wake it so that it reaches the hook.
    live.inbox.ring();
    thread::sleep(Duration::from_millis(100));
    let asked = Instant::now();
    let (status, body) = live.ask(
        "POST",
        "/api/v1/recipe-instances",
        &json!({"recipeId": "slow-190-0", "params": {"zone": ROOT}}).to_string(),
    );
    let took = asked.elapsed();
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"], "Recipes busy");
    assert!(
        took >= Duration::from_secs(5) && took < Duration::from_secs(8),
        "{took:?}"
    );
    assert_eq!(lock(&live.home).recipes().len(), 0, "no instance was made");
    release.store(true, Ordering::SeqCst);
}

/// A home access that sleeps the first time the task takes the lock after it is armed: a write
/// taken by the task and then slowed past 5 s.
struct Slowed {
    home: Arc<Mutex<Home>>,
    armed: AtomicBool,
}

impl HomeAccess for Slowed {
    fn with<R>(&self, f: impl FnOnce(&mut Home) -> R) -> R {
        if self.armed.swap(false, Ordering::SeqCst) {
            thread::sleep(Duration::from_secs(6));
        }
        f(&mut lock(&self.home))
    }
}

#[test]
fn a_write_taken_by_the_task_then_slowed_past_5_s_answers_201_never_503() {
    let _one = serial();
    let (mut rig, _) = garage_with(&slow(), "slow-190", 1, 0, &calibrated_clock());
    let meter: &'static LoadMeter = Box::leak(Box::new(LoadMeter::new()));
    let mut task = live_task(&mut rig, meter);
    let access = Arc::new(Slowed {
        home: Arc::new(Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0)))),
        armed: AtomicBool::new(false),
    });
    let inbox = TaskInbox::new();
    let thread = {
        let (access, inbox) = (Arc::clone(&access), inbox.clone());
        thread::spawn(move || {
            let (hook_access, hook_inbox) = (Arc::clone(&access), inbox.clone());
            // At the top of the turn that is about to take the ticket, the next lock the task takes
            // (the write's first section) sleeps 6 s.
            serve(
                &mut task,
                &*access,
                &inbox,
                1,
                Duration::from_millis(10),
                &mut |_| {
                    if hook_inbox.pending() {
                        hook_access.armed.store(true, Ordering::SeqCst);
                    }
                },
            );
        })
    };
    assert!(inbox.wait_started(Duration::from_secs(10)));
    let ticket = {
        let mut guard = lock(&access.home);
        let text = json!({"recipeId": "slow-190-0", "params": {"zone": ROOT}}).to_string();
        let request = Request {
            method: "POST",
            path: "/api/v1/recipe-instances",
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: text.as_bytes(),
        };
        match handle_stream(&mut guard, &request, now_ms(), &mut *counter()) {
            Reply::RecipeWrite(ticket) => ticket,
            other => panic!("{other:?}"),
        }
    };
    let asked = Instant::now();
    let response = inbox.submit_write(ticket, write_wait());
    assert_eq!(response.status, 201, "{response:?}");
    assert!(
        asked.elapsed() >= Duration::from_secs(6),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(lock(&access.home).recipes().len(), 1, "one instance");
    inbox.stop();
    thread.join().unwrap();
}

#[test]
fn a_write_with_no_task_answers_503_busy_at_once() {
    let inbox = TaskInbox::new();
    let ticket = {
        let mut rig = Rig::new();
        let text = json!({"recipeId": "x", "params": {}}).to_string();
        let request = Request {
            method: "POST",
            path: "/api/v1/recipe-instances",
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: text.as_bytes(),
        };
        match handle_stream(&mut rig.home, &request, now_ms(), &mut *counter()) {
            Reply::RecipeWrite(ticket) => ticket,
            other => panic!("{other:?}"),
        }
    };
    let asked = Instant::now();
    let response = inbox.submit_write(ticket, write_wait());
    assert_eq!(response.status, 503);
    assert!(response.body.unwrap().contains("Recipes busy"));
    assert!(asked.elapsed() < Duration::from_secs(1));
}

#[test]
fn two_writes_at_once_are_served_one_after_the_other_and_both_answered() {
    let _one = serial();
    let (rig, _) = garage_with(&slow(), "slow-190", 1, 0, &calibrated_clock());
    let live = Live::start(rig);
    let answers: Vec<(u16, Value)> = thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    live.ask(
                        "POST",
                        "/api/v1/recipe-instances",
                        &json!({"recipeId": "slow-190-0", "params": {"zone": ROOT}}).to_string(),
                    )
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(
        answers.iter().all(|(status, _)| *status == 201),
        "{answers:?}"
    );
    assert_ne!(answers[0].1["id"], answers[1].1["id"]);
}

// ---- Reads never wait for a call ----

#[test]
fn a_state_is_read_during_a_call_into_its_instance_without_waiting_for_it() {
    let _one = serial();
    let (rig, ids) = garage_with(&slow(), "slow-190", 1, 1, &calibrated_clock());
    let live = Live::start(rig);
    let before = lock(&live.home)
        .recipes()
        .state_of(&solite_core::devices::Id::parse(&ids[0]).unwrap());
    {
        let mut guard = lock(&live.home);
        let now = now_ms();
        guard
            .measures(&motion(PIR, true), now, &mut counter())
            .unwrap();
        guard.recompute(now);
    }
    live.inbox.ring();
    thread::sleep(Duration::from_millis(15));
    // The instance is in its 60 ms call: the list (with its state) answers at once.
    let asked = Instant::now();
    let (status, body) = live.ask("GET", "/api/v1/recipe-instances", "");
    let took = asked.elapsed();
    assert_eq!(status, 200);
    assert!(took < Duration::from_millis(50), "{took:?}");
    let listed = body
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == ids[0].as_str())
        .unwrap();
    // The state of the last applied call: the one the instance had (the call is not applied yet).
    let state: Value = serde_json::from_str(&before.unwrap()).unwrap();
    assert_eq!(listed["state"], state);
}

#[test]
fn the_resources_keep_their_figures_during_a_call_and_update_after_it() {
    let _one = serial();
    let (rig, _) = garage_with(&slow(), "slow-190", 1, 1, &calibrated_clock());
    let live = Live::start(rig);
    let figures = |live: &Live| {
        let (status, body) = live.ask("GET", "/api/v1/system/resources", "");
        assert_eq!(status, 200);
        body
    };
    // The events of the start are taken by the task at its first turn.
    live.inbox.ring();
    assert!(wait_until(Duration::from_secs(5), || {
        figures(&live)["recipeQueue"]["waiting"] == 0
    }));
    let idle = figures(&live);
    assert_eq!(
        idle["recipeQueue"],
        json!({"waiting": 0, "dropped": 0, "settlesMerged": 0})
    );
    let calls = idle["scripts"][0]["calls"].as_u64().unwrap();
    {
        let mut guard = lock(&live.home);
        let now = now_ms();
        guard
            .measures(&motion(PIR, true), now, &mut counter())
            .unwrap();
        guard.recompute(now);
    }
    live.inbox.ring();
    // Read during the call of about 60 ms, as the other tests of a call in progress do.
    thread::sleep(Duration::from_millis(15));
    let during = figures(&live);
    assert_eq!(
        during["scripts"][0]["calls"].as_u64().unwrap(),
        calls,
        "{during}"
    );
    assert!(during["runtime"]["held"].as_u64().unwrap() > 0);
    assert!(wait_until(Duration::from_secs(10), || {
        figures(&live)["scripts"][0]["calls"].as_u64().unwrap() > calls
    }));
}

// ---- Fairness: a recipe that reads in a loop ----

#[test]
fn a_recipe_reading_the_home_in_a_loop_for_60_ms_never_keeps_the_engine_waiting() {
    let _one = serial();
    let (rig, ids) = garage_with(&reading(), "reads-190", 1, 1, &calibrated_clock());
    let live = Live::start(rig);
    let mut random = counter();
    // One motion wakes the recipe; the engine's turns go on while it reads.
    let turns = engine_turns(&live, 40, &mut random);
    assert!(
        wait_until(Duration::from_secs(10), || log_of(&live, &ids[0])
            .iter()
            .any(|m| m.starts_with("reads"))),
        "the recipe ran: {:?}",
        log_of(&live, &ids[0])
    );
    println!("fairness: {turns:?}");
    // A call of the reads lasted longer than the 10 ms between two turns: the turns ran while the
    // recipe was reading, so the wait below measures something.
    let call = live.meter.snapshot().recipe_call_us;
    assert!(
        call > 10_000,
        "the longest call of the reads took {call} us, shorter than a turn's pause"
    );
    assert!(
        turns.wait < 20.0,
        "the engine waited {:.1} ms behind the reads",
        turns.wait
    );
}

// ---- The host's speed ----

#[test]
fn a_timer_of_10_s_of_the_clocks_time_fires_in_a_second_when_the_clock_runs_10_times_faster() {
    let _one = serial();
    let mut rig = Rig::new();
    rig.garage();
    let runtimes: Arc<dyn solite_core::recipes::script::ScriptRuntimes> = Arc::new(SystemRuntimes);
    rig.home
        .load_installed_script_recipe(
            rig.task.runners_mut(),
            SPEED_TIMER,
            solite_core::update::Version::new(1, 0, 0),
            runtimes,
            real_script_clock(),
        )
        .unwrap();
    let (status, body) = rig.post(
        "/api/v1/recipe-instances",
        json!({"recipeId": "speed-timer", "params": {"zone": ROOT}}),
    );
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_str().unwrap().to_string();
    // The task's clock runs 10 times faster than the real one, and its waits are divided by 10.
    let start = Instant::now();
    let fast = move || u64::try_from(start.elapsed().as_millis()).unwrap_or(0) * 10;
    let runners = std::mem::replace(
        &mut rig.task,
        task_for(&Home::new(T0), &Arc::default(), &Arc::default()),
    )
    .into_runners();
    // The timer was set at the instant the rig's clock stood at T0 on the `mono` clock: start from 0.
    let mut task = RecipeTask::new(
        runners,
        TaskClocks {
            wall: Arc::new(move || T0 + fast()),
            mono: Arc::new(move || T0 + fast()),
        },
        None,
    );
    let home = Arc::new(Mutex::new(std::mem::replace(&mut rig.home, Home::new(T0))));
    let inbox = TaskInbox::new();
    let thread = {
        let (home, inbox) = (Arc::clone(&home), inbox.clone());
        thread::spawn(move || {
            serve(
                &mut task,
                &*home,
                &inbox,
                10,
                Duration::from_millis(10),
                &mut |_| {},
            );
        })
    };
    assert!(inbox.wait_started(Duration::from_secs(10)));
    let fired = wait_until(Duration::from_secs(4), || {
        lock(&home)
            .recipes()
            .log(&id, 10)
            .iter()
            .any(|entry| &*entry.message == "fired")
    });
    let took = start.elapsed();
    inbox.stop();
    thread.join().unwrap();
    assert!(fired, "the timer fired");
    // 10 s of the clock's time at 10 times the speed: about 1 s, within 300 ms of it.
    assert!(
        took > Duration::from_millis(700) && took < Duration::from_millis(1700),
        "{took:?}"
    );
}

// ---- A recipe job's steps run on the task, with no lock held ----

#[test]
fn an_install_load_waits_for_the_call_in_progress_and_runs_with_the_home_free() {
    let _one = serial();
    let (mut rig, ids) = garage_with(&slow(), "slow-190", 1, 1, &calibrated_clock());
    rig.load_motion_light();
    let live = Live::start(rig);
    let slow_id = ids[0].clone();
    {
        let mut guard = lock(&live.home);
        let now = now_ms();
        guard
            .measures(&motion(PIR, true), now, &mut counter())
            .unwrap();
        guard.recompute(now);
    }
    live.inbox.ring();
    thread::sleep(Duration::from_millis(15));
    // The step is taken after the call; while it loads, a GET answers (the home is free).
    let step = {
        let (inbox, home) = (live.inbox.clone(), Arc::clone(&live.home));
        thread::spawn(move || {
            let source = include_str!("../../../recipes/scripts/state-watch.js").to_string();
            let runtimes: Arc<dyn solite_core::recipes::script::ScriptRuntimes> =
                Arc::new(SystemRuntimes);
            let clock = real_script_clock();
            let answer = inbox.run_step(LoadStep::Load {
                source,
                runtimes,
                clock,
                origin: ScriptSource::BuiltIn,
            });
            // What the step finds when it answers: the call it waited for has ended and logged.
            let call_done = lock(&home)
                .recipes()
                .log(&slow_id, 10)
                .iter()
                .any(|entry| &*entry.message == "done");
            (call_done, answer.map(LoadAnswer::script))
        })
    };
    thread::sleep(Duration::from_millis(10));
    let asked = Instant::now();
    let (status, _) = live.ask("GET", "/api/v1/recipes", "");
    assert_eq!(status, 200);
    assert!(
        asked.elapsed() < Duration::from_millis(100),
        "{:?}",
        asked.elapsed()
    );
    let (call_done, answer) = step.join().unwrap();
    let summary = answer
        .expect("the task ran the step")
        .expect("the script loaded");
    assert_eq!(summary.id, "state-watch");
    // The order, not a time: when the step answered, the call in progress had ended (its line is
    // in the log). A fixed time on the step's thread failed on a loaded machine, which may start
    // that thread late in the call.
    assert!(
        call_done,
        "the step answered before the call in progress had ended"
    );
    let (_, listed) = live.ask("GET", "/api/v1/recipes", "");
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "state-watch")
    );
}

// ---- The settle's timing ----

#[test]
fn a_deleted_equipment_leaves_the_settings_after_one_step_not_before() {
    let mut rig = Rig::new();
    let g = rig.garage();
    let second = rig.relay(0x7B);
    let light = rig.equipment("Second light", "light_onoff", &g.zone, &[&second]);
    let id = rig.garage_instance(&g, json!({"lights": [g.light, light]}));
    assert_eq!(rig.delete(&format!("/api/v1/equipments/{light}")).0, 204);
    let params = |rig: &mut Rig| {
        let (_, list) = rig.get("/api/v1/recipe-instances");
        list.as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id.as_str())
            .unwrap()["params"]["lights"]
            .clone()
    };
    // Before: the old settings, the settle waits for the task.
    assert_eq!(params(&mut rig), json!([g.light, light]));
    rig.settle();
    assert_eq!(
        params(&mut rig),
        json!([g.light]),
        "pruned, as spec 024 has it"
    );
}

#[test]
fn the_same_deletion_queued_twice_is_settled_once() {
    let mut rig = Rig::new();
    let g = rig.garage();
    let second = rig.relay(0x7B);
    let light = rig.equipment("Second light", "light_onoff", &g.zone, &[&second]);
    rig.garage_instance(&g, json!({"lights": [g.light, light]}));
    assert_eq!(rig.delete(&format!("/api/v1/equipments/{light}")).0, 204);
    // The home queues a change once however many times it asks for the same one.
    let change = solite_core::recipes::Settle {
        equipment: Some((
            solite_core::devices::Id::parse(&light).unwrap(),
            "Second light".into(),
        )),
        zone: None,
    };
    rig.home.settle_recipes(change.clone(), T0);
    rig.home.settle_recipes(change, T0);
    assert!(
        rig.home.recipes().settles_waiting() <= 2,
        "the generic check and one change"
    );
}

// ---- The lock order ----

#[test]
fn readers_of_a_state_and_the_task_that_writes_it_never_deadlock_over_a_thousand_rounds() {
    let _one = serial();
    let (rig, ids) = garage_with(COUNT_STATE, "count-state", 1, 1, &real_script_clock());
    let live = Live::start(rig);
    let id = solite_core::devices::Id::parse(&ids[0]).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let (finished, wait) = mpsc::channel();
    // The readers: the home's lock, then the book's (through the state source), a thousand times.
    let reader = {
        let (home, done) = (Arc::clone(&live.home), Arc::clone(&done));
        thread::spawn(move || {
            for _ in 0..1000 {
                let state = lock(&home).recipes().state_of(&id);
                assert!(state.is_some());
                thread::sleep(Duration::from_micros(500));
            }
            done.store(true, Ordering::SeqCst);
            let _ = finished.send(());
        })
    };
    // The task writes the state at each motion change: its call locks the book, with no lock on
    // the home. Motion changes go on until the readers are done.
    let mut random = counter();
    let mut turn = 0;
    while !done.load(Ordering::SeqCst) && turn < 5_000 {
        let now = now_ms();
        {
            let mut guard = lock(&live.home);
            guard
                .measures(&motion(PIR, turn % 2 == 0), now, &mut random)
                .unwrap();
            guard.recompute(now);
        }
        live.inbox.ring();
        turn += 1;
        thread::sleep(Duration::from_millis(1));
    }
    wait.recv_timeout(Duration::from_secs(30))
        .expect("the readers finished: no deadlock");
    reader.join().unwrap();
    assert!(turn > 0);
}
