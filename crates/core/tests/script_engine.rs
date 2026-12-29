//! The engine's one runtime and the share of each recipe (spec 058): eight recipes in one QuickJS
//! runtime, a context each; a recipe that outgrows its share or loops fails alone; removing and
//! updating a recipe frees its context and its share. The scripts are `fixtures/scripts/cases.js`
//! under eight ids.
//!
//! These tests need the `script-recipes` feature.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use solite_core::recipes::locked_host::Exclusive;
use solite_core::recipes::script::{
    NewRuntime, SYSTEM_SHARED_LIMIT, ScriptRuntimes, SystemRuntimes,
};
use solite_core::recipes::{MAX_SCRIPT_RECIPES, ScriptClock};
use solite_core::update::Version;
use support::*;

const CASES: &str = include_str!("fixtures/scripts/cases.js");

/// The clock moves one millisecond at each reading: a loop meets its 200 ms after two hundred
/// readings, whatever the machine.
fn ticking() -> ScriptClock {
    let reads = Arc::new(AtomicU64::new(0));
    Arc::new(move || reads.fetch_add(1, Ordering::SeqCst))
}

fn id_of(n: usize) -> String {
    format!("cases-{n}")
}

/// `cases.js` under another id (and a version, for the installed ones).
fn source_of(n: usize) -> String {
    CASES.replace(
        r#"id: "cases","#,
        &format!(r#"id: "{}", version: "1.0.0","#, id_of(n)),
    )
}

/// The system's runtimes with the limits of the test's choice: the runtime's, and a recipe's share.
struct Limits {
    runtime: usize,
    share: usize,
}

impl ScriptRuntimes for Limits {
    fn new_runtime(&self) -> Result<NewRuntime, String> {
        SystemRuntimes.new_runtime()
    }

    fn memory_limit(&self) -> usize {
        self.runtime
    }

    fn share_limit(&self) -> usize {
        self.share
    }
}

fn load_all(rig: &mut Rig, count: usize) {
    load_all_in(rig, count, Arc::new(SystemRuntimes));
}

fn load_all_in(rig: &mut Rig, count: usize, runtimes: Arc<dyn ScriptRuntimes>) {
    let clock = ticking();
    for n in 1..=count {
        rig.load_script(&source_of(n), Arc::clone(&runtimes), Arc::clone(&clock))
            .unwrap_or_else(|e| panic!("recipe {n}: {e}"));
    }
}

/// An instance of recipe `n` doing `case` in the garage.
fn instance(rig: &mut Rig, g: &Garage, n: usize, case: &str) -> String {
    let (status, body) = rig.post(
        "/api/v1/recipe-instances",
        json!({"recipeId": id_of(n), "params": {"zone": g.zone, "lights": [g.light], "case": case}}),
    );
    assert_eq!(status, 201, "{body}");
    body["id"].as_str().unwrap().to_string()
}

fn toggle(rig: &mut Rig, on: &mut bool) {
    *on = !*on;
    rig.report(&motion(PIR, *on));
}

fn heard(rig: &mut Rig, id: &str) -> usize {
    rig.messages(id)
        .iter()
        .filter(|m| m.starts_with("motion "))
        .count()
}

fn failed(rig: &mut Rig, id: &str) -> Option<String> {
    rig.messages(id)
        .into_iter()
        .find(|m| m.starts_with("Script recipe failed"))
}

/// The `scripts` rows and the runtime entry of `GET /system/resources`.
fn resources(rig: &mut Rig) -> (Vec<Value>, Value) {
    let (status, body) = rig.get("/api/v1/system/resources");
    assert_eq!(status, 200);
    (
        body["scripts"].as_array().unwrap().clone(),
        body["runtime"].clone(),
    )
}

#[test]
fn eight_recipes_run_together_in_one_runtime_one_instance_each() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all(&mut rig, MAX_SCRIPT_RECIPES);
    assert_eq!(MAX_SCRIPT_RECIPES, 8);
    let ids: Vec<String> = (1..=8)
        .map(|n| instance(&mut rig, &g, n, "listen-motion"))
        .collect();
    let mut on = false;
    toggle(&mut rig, &mut on);
    for id in &ids {
        assert_eq!(heard(&mut rig, id), 1, "{id}");
        assert!(failed(&mut rig, id).is_none());
    }
    // One runtime: each recipe's share, and the runtime that holds them all.
    let (rows, runtime) = resources(&mut rig);
    assert_eq!(rows.len(), 8);
    let shares: usize = rows
        .iter()
        .map(|r| r["held"].as_u64().unwrap() as usize)
        .sum();
    for row in &rows {
        let (held, limit) = (
            row["held"].as_u64().unwrap(),
            row["limit"].as_u64().unwrap(),
        );
        assert!(held > 20_000 && held < limit, "{row}");
        assert_eq!(row["state"], "ready");
        assert_eq!(row["instances"], 1);
    }
    let (total, limit) = (
        runtime["held"].as_u64().unwrap() as usize,
        runtime["limit"].as_u64().unwrap() as usize,
    );
    assert!(total >= shares && total < limit, "{total} {shares} {limit}");
    println!("script engine: 8 recipes hold {shares} B, the runtime {total} B of {limit} B");
}

#[test]
fn a_recipe_that_outgrows_its_share_fails_alone_and_the_others_answer_their_next_event() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all(&mut rig, MAX_SCRIPT_RECIPES);
    let ids: Vec<String> = (1..=8)
        .map(|n| {
            let case = if n == 3 { "on-bomb" } else { "listen-motion" };
            instance(&mut rig, &g, n, case)
        })
        .collect();
    let mut on = false;
    toggle(&mut rig, &mut on);
    let reason = failed(&mut rig, &ids[2]).expect("the bomb failed its recipe");
    assert!(reason.contains("out of memory"), "{reason}");
    for (n, id) in ids.iter().enumerate().filter(|(n, _)| *n != 2) {
        assert_eq!(heard(&mut rig, id), 1, "recipe {}", n + 1);
        assert!(failed(&mut rig, id).is_none());
    }
    // The next event: the seven still answer.
    toggle(&mut rig, &mut on);
    for (n, id) in ids.iter().enumerate().filter(|(n, _)| *n != 2) {
        assert_eq!(heard(&mut rig, id), 2, "recipe {}", n + 1);
    }
    // The failed recipe's share went with its context; the runtime still has room.
    let (rows, runtime) = resources(&mut rig);
    let bomb = rows.iter().find(|r| r["id"] == id_of(3)).unwrap();
    assert_eq!(bomb["state"], "failed");
    assert!(runtime["held"].as_u64().unwrap() < runtime["limit"].as_u64().unwrap());
}

#[test]
fn the_share_is_counted_a_recipe_holding_more_than_its_share_fails_one_under_it_does_not() {
    // 80 KB or more kept by one call, on a recipe of 100 KB: under the Mac's share of 448 KB, over a share of 192 KB.
    for (share, fails) in [(448 * 1024, false), (192 * 1024, true)] {
        let mut rig = Rig::new();
        let g = rig.garage();
        let limits = Limits {
            runtime: SYSTEM_SHARED_LIMIT,
            share,
        };
        load_all_in(&mut rig, 2, Arc::new(limits));
        let holder = instance(&mut rig, &g, 1, "on-hold");
        let other = instance(&mut rig, &g, 2, "listen-motion");
        let mut on = false;
        toggle(&mut rig, &mut on);
        let reason = failed(&mut rig, &holder);
        assert_eq!(reason.is_some(), fails, "share {share}: {reason:?}");
        if let Some(reason) = reason {
            assert!(reason.contains("out of memory"), "{reason}");
        }
        assert_eq!(heard(&mut rig, &other), 1);
        assert!(failed(&mut rig, &other).is_none());
    }
}

#[test]
fn a_runtime_that_is_full_before_any_share_is_fails_the_recipe_that_asked_and_no_other() {
    // Four recipes hold about 480 KB on the Mac: a runtime of 700 KB has room for 220 KB more, and
    // the share (448 KB) is not reached by the one that grows.
    let mut rig = Rig::new();
    let g = rig.garage();
    let limits = Limits {
        runtime: 700 * 1024,
        share: 448 * 1024,
    };
    load_all_in(&mut rig, 4, Arc::new(limits));
    let ids: Vec<String> = (1..=4)
        .map(|n| {
            let case = if n == 4 { "on-bomb" } else { "listen-motion" };
            instance(&mut rig, &g, n, case)
        })
        .collect();
    let mut on = false;
    toggle(&mut rig, &mut on);
    let reason = failed(&mut rig, &ids[3]).expect("the bomb failed its recipe");
    assert!(reason.contains("out of memory"), "{reason}");
    for id in &ids[..3] {
        assert_eq!(heard(&mut rig, id), 1);
        assert!(failed(&mut rig, id).is_none());
    }
    toggle(&mut rig, &mut on);
    for id in &ids[..3] {
        assert_eq!(heard(&mut rig, id), 2);
    }
}

#[test]
fn a_recipe_that_loops_is_stopped_at_200_ms_and_the_others_run() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all(&mut rig, MAX_SCRIPT_RECIPES);
    let ids: Vec<String> = (1..=8)
        .map(|n| {
            let case = if n == 5 { "on-loop" } else { "listen-motion" };
            instance(&mut rig, &g, n, case)
        })
        .collect();
    let mut on = false;
    toggle(&mut rig, &mut on);
    assert_eq!(
        failed(&mut rig, &ids[4]).as_deref(),
        Some("Script recipe failed: took more than 200 ms")
    );
    for (n, id) in ids.iter().enumerate().filter(|(n, _)| *n != 4) {
        assert_eq!(heard(&mut rig, id), 1, "recipe {}", n + 1);
    }
}

fn engine_with(count: usize) -> (Rig, Arc<dyn ScriptRuntimes>, ScriptClock) {
    let runtimes: Arc<dyn ScriptRuntimes> = Arc::new(SystemRuntimes);
    let clock = ticking();
    let mut rig = Rig::new();
    for n in 1..=count {
        rig.home
            .load_installed_script_recipe(
                rig.task.runners_mut(),
                &source_of(n),
                Version::new(1, 0, 0),
                Arc::clone(&runtimes),
                Arc::clone(&clock),
            )
            .unwrap();
    }
    (rig, runtimes, clock)
}

fn malloc(rig: &Rig) -> i64 {
    rig.task
        .runners()
        .script_runtime_usage()
        .unwrap()
        .malloc_size
}

fn share_of(rig: &Rig, id: &str) -> Option<usize> {
    rig.home
        .script_stats()
        .into_iter()
        .find(|(name, _)| name == id)
        .map(|(_, stats)| stats.held)
}

#[test]
fn removing_a_recipe_frees_its_context_and_its_share_the_first_one_too() {
    let (mut engine, runtimes, clock) = engine_with(4);
    let full = malloc(&engine);
    let share = share_of(&engine, &id_of(2)).unwrap();
    assert!(share > 20_000);
    // The recipe loaded second, then the first: each frees about what it held.
    for n in [2, 1] {
        let before = malloc(&engine);
        assert!(
            engine
                .home
                .unload_script_recipe(engine.task.runners_mut(), &id_of(n))
        );
        let after = malloc(&engine);
        let freed = (before - after) as usize;
        assert!(
            freed > share * 8 / 10,
            "recipe {n} freed {freed} B of the {share} B it held ({before} -> {after})"
        );
        assert!(share_of(&engine, &id_of(n)).is_none());
    }
    // Loaded again, a recipe holds what it held, and removing and loading again leaks nothing.
    let mut sizes = Vec::new();
    for _ in 0..5 {
        engine
            .home
            .load_installed_script_recipe(
                engine.task.runners_mut(),
                &source_of(1),
                Version::new(1, 0, 0),
                Arc::clone(&runtimes),
                Arc::clone(&clock),
            )
            .unwrap();
        sizes.push(malloc(&engine));
        let held = share_of(&engine, &id_of(1)).unwrap();
        assert!(held.abs_diff(share) < share / 5, "{held} against {share}");
        assert!(
            engine
                .home
                .unload_script_recipe(engine.task.runners_mut(), &id_of(1))
        );
    }
    assert!(
        sizes.windows(2).all(|w| w[1].abs_diff(w[0]) < 2_000),
        "the runtime grows at each load: {sizes:?}"
    );
    assert!(sizes[0] < full, "{sizes:?} against {full}");
    println!("script engine: 4 recipes {full} B, removal and load again {sizes:?}");
}

#[test]
fn updating_a_recipe_drops_the_old_context_before_the_new_one_and_keeps_the_others() {
    let (mut engine, runtimes, clock) = engine_with(3);
    let before = malloc(&engine);
    let share = share_of(&engine, &id_of(2)).unwrap();
    let other = share_of(&engine, &id_of(3)).unwrap();
    let source = source_of(2).replace("1.0.0", "1.0.1");
    let replaced = engine
        .task
        .replace_script(
            &Exclusive::new(&mut engine.home),
            &id_of(2),
            &source,
            Version::new(1, 0, 1),
            &runtimes,
            &clock,
        )
        .unwrap();
    assert_eq!(replaced.old_version, Version::new(1, 0, 0));
    let after = malloc(&engine);
    assert!(
        (after - before).unsigned_abs() < 5_000,
        "the runtime held {before} B and holds {after} B after an update"
    );
    let held = share_of(&engine, &id_of(2)).unwrap();
    assert!(held.abs_diff(share) < share / 5, "{held} against {share}");
    assert_eq!(share_of(&engine, &id_of(3)), Some(other));
}

/// A script whose top level queues a job that never ends: the job queue is the runtime's, so the
/// job must run, and be stopped, inside the load that queued it, never in another recipe's call.
const JOB_AT_LOAD: &str = "Promise.resolve().then(function () { for (;;) {} }); \
    recipe({api: 1, id: 'bad-job', name: 'B', slots: {}, start: function (api) {}});";

#[test]
fn a_job_queued_at_load_fails_that_load_and_never_runs_in_another_recipes_call() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all(&mut rig, 3);
    let ids: Vec<String> = (1..=3)
        .map(|n| instance(&mut rig, &g, n, "listen-motion"))
        .collect();
    let refused = rig
        .load_script(JOB_AT_LOAD, Arc::new(SystemRuntimes), ticking())
        .unwrap_err();
    assert!(
        refused.contains("took more than 1000 ms when loaded"),
        "{refused}"
    );
    // The recipes loaded before answer their next events; none is failed by the refused one's job.
    let mut on = false;
    toggle(&mut rig, &mut on);
    toggle(&mut rig, &mut on);
    for id in &ids {
        assert_eq!(heard(&mut rig, id), 2, "{id}");
        assert!(failed(&mut rig, id).is_none());
    }
}

#[test]
fn a_job_queued_by_a_call_that_never_ends_fails_its_recipe_only() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all(&mut rig, 3);
    let bad = instance(&mut rig, &g, 1, "on-then-loop");
    let others: Vec<String> = (2..=3)
        .map(|n| instance(&mut rig, &g, n, "listen-motion"))
        .collect();
    let mut on = false;
    toggle(&mut rig, &mut on);
    assert_eq!(
        failed(&mut rig, &bad).as_deref(),
        Some("Script recipe failed: took more than 200 ms")
    );
    toggle(&mut rig, &mut on);
    for id in &others {
        assert_eq!(heard(&mut rig, id), 2, "{id}");
        assert!(failed(&mut rig, id).is_none());
    }
}

/// A call the 200 ms gate stops never reaches its own drain: the job it queued must still run, and be
/// stopped, under its recipe's slot, not in the next recipe's call.
#[test]
fn a_job_left_by_a_call_the_gate_stopped_never_runs_in_another_recipes_call() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all(&mut rig, 3);
    let bad = instance(&mut rig, &g, 1, "on-queue-then-loop");
    let others: Vec<String> = (2..=3)
        .map(|n| instance(&mut rig, &g, n, "listen-motion"))
        .collect();
    let mut on = false;
    toggle(&mut rig, &mut on);
    assert_eq!(
        failed(&mut rig, &bad).as_deref(),
        Some("Script recipe failed: took more than 200 ms")
    );
    toggle(&mut rig, &mut on);
    for id in &others {
        assert_eq!(heard(&mut rig, id), 2, "{id}");
        assert!(failed(&mut rig, id).is_none(), "{id}");
    }
}

#[test]
fn an_owner_number_is_never_given_twice_and_the_blocks_of_a_released_one_count_for_nobody() {
    use solite_core::recipes::script::Owners;
    let owners = Owners::new(1000);
    let a = owners.claim().unwrap();
    owners.add(a, 600);
    assert_eq!(owners.held(a), 600);
    assert!(!owners.fits(a, 401));
    owners.release(a);
    let b = owners.claim().unwrap();
    assert_ne!(a, b);
    // A block of A freed after A's release is credited to nobody, not to B.
    owners.add(b, 300);
    owners.sub(a, 600);
    owners.add(a, 50);
    assert_eq!((owners.held(a), owners.held(b)), (0, 300));
    // Every place taken: no claim.
    let mut taken = vec![b];
    while let Some(id) = owners.claim() {
        taken.push(id);
    }
    assert_eq!(taken.len(), solite_core::recipes::script::OWNER_SLOTS);
}

#[test]
fn a_definition_over_its_bound_is_refused_at_load_and_one_at_the_bound_loads() {
    use solite_core::recipes::script::MAX_INFO_BYTES;
    let source = |pad: usize| {
        format!(
            "recipe({{api: 1, id: 'big-info', name: 'B', description: '{}', slots: {{}}, start: function (api) {{}}}});",
            "d".repeat(pad)
        )
    };
    let mut rig = Rig::new();
    let refused = rig
        .load_script(&source(MAX_INFO_BYTES), Arc::new(SystemRuntimes), ticking())
        .unwrap_err();
    assert!(refused.contains("definition too large"), "{refused}");
    let fits = MAX_INFO_BYTES - 200;
    rig.load_script(&source(fits), Arc::new(SystemRuntimes), ticking())
        .unwrap();
}

// ---- The books are inside the share and the runtime (spec 098) ----

/// Events that make an instance of `case` keep about 3 KB each (the share must be well over the
/// recipe's load, whose peak is more than what it keeps, so there are many); the last one finds
/// little room.
const KEPT_EVENTS: usize = 20;

/// What recipe 1 and the runtime hold after `events` events on an instance of `case`, on a roomy
/// runtime: (share, runtime).
fn held_after_events(case: &str, events: usize) -> (usize, usize) {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all_in(&mut rig, 1, Arc::new(SystemRuntimes));
    instance(&mut rig, &g, 1, case);
    let mut on = false;
    for _ in 0..events {
        toggle(&mut rig, &mut on);
    }
    let (rows, runtime) = resources(&mut rig);
    (
        rows.iter().find(|r| r["id"] == id_of(1)).unwrap()["held"]
            .as_u64()
            .unwrap() as usize,
        runtime["held"].as_u64().unwrap() as usize,
    )
}

/// The room a share must leave after the events but the last, so that the last
/// one's operation finds 800 bytes: under the step of 1 KB, over what QuickJS needs for the
/// operation, and far enough from full for no call to look like one that ran into the limit.
fn tight(case: &str) -> usize {
    held_after_events(case, KEPT_EVENTS).0 + 800
}

/// A recipe that keeps memory until its share is almost full, then asks its book for room, fails
/// alone with the share's own text, and a second recipe in the runtime runs on; the same operation
/// with nothing held is accepted at that share. (On the Mac a recipe left within a few KB of its
/// share fails after the call whatever asked for room: `exhausted`, `at the ceiling`; that the
/// book's own check refuses at the share is `shared.rs`'s unit test, that it refuses at the
/// runtime's limit is the test below.)
#[test]
fn a_recipe_left_at_its_share_fails_alone_whatever_asks_for_room_and_the_others_run_on() {
    for (held_case, book_case) in [
        ("on-hold3k-on", "book-on"),
        ("on-hold3k-after", "book-after"),
        ("on-hold3k-state", "book-state"),
    ] {
        let share = tight(held_case);
        let mut rig = Rig::new();
        let g = rig.garage();
        let limits = Limits {
            runtime: SYSTEM_SHARED_LIMIT,
            share,
        };
        load_all_in(&mut rig, 3, Arc::new(limits));
        let holder = instance(&mut rig, &g, 1, held_case);
        let asker = instance(&mut rig, &g, 2, book_case);
        let other = instance(&mut rig, &g, 3, "listen-motion");
        assert!(failed(&mut rig, &asker).is_none(), "{book_case} at {share}");
        assert!(
            rig.messages(&asker).iter().any(|m| m == "book ok"),
            "{book_case}: {:?}",
            rig.messages(&asker)
        );
        let mut on = false;
        for _ in 0..KEPT_EVENTS {
            toggle(&mut rig, &mut on);
        }
        let reason = failed(&mut rig, &holder).unwrap_or_default();
        assert!(
            reason.contains(&format!("out of memory (limit {} KB)", share / 1024)),
            "{held_case} at {share}: {reason:?}"
        );
        assert_eq!(heard(&mut rig, &other), KEPT_EVENTS, "{held_case}");
        assert!(failed(&mut rig, &other).is_none());
    }
}

/// The same refusal through the runtime's own limit when the recipe's share is not full. The recipe
/// comes to the limit by itself: no figure is taken from another runtime, whose blocks can be some
/// hundred bytes larger or smaller (Linux counts what the allocator gave, which depends on what the
/// process freed before). Nothing is kept after the call, so the recipe fails for the book's refusal
/// only: an allocation QuickJS refuses is here an error of the script, `Script error: null`.
#[test]
fn a_book_operation_that_would_pass_the_runtime_limit_is_refused_the_share_not_being_full() {
    let (_, loaded) = held_after_events("listen-motion", 0);
    let mut rig = Rig::new();
    let g = rig.garage();
    let limits = Limits {
        // Room for the load's peak: how much does not matter, under the share.
        runtime: loaded + 64 * 1024,
        share: 448 * 1024,
    };
    assert!(limits.runtime < limits.share / 10 * 9);
    load_all_in(&mut rig, 1, Arc::new(limits));
    let holder = instance(&mut rig, &g, 1, "on-fill-then-book");
    assert!(failed(&mut rig, &holder).is_none());
    toggle(&mut rig, &mut false);
    let reason = failed(&mut rig, &holder);
    assert!(
        reason
            .as_deref()
            .is_some_and(|r| r.contains("out of memory")),
        "{:?}",
        rig.messages(&holder)
    );
}

/// An instance's book is charged to its recipe and to the runtime, and goes back when the instance
/// stops; the recipe removed, nothing of it is left.
#[test]
fn a_books_bytes_are_in_the_share_and_the_runtime_and_leave_at_the_stop_and_at_the_removal() {
    let mut rig = Rig::new();
    let g = rig.garage();
    load_all(&mut rig, 1);
    let blocks_only = |rig: &mut Rig| {
        let (_, runtime) = resources(rig);
        (
            runtime["held"].as_u64().unwrap() as usize,
            rig.task
                .runners()
                .script_runtime_usage()
                .unwrap()
                .malloc_size as usize,
        )
    };
    let (empty_total, empty_blocks) = blocks_only(&mut rig);
    assert_eq!(empty_total, empty_blocks, "no instance, no book");
    let id = instance(&mut rig, &g, 1, "book-on");
    let stats = rig.home.script_stats();
    let (_, row) = &stats[0];
    assert!(row.book > 0, "the instance's book is charged: {stats:?}");
    let (total, blocks) = blocks_only(&mut rig);
    assert_eq!(total, blocks + row.book, "the runtime counts the book");
    assert!(row.held >= row.book, "the share counts the book");
    let (held_before, book_before) = (row.held, row.book);
    // The instance stops: its book goes back at once.
    assert_eq!(rig.delete(&format!("/api/v1/recipe-instances/{id}")).0, 204);
    let stats = rig.home.script_stats();
    let (_, row) = &stats[0];
    assert_eq!(row.book, 0);
    assert!(
        held_before - row.held >= book_before,
        "the share kept {} of the {held_before} B it held with a book of {book_before} B",
        row.held
    );
    let (total, blocks) = blocks_only(&mut rig);
    assert_eq!(total, blocks, "no book left in the runtime");
    // A new instance, then the recipe removed with it: nothing stays charged.
    instance(&mut rig, &g, 1, "book-on");
    assert!(
        rig.home
            .unload_script_recipe(rig.task.runners_mut(), &id_of(1))
    );
    let (total, blocks) = blocks_only(&mut rig);
    assert_eq!(total, blocks, "a recipe removed leaves no book behind");
}

/// A growing book is charged live: sixteen instances at every bound (eight recipes, two each)
/// start, the runtime holds its blocks and their books, and each recipe's share holds its two.
#[test]
fn sixteen_instances_at_every_bound_start_with_their_books_inside_the_limit() {
    let mut rig = Rig::new();
    let g = rig.garage();
    let bounds = include_str!("fixtures/scripts/book-bounds.js");
    let clock = ticking();
    let runtimes: Arc<dyn ScriptRuntimes> = Arc::new(SystemRuntimes);
    for k in 0..MAX_SCRIPT_RECIPES {
        rig.home
            .load_installed_script_recipe(
                rig.task.runners_mut(),
                &bounds.replace("id: \"book-bounds\"", &format!("id: \"book-bounds-{k}\"")),
                Version::new(1, 0, 0),
                Arc::clone(&runtimes),
                Arc::clone(&clock),
            )
            .unwrap();
        for _ in 0..2 {
            let (status, body) = rig.post(
                "/api/v1/recipe-instances",
                json!({"recipeId": format!("book-bounds-{k}"), "params": {"zone": g.zone, "light": g.light, "fill": true}}),
            );
            assert_eq!(status, 201, "{body}");
        }
    }
    let stats = rig.home.script_stats();
    assert_eq!(stats.len(), 8);
    let book_sum: usize = stats.iter().map(|(_, s)| s.book).sum();
    for (id, s) in &stats {
        assert_eq!(s.instances, 2, "{id}");
        assert!(s.book > 3000 && s.held > s.book, "{id}: {s:?}");
    }
    let (total, limit) = rig.home.recipes().script_runtime_figures().unwrap();
    let blocks = rig
        .task
        .runners()
        .script_runtime_usage()
        .unwrap()
        .malloc_size as usize;
    assert_eq!(total, blocks + book_sum, "the runtime counts every book");
    assert!(total < limit, "{total} of {limit}");
}
