# Architecture: Spec 099

## Overview

```
 core 1                                         core 0
 ┌──────────────── engine (prio 5, 16 KB int) ┐ ┌── api (16 KB PSRAM) ─────────────┐
 │ poll radio (blocking read, 50 ms slice)     │ │ non-GET request (not /auth/*)    │
 │ lock home: batch, recompute, tick, queue    │ │  lock home: gate, route          │
 │   events (128, oldest dropped, counted)     │ │  settle? queue it (16, merge)    │
 │ unlock; ring doorbell (TaskInbox flag)      │ │  recipe write? Reply::RecipeWrite│
 │ orders runner, pings                        │ │   back to the worker, which puts │
 └─────────────────────────────────────────────┘ │   it in the inbox: 5 s to be     │
                                                 │   taken (else 503), then waits   │
 ┌──── script = recipes task (prio 2, 32 KB PSRAM)┐└──────────────────────────────────┘
 │ wait: TaskInbox condvar, until (÷ speed)      │ ┌── workers (GET), saver, recipe ──┐
 │ one unit:                                       │ │ GET: lock home, read the         │
 │  plan   (lock home)  next unit, call context    │ │  RecipeEngine side; state via    │
 │  call   (no lock)    Recipe/QuickJS with        │ │  its source (book lock inside)   │
 │                       LockedHost: lock per read │ │ recipe job: load step -> script  │
 │                       or order, copy out        │ │  thread (ScriptThread adapter)   │
 │  apply  (lock home)  state?, listen, logs,      │ └──────────────────────────────────┘
 │                       deadlines, failure, live  │
 │ after 300 ms of calls: sleep 1 tick             │
 └─────────────────────────────────────────────────┘
```

Lock order (D124): home → orders queue; home → book. Never book → home (the call context answers
`utc_offset_seconds` and `sunlight` without the home). The recipes task never holds the home lock
during a call; the engine never waits for anything of the task's.

## Data

| Name | Type | Bound | Where |
| ---- | ---- | ----- | ----- |
| `RecipeRunners` | the `Recipe` objects, `Arc<SharedRuntime>`, `SharedTrust`, `ScriptClock` | 8 script recipes (today's bounds) | Owned by the recipes task (`RecipeTask`), never in `Home` |
| `RecipeEngine` (slimmed) | instances, logs, listens, interest, carried deliveries, restored states, recipe descriptions (id, name, info, origin, failure, restart times), per running instance its `StateSource` | today's bounds; +16 `Arc`s | `Home`, under the home lock |
| `StateSource` | `Arc<dyn Fn() -> Option<String> + Send + Sync>` over the instance's `Arc<Mutex<Book>>` | one per running instance (16) | `Running` |
| `CallContext` | the two clocks, `TimeZone` rules (a copy), `Sunlight` (3 numbers) | one per unit | The unit's plan, dropped after it |
| `Unit` | enum: `Write(ticket)`, `Load(job step)`, `Settle(Settle)`, `Restart(recipe)`, `Start(instance)`, `Deliver(Carried)`, `Timers` | one at a time | The recipes task |
| Pending settles | `VecDeque<Settle>` | `MAX_PENDING_SETTLES` 16, then merged into one `Settle::default()` | `RecipeEngine` |
| Counters | `events_dropped`, `settles_merged` (`u32`, saturating) | fixed | `RecipeEngine` (the home's event queue reports its drops to it) |
| `TaskInbox` | `Arc<(Mutex<Inbox>, Condvar)>`; `Inbox { rung: bool, write: Option<RecipeWriteTicket>, job: Option<LoadStep>, answer: Option<Response>, stop: bool }` | one of each, made once (no channel, no allocation per message) | Shared by the engine (doorbell), the workers (writes), the `recipe` thread (load steps) and the task |
| `RunnerFigures` | `Arc<Mutex<Figures>>`: per script `RunStats`, the runtime's `held` and `limit` | 8 scripts | Written by the task after each apply or load; read by resources, `scripts:`, admission |
| `RecipeRig` (tests) | the home and a `RecipeTask`, `step_all`, `start`, the instance writes run at once | — | `crates/core/tests/support/mod.rs` |
| `LoadMeter` | +2 `AtomicU32`: `recipe_call`, `recipe_lock` | fixed, 8 B | `engine/load.rs` |
| `LoopRecipes` | trait: `after_turn(&mut self, home: &Mutex<Home>)`; impls `Inline(RecipeTask)`, `Doorbell(SyncSender<()>)` | — | `engine/mod.rs` |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/recipe-sdk/src/recipe.rs` | `Recipe::state_source(handle) -> Option<StateSource>`, no default; `StateSource` type |
| `crates/core/src/recipes/mod.rs` | `RecipeEngine` keeps the bookkeeping only; `Native` split: its description stays, its `recipe` moves to `RecipeRunners`; every site that touches `native.recipe` (about 30, in `create`, `update`, `set_enabled`, `delete`, `settle`, `start_slot`, `refresh_slot`, `revive`, `fail_script`, `restart_due_scripts`, `start_waiting`, `dispatch`, `tick_with`) becomes plan and apply halves around sub-units; pending settles and counters; module doc rewritten |
| `crates/core/src/recipes/runners.rs` (new) | `RecipeRunners`: the `Recipe` objects, the runtime, trust, clock; `call(sub_unit, &LockedHost) -> Outcome`; `RunnerFigures` |
| `crates/core/src/recipes/task.rs` (new) | `RecipeTask { runners }`: `step(&Mutex<Home>, &LoadMeter) -> Step { Worked, Yield, Idle { until } }`, the unit order, the burst bound, `serve_write(ticket)`, `run_load(job)` |
| `crates/core/src/recipes/locked_host.rs` (new) | `LockedHost`: the SDK's `Host` over `&Mutex<Home>` and a `CallContext`, each method a short lock around `NativeHost`'s code, recording the hold in `recipe_lock` |
| `crates/core/src/recipes/native.rs` | `NativeHost`'s methods become functions over `&Home` that `LockedHost` calls inside the lock; `sunlight` and `utc_offset_seconds` from the call context |
| `crates/core/src/recipes/script/runtime.rs`, `runtime/native.rs` | `Instance.book: Arc<Mutex<Book>>`; `state_source`; `book.fire` and `next_at` read the call context's time zone (no host call under a book's lock) |
| `crates/core/src/recipes/kept.rs` | `write_kept` reads the state sources |
| `crates/core/src/home/recipe_ops.rs` | `run_recipes` removed; create/update/delete/enable answer from the task (tickets); `settle_recipes` queues; doc comments rewritten |
| `crates/core/src/home/script_install.rs` | the boot load builds `RecipeRunners` outside the home and registers the descriptions |
| `crates/core/src/home/events.rs` | the queue's drop is counted |
| `crates/core/src/recipes/install/job.rs` | `ScriptThread::run(&mut dyn FnMut(&mut RecipeRunners))`; loads, swaps, unloads as units of the task, the lock taken only to register |
| `crates/core/src/memory.rs` | `heap_line`'s two new stacks; the `recipes: script` line's engine figure without scripts |
| `crates/core/tests/support/mod.rs` and the recipe tests | `RecipeRig`; the calls of `run_recipes`, `start_recipes`, `create_recipe_instance` moved to it; `lock_time.rs` rewritten |
| `crates/core/tests/memory.rs`, `crates/host/tests/box_script.rs`, `box_session_script.rs`, `scripts/lib/firmware.sh` | the `heap:` line's and the script phase's formats and gates |
| `crates/core/src/api/mod.rs`, `api/recipes.rs`, `api/sowel.rs` | `Reply::RecipeWrite(RecipeWriteTicket)` for the instance writes; `recipeQueue` in `/system/resources` (`api/system.rs`) |
| `crates/core/src/engine/mod.rs` | `run_metered` takes `&mut dyn LoopRecipes`; no `run_recipes`; `run` uses `Inline` |
| `crates/core/src/engine/load.rs` | two maxima; the `load:` line's two fields |
| `crates/core/src/supervisor/mod.rs` | `Reason::ApiStuck`, code 16, `api-stuck` |
| `crates/host/src/serve.rs` | a `recipes` std thread running `RecipeTask`; the `Doorbell`; `Reply::RecipeWrite` handed through the `TaskInbox` by the server thread; the recipe jobs' `ScriptThread` (`:463`, today `Inline`) through the inbox; the wait divided by `--speed` |
| `crates/host/src/serve.rs:809` without `--serve` (the CLI's scenario run) | `Inline` |
| `firmware/src/http_server.rs` | `script` thread → the recipes task (core 1, priority 2, PSRAM 32 KB); new `api` thread with what `script_loop` did; its `Reply::RecipeWrite` returned to the worker, which hands it through the `TaskInbox`; `on_script_thread` becomes the inbox's job slot |
| `firmware/src/job_thread.rs` | `spawn` takes a core and a priority (today pinned to core 0, default priority) |
| `firmware/src/radio_engine.rs` | `STACK_BYTES` 16 KB; `start_recipes` moved to the task's first unit; `Doorbell`; the `heap:` line's three stacks |
| `firmware/src/scripts.rs` | `ScriptFiles` over `JobStorage`; the runners handed to the task |
| `firmware/src/liveness.rs`, `supervisor.rs` | `Watched::Api`, its limit; the `script` counter's work waiting = the task's units |
| `firmware/src/simulated.rs`, `script_phase.rs` | the QEMU image runs the recipes on the `script` thread pinned to core 1, PSRAM stack; the burst; the stack gates' lines |
| `crates/core/tests/fixtures/scripts/slow-190.js`, `loop-200.js` (new) | a recipe busy 190 ms per call; one that loops to its limit |
| `crates/core/tests/recipes_off_lock.rs` (new) | the tests of the plan |
| `docs/…` | the living spec delta, D124, memory budget, architecture |

## What is reused

- Spec 083's `LoopSaves` pattern for `LoopRecipes` (a trait parameter of `run_metered`, an inline
  impl for the tests and the CLI, a threaded one for the box).
- The `Reply` tickets run with the lock released (`Reply::Order`, `ZoneOrder`, `UpdatePull`,
  `api/mod.rs:196`) for `Reply::RecipeWrite`.
- The `ScriptThread` adapter (`recipes/install/job.rs:23`) and `on_script_thread`
  (`firmware/src/http_server.rs:319`) for the load steps.
- `NativeHost`'s code, unchanged, run inside each short lock.
- The carried deliveries (`Carried`, `recipes/mod.rs:421`) as the task's work queue; their bound
  `MAX_CARRIED_EVENTS` (128) and the home's `MAX_EVENTS` (128), now counted.
- `JobStorage` (`firmware/src/storage.rs:550`, D98) for the flash reads from a PSRAM stack.
- Spec 081's liveness counters for the `api` thread; spec 080's `LoadMeter` for the two new maxima.
- The core's existing recipe tests, run through `Inline`.
