# Spec 099: Recipes never hold up the radio

## Context

Roadmap row "Recipes never hold up the radio" (Next), work note K6, and its source, the task note
`inputs/note-architecture-taches-messages.md` (2026-11-30, steps 0 to 4). The row waited by the
user's choice (D111: the recipes held the home lock 12.8 ms at the most on the box, spec 080, while
a save deafened the radio for about a second, so step 2 of the note, the `saver` thread of spec
083, came first). The user lifted the wait on 2026-12-01.

What happens today (main at 518137f):

- The engine's loop (`crates/core/src/engine/mod.rs:171-230`) takes the home lock, applies the
  radio's batch, recomputes, then calls `Home::run_recipes` (`home/recipe_ops.rs:183`) **with the
  lock held**: every call into a script (up to 200 ms each, up to 300 ms of calls per turn, D74,
  and a failed script's reload up to 1000 ms) runs while the radio, the API and the live thread
  wait for the lock.
- The API's non-`GET` requests run on the box's `script` thread (`firmware/src/http_server.rs:146`,
  core 0, 32 KB of stack in PSRAM, D83), each **holding the home lock for the whole request**,
  including a create or a settle that starts or calls a script.
- A recipe job's load, swap and unload (`recipes/install/job.rs`) run on the `script` thread
  through the `ScriptThread` adapter, each under the home lock (a load: up to 1000 ms).
- So QuickJS is called from two threads, the `engine` (core 1, internal stack) and the `script`
  thread (core 0, PSRAM stack); the home lock keeps them apart (note, "limits", 3).
- A script reaches the home only through the recipe SDK's `Host` (`crates/recipe-sdk/src/host.rs`:
  `equipment`, `zone_equipment_ids`, `zone_data`, `sunlight`, `utc_offset_seconds`, `order`,
  `log`), implemented by `NativeHost` over `&Home` (`recipes/native.rs`). An order is checked
  against the home and pushed into the orders queue (`orders/queue.rs:165`, its own lock), and the
  script gets the answer at once (`[{id, reason}]`, `runtime/native.rs:371`).

The roadmap's inbox line of 2026-11-28 (a call of `motion-light` measured at 306 ms on the box,
"the likely cause is a call waiting while the other recipe's install held the home") is the same
defect seen from the recipe's side.

This spec is built **after spec 098** (K5b, branch `feat/098-recipe-room`), and relies on it:

- 098 R1: the state of a running instance lives once, in its book (`Book`, `recipes/script/book.rs`),
  `Running.state` is gone, and `Recipe::state(handle)` answers it; `RecipeEngine::state_of` answers
  an owned text; `write_kept` asks one instance at a time.
- 098 R5: the stack gates "the engine thread's stack keeps at least 2,048 B (2,560 B for a trim)
  unused with `depth-host`" are read from the thread that runs the scripts.
- 098's `SHARED_MEMORY_LIMIT` (784 KB, books included) and its PSRAM margin (+58 KB, worst case).

Spec 096 (energy counters, built in parallel) touches the home and the saver, not the recipes: no
overlap beyond `Home` itself.

## Goals

1. **A decision first (D124)**: the target of the task note (tasks owning their data, bounded
   queues with a stated policy each, explicit priorities, the message rules, the migration order),
   and the choice for step 1.
2. **Step 1 of the task note**: the `script` thread becomes the sole owner of QuickJS, moves to
   core 1 at a priority below the engine's, and runs every recipe call with **no lock held**; the
   engine's loop and the API never wait for a recipe call.
3. The engine (the radio) keeps a priority above the recipes on core 1; it is not raised in this
   spec, and could be only because its serial read blocks (the two-core rule of 2026-11-22 stays
   as it is).
4. The PSRAM traffic of core 1 is watched against the restart of 2026-11-27, with a stated way back.
5. Done when (the roadmap's): the radio and the API no longer wait on recipe calls, read with K2's
   measure (the `load:` line, spec 080), which gains the recipes' own figures.

## Out of scope

- **Step 3 of the note** (a home task, no lock at all; the API by messages): only if the measures
  of this spec call for it (D124 states the threshold). An inbox line.
- **Step 2** is done (spec 083, the `saver` thread).
- **A JSON depth guard for the API's bodies**, which would let the non-`GET` requests go back to
  the 10 KB workers: an inbox line (R8 keeps them on a thread of their own instead).
- **The interface**: the Resources card does not show the new `recipeQueue` figures (they are in
  the API); an inbox line.
- **The recipes' limits** (200 ms per call, 1000 ms per load, 16 instances, 224 KB share, the
  queues' existing bounds): unchanged.
- **A box run in this spec's build without the user**: no flash (CLAUDE.md, D6). The box check is
  done with the user (How the user will check it).

## Requirements

### R1: D124, the target and the migration order

`docs/decisions.md` gains D124 (text in the Living spec delta). It fixes, for every later step:

- **Each task owns its data**; another task reaches it by a message or, until step 3, by the home
  lock held only for one short operation (never across a call into a script, a flash write or a
  network wait).
- **Every queue is bounded, with its policy written next to it**: drop the oldest and count it
  (radio events toward the recipes), keep the last value (a measure), or wait with a bound and
  answer 503 (an API write).
- **Explicit priorities on core 1**: the `engine` (the radio) above the `script` thread (the
  recipes). The engine may take a higher priority only while its serial read blocks (the rule of
  2026-11-22: the idle task of core 1 is watched).
- **The message rules** of the note: (1) bounded queues with a policy each; (2) the radio never
  waits on a queue (it drops and counts); (3) no two tasks each waiting for room in the other's
  queue: dependencies follow the priority order, an answer comes back on a channel of its own;
  (4) short messages of fixed size, the large contents in a buffer the message names (PSRAM).
- **Lock order**: the home lock, then the orders queue's or a book's lock; never the reverse, and
  never the home lock taken while a book's lock is held.
- **Migration order**: step 0 (measures, spec 080) and step 2 (saver, spec 083) done; step 1 here;
  step 3 only when the `load:` line on the box shows `lock wait` above 20 ms after this spec (the
  API's holds then cost the radio, not the recipes); step 4's watchdog part done (spec 081), its
  priorities part done here for core 1.
- **Step 1's choice**: option A2 below (Decided in autonomy has the comparison).

### R2: Two sides of the recipe engine (core)

The recipe engine is split in two, and only one of them ever touches QuickJS:

- **`RecipeEngine`, in the home, under the home lock** (`recipes/mod.rs`): the instances, their
  logs, the listen sets and the home's interest, the deliveries waiting (today's carried events),
  the restored states, each recipe's description (id, name, info text, source, failed or not, its
  restart times) and, per running instance, its **state source** (R5). It holds no `Recipe` object
  and no runtime. Every API read and the saver read only this side.
- **`RecipeRunners`, owned by the recipes task, never in the home** (new,
  `recipes/runners.rs`): the `Recipe` objects (today's `Native.recipe`), the shared QuickJS runtime
  (`script_runtime`), the script trust (files and key) and the script clock. Nothing else holds a
  QuickJS object once the boot has handed the runners to the task.

Every path that reaches a `Recipe` or the runtime today (create, update, enable, disable, delete,
settle, start, restart after a failure, event, timer, load, swap, unload, the boot load and start)
runs on the recipes task through R3. Inside `recipes/mod.rs` that is about 30 sites, in `create`,
`update`, `set_enabled`, `delete`, `settle`, `start_slot`, `refresh_slot`, `revive`,
`fail_script`, `restart_due_scripts`, `start_waiting`, `dispatch` and `tick_with`; the plan's first
step lists them all from the code (`natives`, `native.recipe`, `script_runtime`, `with_engine`,
`engine_reads_home`).

**The figures the runners own reach the engine side through `RunnerFigures`**
(`recipes/runners.rs`): an `Arc` shared with the `RecipeEngine`, holding per loaded script its
`RunStats` (calls, average and longest call, `held`, `limit`, `book`) and the runtime's `held` and
`limit`, written by the task at each apply and after each load or unload, under the figures' own
small mutex (never held while the home lock is taken: they are copied out first). `GET
/system/resources` (`scripts[]`, `runtime`), `Home::script_stats` (the box's `scripts:` line) and
the admission's reads take them from there. The admission's decision itself runs in the job's load
unit, on the task, against the live count.

### R3: The recipes task's work, one unit at a time, the lock held only around it

The core gives a `RecipeTask` (`recipes/task.rs`) that owns the `RecipeRunners` and does one unit of
work per `step`. A unit is a short sequence of **sub-units**, each one call into a recipe (or one
load) with its own three phases; a delivery or a timer is one sub-unit, a create is up to three (a
failed recipe's reload, `validate`, `start`), a settle one or two per instance it touches (`prune`
and `validate`, then `stop`, `start` or `refresh`). Each sub-unit is:

1. **Plan**, home lock held: take the next unit (order below) and copy what the call needs: the
   instance's handle and provider, its params or event (an `Event` clone, at most about 100 B), and
   the **call's context**: the two clocks, the home's time zone rules and the sunlight of the
   moment (sunrise, sunset, daylight).
2. **Call**, no lock held: call the `Recipe` (QuickJS for a script) with a `LockedHost` (R4).
3. **Apply**, home lock held: apply what the call returned (the "intentions"): the state changed
   or not, the listen set, the log lines, the timers' deadlines, a failure of the recipe (its
   instances stopped, its restart time), the `live` events; the home's interest is recomputed when
   it changed. Applied only if the instance still runs with the same handle; otherwise dropped
   (cannot happen while the task is the only writer of instances, kept as a guard).

Order of the units, at each step: (a) an API recipe write or a recipe job's load step waiting
(R6, R7); (b) a settle waiting (R6); (c) a failed script whose restart is due, then the instances
waiting to start; (d) the next delivery (an event for one instance, or for one equipment holding a
reporting motion sensor, as today), events in the order they came; (e) the timers due. **Between
two sub-units of a settle, a write or a load step waiting (a) goes first**, so a write is taken
after at most one sub-unit in progress (at most 1,000 ms, a reload). When there is nothing to do,
`step` answers `Idle { until }`: the earliest timer due, on the monotonic clock the timers use
(milliseconds), at most 1,000 ms ahead.

**Waiting, one primitive**: the task sleeps on one `TaskInbox` (`recipes/task.rs`), a
`Mutex<Inbox>` with a `Condvar`, made once at start. `Inbox` holds the doorbell flag, the write
slot (`Option<RecipeWriteTicket>`), the job slot (`Option<LoadStep>`), the one answer slot
(`Option<Response>`, permanent: one write in flight at a time) and a stop flag; std's `mpsc` has
no `select`, so there are no channels between the task and its callers. The thread waits with
`Condvar::wait_timeout` for `until − now`, converted to real time by the clock's speed (1 on the
box; the host's `--speed k` divides it by k), at most 1,000 ms of the clock.

**Bursts**: after 300 ms of calls in a row (`SCRIPT_TURN_LIMIT_MS`, its meaning changed: no longer a
turn of the radio loop), the task yields: it answers `Yield` and the thread sleeps one tick (10 ms
on the box) before going on, so core 1's idle task runs and a waiting write goes first. A call
never stops halfway for a yield.

**The engine's loop no longer runs recipes**: `run_metered` drops `run_recipes`; at the end of each
turn, after the home lock is released, it calls `LoopRecipes::after_turn`, a new parameter like
spec 083's `LoopSaves` (the timers need no ring: the task wakes on its own at `until`):

- `Inline(RecipeTask)`: runs `step` until `Idle` or `Yield`, and at most 64 units per turn, after
  the lock is released, on the engine's thread (the core's tests, the host's CLI without
  `--serve`): a unit that keeps answering `Worked` cannot hold the loop. The calls still run with
  no lock.
- `Doorbell(TaskInbox)`: sets the doorbell flag and notifies the condvar (a flag already set stays
  set: nothing grows). Used by the box, the QEMU image and the host's `--serve`.

### R4: `LockedHost`: a short lock per host call, copies out

`LockedHost` implements the SDK's `Host` over `&Mutex<Home>` for one call:

- `equipment`, `zone_equipment_ids`, `zone_data`, `order`: each takes the home lock for itself,
  does what `NativeHost` does today over `&Home` (the same code: `NativeHost` becomes the function
  run inside the lock), and returns an owned value (as today: `EquipmentView`, `Vec<String>`,
  `ZoneData`, `OrderStatus`). **The value is the home's at the moment of that host call**; two
  reads in one call can see a change made between them.
- `order` keeps its answer: the binding is found and the commands resolved under the lock, the
  request pushed into the orders queue (its own lock, taken inside the home lock as today), and
  `Sent`, `Disabled`, `NoBinding`, `Refused` or `QueueFull` returned to the script at once. The
  scripts' `order()` answer does not change.
- `sunlight` and `utc_offset_seconds` answer from the call's context (R3, plan), with no lock:
  the time zone as it was when the call started. Every reader goes through it: `now()`
  (`runtime/native.rs:559` and `:567`), `book.fire` (`:890`) and `next_at` (`runtime.rs:924`).
- `log` keeps the lines in the call's output, as today.
- **Lock rule** (D124): no book's lock (`Instance.book`, `runtime.rs:88`) is held while a host call
  takes the home lock. Today one path does: `book.fire(..., utc_offset_seconds)`
  (`runtime/native.rs:890`) reaches the host under the book's lock; it reads the call's context
  instead, which takes no lock.
- **Fairness**: after each host call's unlock, `LockedHost` yields (`std::thread::yield_now`), so a
  script that reads in a loop cannot re-take the lock ahead of a waiting engine (std's mutex is
  not fair on the Mac). On the box the waiting engine has the higher priority and FreeRTOS gives
  it the mutex at the release (plan step 1 confirms it). A threaded test measures it (plan).

### R5: The state of an instance, read without the recipes task

098 keeps the state once, in the book, behind `Recipe::state(handle)`. The API and the saver
cannot call a `Recipe` (it lives on the task), so:

- The SDK's `Recipe` trait gains `fn state_source(&self, handle: u32) -> Option<StateSource>`, with
  no default (every implementor answers), where `StateSource = Arc<dyn Fn() -> Option<String> +
  Send + Sync>`. A script instance's book becomes `Arc<Mutex<Book>>`; its source reads the book's
  state text under the book's lock, per operation (the lock is never held across a call into
  JavaScript, as today), and answers what 098's `state` answers.
- At a start (R3, apply) the engine keeps the instance's source in its `Running` (an `Arc`, about
  16 B); a stop, a failure or a removal drops it. `RecipeEngine::state_of` and `write_kept` call
  the source. The home lock is held then, and the book's lock taken inside it: the order of D124.
- 098's `Recipe::state` stays (the runners use it); both answer the same text, checked by a test.

### R6: The API: reads never wait for a call; recipe writes go to the task; settles queued

- **Every `GET`** reads the `RecipeEngine` side under the home lock as today, and a state through
  its source: it never waits for a recipe call.
- **The writes that need a recipe** (`POST /recipe-instances`, `PUT` and `DELETE
  /recipe-instances/:id`, `POST .../enable` and `/disable`, and the same through the Sowel routes
  that create or change an instance) are checked under the gate as today (session, role, body
  size, content type, the JSON parsed), then answered as `Reply::RecipeWrite(ticket)`: the
  router's thread releases the lock and returns the ticket to the **thread that received the
  request** (an HTTP worker on the box, a server thread on the Mac), which hands it to the recipes
  task and waits; the box's `api` thread is never the one waiting, so the other writes do not
  queue behind a recipe write. Handing over: the worker waits for the `TaskInbox`'s write slot to
  be empty, puts its ticket and notifies; one write at a time (a mutex held by the waiting worker,
  as `SCRIPT_THREAD` today). **The 5 s bound (`RECIPE_WRITE_WAIT_MS`) covers only the wait to be
  taken**: if the task has not taken the ticket within 5 s (it takes a waiting write after at most
  one sub-unit, R3), the worker removes it from the slot and answers 503 `{"error": "Recipes
  busy"}`; nothing was done. Once taken, the worker waits for the answer slot with no time bound of
  its own: the write's own chain bounds it (a reload of at most 1,000 ms, a `validate` and a
  `start` of at most 200 ms each), and the `script` thread's liveness (R8) restarts the box if it
  hangs. So a 503 never leaves a change made. The task runs the write as unit (a) and builds the
  response; the answers, statuses and texts of these routes do not change otherwise.
- **Settles** (spec 024 R4: a change of the home that can make an instance's settings stale) no
  longer run in the request: the change is queued in the `RecipeEngine` side (`MAX_PENDING_SETTLES`
  16; a `Settle` holds the equipment's name cut at 64 bytes, about 100 B each, 1.6 KB at most,
  counted by `memory_worst_case.rs`), the doorbell rung, and the request answered at once. A change
  equal to one already waiting is not queued twice. **One past the bound**, the new change is
  merged into a "check everything" flag instead of being queued: the task then runs today's generic
  settle (`Settle::default()`, the `validate` pass over every instance), which **disables** an
  instance whose settings became invalid (with today's generic reason) instead of pruning the
  deleted equipment from its settings or deleting the instance of a deleted zone; the log says
  `recipes: settles over 16, merged` and `settlesMerged` counts it. Sixteen deletions waiting
  means the recipes task is far behind (it runs settles before any delivery): a stated loss, not a
  silent one. The task runs a settle as unit (b), before the next delivery.
- **What the user can see**: for a few milliseconds after an equipment or zone is deleted, `GET
  /recipe-instances` can show an instance's settings before its settle (the living spec says so).

### R7: Recipe jobs and the boot

- A recipe job's load, swap and unload (`recipes/install/job.rs`) go to the recipes task through
  the `ScriptThread` adapter, as a unit (a). The adapter's signature becomes `run(&self, job: &mut
  dyn FnMut(&mut RecipeRunners))` (`install/job.rs:24`): the job gets the runners only on the
  task. Implementations: the box's (the `TaskInbox`'s job slot, the `recipe` thread waiting for the
  answer), the Mac's under `--serve` (the same inbox: today's `Inline` at `serve.rs:463` would run
  QuickJS on a server thread), and the tests' (`RecipeRig`, below, which owns the task and lends
  its runners on the test's thread). The load runs **with no lock held**; the recipe's description
  is registered in the `RecipeEngine` under a short lock after it. The 1,000 ms load limit and the
  admission are unchanged.
- **The boot** builds the `RecipeRunners` and loads the installed scripts as today
  (`home/script_install.rs:323`), before any thread runs a recipe; then hands the runners to the
  recipes task, and **waits for its first unit, which starts the enabled instances** (today
  `start_recipes`, called at `radio_engine.rs:396`, `simulated.rs:248` and `serve.rs:662`),
  before the engine's loop starts: the interest is known before the first event, as today.
- **The tests' rig**: `RecipeRig` (`crates/core/tests/support/mod.rs`) owns a `RecipeTask` beside
  the home and gives `step_all()` (the `Inline` driver), `start()`, and the instance writes as
  tickets run at once (`create`, `update`, `enable`, `delete`). The tests that call
  `home.run_recipes`, `home.start_recipes` or `Home::create_recipe_instance` and its siblings move
  to it (support `:438`, `events.rs:252`, `lock_time.rs:54` and `:236`, `memory_ceiling.rs:56`,
  `memory_worst_case.rs:590`, `memory_worst_case_checks.rs:197`, `motion_light.rs:1179` and
  `:1185`, and the `start_recipes` calls of `engine.rs`, `live.rs`, `motion_light.rs`,
  `recipe_install.rs`, `recipe_settle.rs`, `recipe_state_kept.rs`, `recipes.rs`,
  `script_recipes.rs`): a mechanical change, their expectations kept, but for the settle tests,
  which add one `step_all()` after the change.
- **The safe mode**: no script is loaded and the engine does not start, so the recipes task is not
  started; the non-`GET` requests keep the safe mode's answers (living spec "safe mode"), on the
  `api` thread, which runs and is watched; the uninstall the safe mode allows touches no runtime
  (nothing is loaded) and runs on the `recipe` thread as today, its load step a no-op.
- **An installed script's file read again** (a restart after a failure, a rollback, spec 058) is a
  flash read: on the box the recipes task's stack is in PSRAM, so its `ScriptFiles` become
  `StorageFiles(JobStorage)` (`firmware/src/storage.rs:550`, each read on a 10 KB internal-RAM
  `impacts` thread, D98), instead of `FatStorage` (`firmware/src/scripts.rs:90`).

### R8: Threads, cores, priorities and stacks (box)

| Thread | Core | Priority | Stack | Runs |
| ------ | ---- | -------- | ----- | ---- |
| `engine` | 1 | ESP-IDF's default for a thread (5, read from the config at plan step 1), unchanged | **16 KB** internal RAM (32 KB before), gate below | The radio, the home's batch, the doorbell; no script |
| `script` | **1** (0 before) | **2**, below the engine, above the idle task | 32 KB PSRAM, unchanged | The recipes task (R3): sole owner of QuickJS |
| `api` (new) | 0 | default | **16 KB** PSRAM, gate below | The API's non-`GET` requests but `/api/v1/auth/*` (what the `script` thread did); a recipe write's ticket goes back to the worker, which hands it to the `script` thread |
| `recipe` | 0 | default | 20 KB internal, unchanged | The recipe jobs; their load steps go to the `script` thread |

- **The engine's read blocks**: `uart_read_bytes` waits up to `READ_SLICE_MS` (50 ms) for the first
  byte (`firmware/src/radio_uart.rs:194`), so the engine already sleeps while the radio is silent;
  its priority is not raised in this spec (the two-core rule allows it; nothing calls for it: the
  engine already preempts the recipes task). ESP-IDF's unpinned system tasks (lwIP's `tcpip`
  at 18, the event loop at 20) can run on core 1 above both; they preempt the recipes task, even
  while it holds the home lock for one host call (inheritance raises it to the engine's 5 only), so
  the engine's `lock wait` can include their run, in milliseconds. The box check reads it in `lock
  wait`; a starved recipes task with work waiting ends in `script-stuck` after 300 ticks, as today.
- **QuickJS's stack top**: the runtime is made at boot on another thread and used on the `script`
  thread; plan step 1 checks that the stack limit is measured from the calling thread's stack at
  each call (`JS_UpdateStackTop`, set at `limits.rs:272`), else the task updates it before each
  call.
- **Priority inversion**: the home lock is a `std::sync::Mutex`, a FreeRTOS mutex on ESP-IDF, which
  lends the waiting engine's priority to the `script` thread for its short hold (plan step 1
  confirms it in ESP-IDF's `pthread` source).
- **Stack gates**, read in QEMU and on the box: the `engine` thread keeps at least 4,096 B unused at
  16 KB through the realistic home's scenario and a pairing (else 24 KB, internal RAM, recorded in
  D124: the internal saving falls to 8 KB, the PSRAM sum unchanged); the `api` thread keeps at
  least 4,096 B unused at 16 KB with the deepest write route of the QEMU phase and a body nested to
  serde_json's recursion limit (128 levels), else 20 KB, **its cap** (the PSRAM margin then 0 KB);
  a gate failing at 20 KB stops the build before the merge, with the figures, for the user (a JSON
  depth guard, an inbox line, would then come first); the `script` thread keeps 098's gates moved to
  it (at least 2,048 B unused with `depth-host`, 2,560 B for a lever-4 trim of 098 R5, which read
  them on the engine thread).
- **Liveness** (spec 081, D109): the `script` thread's counter now counts the units waiting (writes,
  settles, deliveries, a load step) and beats at each unit done and each idle wait; limit 300
  ticks, as today. The `api` thread gets its own counter (work waiting: the requests handed to it),
  limit 300 ticks, and the reason `api-stuck`, code 16 (`supervisor/mod.rs`), counted toward the
  safe mode. When two are stuck the order is `script`, `api`, `recipe`, `live`, `workers`.
- **The heap line** says `engine stack <s> KB unused of 16 KB` and gains, after `http stack <s> KB
  unused of <t> KB`, `, script stack <s> KB unused of 32 KB, api stack <s> KB unused of 16 KB`
  (`crates/core/src/memory.rs:108-121`, `heap_line`).

### R9: The PSRAM traffic of core 1 (the restart of 2026-11-27)

Core 1 now runs the scripts on a PSRAM stack (the QuickJS heap already was in PSRAM and its calls
already ran on core 1). Watched, not stressed (D39, no flash-ageing loops):

- QEMU: the script phase runs the recipes on the `script` thread pinned to core 1 with its PSRAM
  stack, through the realistic home and a 16-instance burst; a run that ends in a reset fails the
  check. QEMU does not model the cache's livelock: this is a smoke check, written as such.
- On the box: the supervisor's restart counter and the reason are read at the box check and in
  normal use. **The way back** (D124): if a `TG1WDT_SYS_RESET` (or `watchdog`) restart comes back
  with this layout, the `script` thread's stack moves to internal RAM (32 KB, paid by the engine's
  16 KB saving and 16 KB of the internal margin), by one constant, without reopening the spec.

### R10: The measures (K2's line) and the queues' figures

- The `LoadMeter` (`engine/load.rs`) gains two maxima, kept in atomics like the four others: the
  **longest recipe call** (a unit's call phase, no lock held) and the **recipes task's longest hold
  of the home lock** (one plan, host call or apply). The `load:` line becomes `load: longest since
  boot: lock wait <a> ms, lock held <b> ms, away from the radio <c> ms, save <d> ms, recipe call
  <e> ms, recipe lock <f> ms`. `lock wait` and `lock held` stay the engine's own.
- `GET /api/v1/system/resources` gains `"recipeQueue": {"waiting": <n>, "dropped": <n>,
  "settlesMerged": <n>}`: the deliveries waiting now (events waiting and carried), the events
  dropped since the boot (the home's event queue and the carried queue, both 128, oldest first, as
  today, now counted), and the settle merges since the boot. Present on the Mac and the box.

### R11: Memory

| Item | Before | After | Where |
| ---- | ------ | ----- | ----- |
| `engine` thread's stack | 32 KB | 16 KB (gate R8) | Internal RAM: **−16 KB** |
| `script` thread's stack | 32 KB, core 0 | 32 KB, core 1 | PSRAM: 0 |
| `api` thread's stack (new) | none | 16 KB (gate R8) | PSRAM: **+16 KB** |
| A unit's plan (event clone, call context: time zone rules, sunlight, clocks) | none | about 0.4 KB, one at a time | PSRAM / internal (small blocks): transient |
| State sources | none | 16 × an `Arc` and its closure, about 1 KB | Small blocks |
| Pending settles | none | 16 × about 100 B (names cut at 64 B) | 1.6 KB at most, in the engine's worst case |
| `TaskInbox` (doorbell, write, job and answer slots), `RunnerFigures` | none | under 1 KB, made once | Fixed |

No copy of the home is made: each host call copies only what it answers, as `NativeHost` does today.
The PSRAM sum of `docs/memory-budget.md` gains the `api` thread's 16 KB, and the two PSRAM stacks it
left out until now (the `script` thread's 32 KB since spec 045, the `health` thread's 6 KB since
spec 081): with 098's +58 KB the worst-case margin becomes 58 − 16 − 32 − 6 = **+4 KB** (the build kept 16 KB). This corrects the figure 098 writes (`scripts 784 = 1990 KB,
margin +58 KB`): the sum line is rewritten with the three stacks, and 098's +58 KB is kept in the
text as the margin before them. The engine's worst case (1 MiB ceiling) also counts the pending
settles and the state sources; if it goes over, `MAX_PENDING_SETTLES` falls to 8.

## Living spec delta

### docs/living-spec/README.md

- Changed (:73, the radio image's lines): `engine stack <s> KB unused of 32 KB` → `of 16 KB`, and
  the `heap:` line gains `script stack <s> KB unused of 32 KB, api stack <s> KB unused of 16 KB`;
  the `load:` line gains `, recipe call <e> ms, recipe lock <f> ms`: the longest call into a recipe
  (no lock held) and the recipes' longest hold of the home lock.
- New (after the `saver` paragraph, :76-80): **Recipes never hold up the radio.** The recipes run on
  the `script` thread (core 1, below the engine's priority, 32 KB of stack in PSRAM), the only one
  that calls a script. No lock is held while a script runs: each of its reads (an equipment's value,
  a zone's data) and each order takes the home for that read or order only, so the radio and the
  interface wait at most for one such read, never for a recipe call. A recipe reads the home as it is
  at each read; two reads in one call can see a value that changed between them. The engine hands
  the events to the recipes and goes on reading the radio; the recipes work through them in order.
  After 300 ms of calls in a row the `script` thread pauses 10 ms. The API's requests that change
  something (but `/api/v1/auth/*`) run on the `api` thread (core 0, 16 KB of stack in PSRAM); a
  change of a recipe instance (create, change, enable, disable, delete) waits for the call in
  progress (taken within 5 s, else `503 Recipes busy` and nothing changed; once taken it is
  answered when it is done).
- Changed (:1606-1609, "Where it runs on the box"): "the load and unload of a runtime on the
  `script` thread, whose stack is in PSRAM" → "the load and unload of a runtime on the `script`
  thread (core 1, stack in PSRAM), with no lock held; an installed script's file read again goes
  through a thread with its stack in internal RAM".
- Changed (:1633-1636): "no event or timer goes to a script once 300 ms of a turn of the engine's
  loop are spent on scripts (...), the rest waiting for the next turn; a failed script's restart,
  one recipe per turn, counts in those 300 ms, and its load may take up to its 1000 ms limit (that
  turn is longer)" → "the events and timers go to the scripts in the order they came, one call at a
  time; after 300 ms of calls in a row the `script` thread pauses 10 ms (the one under way
  finishes: one call per instance, or per equipment holding a reporting motion sensor, each of at
  most 200 ms); a failed script's restart, one recipe at a time, may take up to its 1000 ms load
  limit".
- Changed (:1645-1648): "every call into a script runs on a stack of 32 KB: the engine thread's, in
  internal RAM, or the `script` thread's, made at boot, in PSRAM, for the API's requests that change
  something, but the account's routes `/api/v1/auth/*`, which stay on the worker" → "every call into
  a script runs on the `script` thread's 32 KB stack, in PSRAM, made at boot".
- New (settles, spec 024 R4 section): "A change of the home that can make an instance's settings
  stale (an equipment or a zone deleted, a binding removed) is answered at once; the instances are
  settled a few milliseconds later by the `script` thread, so a `GET /recipe-instances` right after
  it can show the settings before their settle. Past 16 changes waiting, a new one becomes a check
  of every instance that disables an instance whose settings became invalid, rather than pruning
  the deleted equipment from its settings (the log says `recipes: settles over 16, merged`)."
- Changed (:1707, "Shows its resources"): the answer gains `"recipeQueue": {"waiting",
  "dropped", "settlesMerged"}`: the events waiting for the recipes, the events dropped since the
  boot (128 waiting at most, the oldest dropped first), the settle merges since the boot.
- Changed (:2441, the reasons): "`script-stuck`, `recipe-stuck`, `live-stuck`, `workers-stuck` and
  `server-stuck`" → "`script-stuck`, `api-stuck`, `recipe-stuck`, `live-stuck`, `workers-stuck` and
  `server-stuck`".
- Changed (:2495-2503, the other threads): the work waiting gains "the units waiting for the `script`
  thread (recipe writes, settles, events, a load) and the requests waiting for the `api` thread";
  the limits gain "300 for `api`"; "the first of `script`, `recipe`, `live`, `workers`" → "the
  first of `script`, `api`, `recipe`, `live`, `workers`"; "the workers are not counted while the
  script or recipe thread has work waiting" → "while the `api`, `script` or `recipe` thread has
  work waiting"; "(a hung script thread blocks the workers that wait for it, which must read
  `script-stuck`)" → "(a hung `api` thread blocks the workers that wait for it, which must read
  `api-stuck`; a worker waiting for a hung `script` thread answers 503 after 5 s, or waits for the
  `script-stuck` restart once its write was taken)".
- Changed (:165-171, the QEMU script phase): "a script that recurses as deep as its stack allows,
  calling the engine at its deepest, on the engine thread and on a `script` job thread whose stack
  is in PSRAM as the box's" → "... on the `script` thread, pinned to core 1 below the engine, its
  stack in PSRAM as the box's, the 16-instance burst included"; the line's format is kept, its
  `engine stack` now the engine loop's, which runs no script; "either stack keeps less than 2 KB
  unused" → "the engine's stack keeps less than 4 KB unused of its 16 KB, or the `script`
  thread's less than 2 KB".
- New (the safe mode section, :2464-2471): "In the safe mode the `script` thread is not started
  (no script is loaded); the `api` thread carries the requests that change something, with the
  safe mode's answers."

### docs/decisions.md

- New: **D124: The recipes off the home lock: the task note's target, and step 1 as the `script`
  thread sole owner of QuickJS on core 1, a short lock per host call (spec 099)**, 2026-12-02,
  decided in autonomy for the user's review: R1's rules; option A2 (Decided in autonomy has A, B, C
  and the thread layouts); the gates and the way back of R8, R9, R11; amends D74 ("every call into
  a script runs on a stack in internal RAM: the engine thread's, and a `script` thread for the API's
  non-`GET` requests" → the `script` thread's, PSRAM, core 1; the 300 ms per turn → per burst),
  D83 (the `script` thread's role and core), D109 (a sixth reason, `api-stuck`, code 16), D111 (its
  "before the recipes leave the home lock": they have).

### docs/memory-budget.md

- The radio image's rows: the engine's stack 16 KB (and "script calls run on this stack too" is
  gone); the `script` thread's row: the recipes, core 1, no longer the API's writes; a new `api`
  thread row (16 KB PSRAM); the internal sum's "task stacks" line −16 KB.
- The PSRAM sum gains the `api` (16), `script` (32) and `health` (6) stacks: margin +4 KB (R11);
  098's "+58 KB" kept as the margin before them.
- :28 (the QEMU script phase's line) and :254 (the radio image's engine stack's high-water mark):
  the engine's figure is now read without scripts, the `depth-host` figure is the `script`
  thread's; the lock-time rows (12.3 ms, 19.3 ms, and D111's 12.8 ms) are marked as the baseline
  before spec 099, the engine's hold then including the recipes.

### docs/sowel-subset.md

- The deviations' prose (beside the safe mode's 503, :382) gains: a recipe instance's write
  answers 503 `{"error": "Recipes busy"}` when the recipes have not taken it within 5 s, and the
  settle after a deletion is applied a few milliseconds after the answer (Sowel's runs in the
  request).

### docs/architecture.md

- Script recipes row: `job.rs`'s loads "each under the home's lock" → "on the recipes task, no
  lock held"; new files `recipes/task.rs`, `recipes/runners.rs`, `recipes/locked_host.rs`.
- Firmware row: the `script` thread on core 1 (the recipes task), the new `api` thread, the engine's
  16 KB, "its loads and unloads go to the `script` thread" stays true.

### No longer true

Found by searching `script\` thread`, `home's lock`, `home lock`, `run_recipes`, `300 ms`, `32 KB`,
`core 0`, `engine thread` in `docs/`, `CLAUDE.md`, `.claude/`, `README.md`:

- `docs/living-spec/README.md`: the sentences listed above.
- `docs/decisions.md` D74, D83, D109, D111: amended by D124 (title notes "amended by D124").
- `docs/memory-budget.md` :102 ("script calls run on this stack too (spec 041) ... so the stack stays
  32 KB") → "no script runs on it since spec 099: 16 KB"; :107 (the `script` thread runs "the handler
  of every non-`GET` request") → the `api` thread's row; :2942 of the living spec ("the time the
  engine holds the home lock for one batch of measures") stays true, its recipes part moves to
  `recipe lock`.
- `docs/architecture.md`: the two rows above.
- `crates/core/src/home/recipe_ops.rs:180` doc comment ("One turn of the radio loop: the events
  waiting go to the running instances") and `recipes/mod.rs:1-11` ("No I/O and no thread: the
  host's radio loop gives the events") → rewritten with the code.
- `firmware/src/http_server.rs:182-184` ("Starts the `script` thread ... for the API's requests") →
  the `api` thread's.
- Code and scripts that fix the formats: `crates/core/src/memory.rs:108-121` (`heap_line`, "engine
  stack {} KB unused of {} KB") and `:175-179` (the `recipes: script` line); `crates/core/tests/
  memory.rs:100`, `:119`, `:198`; `crates/host/tests/box_script.rs:1489` and
  `box_session_script.rs:1087`; `scripts/lib/firmware.sh:294-295` (the script phase's stacks, its
  2 KB engine gate → 4 KB); `firmware/src/script_phase.rs:547`.
- `docs/roadmap.html` (K6's rows): the Next row marked in progress with spec 099; the work note
  and the inbox line of 2026-11-28 updated by the roadmap review after the merge.
- `CLAUDE.md`, `.claude/`: none found (searched the names above).

## Acceptance criteria

- [ ] D124 written in `docs/decisions.md`, with A, A2, B, C, the thread layouts and the gates.
- [ ] No call into a `Recipe` runs with the home lock held: a core test with a recipe that asserts,
      inside its call, that `home.try_lock()` succeeds from the calling thread's point of view
      (another thread takes and releases it during the call).
- [ ] Mac, a recipe busy for 190 ms per call, 16 instances woken by one motion, while the simulated
      radio sends 50 frames and a client sends 20 `GET /api/v1/equipments`: the engine's longest
      `lock held` and `lock wait` stay under 20 ms, its `away from the radio` under 100 ms, each `GET`
      answers in under 100 ms (each would wait about 190 ms or more before this spec), and the `load:`
      line shows `recipe call` at 190 ms or more.
- [ ] The same with a recipe that loops to its 200 ms limit: the recipe fails as today
      (`Script recipe failed: ...`), and the same bounds hold.
- [ ] A recipe write (`POST /recipe-instances`) during a 190 ms call answers after it, under 1 s;
      with the task blocked for good before taking it (a test hook) it answers 503 `Recipes busy`
      after 5 s and no instance exists; a write taken by a task slowed past 5 s (a hook) answers
      201 when done, never 503.
- [ ] A light order (`POST /equipments/:id/orders/...`) sent while a recipe write waits behind a
      190 ms call answers in under 100 ms (the writes do not queue behind a recipe write).
- [ ] A recipe that calls `get` in a loop for 190 ms: the engine's `lock wait` stays under 20 ms on
      the Mac (fairness, R4).
- [ ] `GET /system/resources` keeps `scripts[]` (`calls`, `averageUs`, `maxUs`, `held`) and
      `runtime` correct while a call runs, from `RunnerFigures`.
- [ ] Orders of the recipes reach the orders queue in the order of the calls; a recipe's `order()`
      still answers `[{id, reason}]` with `queue full` past 32.
- [ ] 129 events waiting: the oldest dropped, `recipeQueue.dropped` is 1; 17 settles waiting: merged,
      `settlesMerged` is 1, every instance checked.
- [ ] `GET /recipe-instances/:id` answers the state during a call into that instance's recipe without
      waiting for it (a state source read).
- [ ] QEMU: the script phase runs on the `script` thread pinned to core 1 with its PSRAM stack, the
      16-instance burst included, no reset; the stack gates of R8 printed and passed.
- [ ] Every existing recipe test (`recipes.rs`, `script_recipes.rs`, `recipe_settle.rs`,
      `recipe_state_kept.rs`, `recipe_install.rs`, `script_engine.rs`, `events.rs`, `engine.rs`,
      `live.rs`, `motion_light.rs`, the memory tests, 098's golden file) passes through
      `RecipeRig`, its expectations kept (the settle tests add one `step_all()`); `lock_time.rs`
      rewritten to measure the engine's turn and the recipes' holds apart, its old figures the
      baseline before spec 099.
- [x] Box, with the user: the `load:` line after a pass of the interface and a motion that wakes the
      box's recipes reads `lock held` under the 12.3 ms of spec 080 and shows `recipe call`; no
      `TG1WDT` restart in the session; the three stack figures in the `heap:` line pass their gates.
      Done on 2026-12-05 (radio image with main merged in, fat LTO): after two passes over the
      interface's routes, a motion (the light on 170 ms after it) and one settings write,
      `load:` lock held 5.8 ms, away from the radio 8.3 ms, recipe call 53.5 ms with 5.6 ms of
      recipe lock; `heap:` engine 9 KB unused of 24, `script` 19 of 32, `api` 10 of 16, http 7 of
      12, internal RAM lowest 92 KB; no restart. One `motion-light` instance, not the burst of 16
      the pull request also named (the Mac's and QEMU's run it).

## Edge cases

- **The recipes task cannot start** (no PSRAM block for its stack): logged `script: cannot start its
  thread: <reason>, recipes do not run`; the recipe writes answer 503 `Recipes busy` at once (no
  slot); the radio and the API run on. The home lock is never taken by a missing task.
- **The safe mode**: the task is not started (R7); nothing waits for it.
- **The host under `--speed 10`**: the task's waits are divided by the speed (R3), so a timer fires
  on the scenario's clock, not ten times late (a test with `--speed`).
- **An equipment deleted while a call reads it**: the host call answers `None` (a missing
  equipment), as a script already handles; the settle that follows prunes the instance.
- **The time zone changed during a call**: the call uses the rules copied at its start; the next
  call reads the new ones.
- **The stop** (an update, a restart asked, the console): the engine's stop waits for the unit in
  progress (at most 200 ms, or a load's 1,000 ms) before the last save of `recipe-state.json`; the
  task then ends without starting another unit.
- **A unit's apply finds the instance gone or restarted** (a different handle): its intentions are
  dropped, logged at debug level; orders already pushed stay pushed (as a call that ended after a
  delete would have).
- **A script that calls `get` in a loop for 190 ms**: thousands of short holds of the home lock;
  the engine waits at most one of them each time (the `recipe lock` figure shows the longest).
- **The doorbell rung while full**: the ring is dropped (already rung); the task reads every queue
  at each step, so nothing is lost.
- **Two recipe writes at once** (two workers): the second waits for the write slot, within its own
  5 s to be taken.
- **A recipe job's load while a delivery runs**: the load waits for the call (unit (a) comes next),
  within the job's own bound.
- **The host's CLI without `--serve`** and the core's tests: the `Inline` driver runs the units on
  the engine's thread after its lock is released: the same order, deterministic.
- **The restart of 2026-11-27 comes back**: R9's way back.

## Sowel contract

None changed. The recipes stay Sowel's (D73, the user's "recipes are Sowel's"): a script sees the
same API, the same `order()` answer, the same limits; the routes of `RecipeInstance`
(`src/shared/types.ts` T:834) keep their statuses and bodies; the only new answer is 503 `Recipes
busy` on a recipe write after 5 s, a Solite bound like the other 503s of the box. `GET
/system/resources` is a Solite route.

## Decided in autonomy

- **The options for step 1** (the roadmap's A, B, C, plus one):
  - **A. Copies and intentions, as the note writes it**: a snapshot of everything an instance can
    reach (its slots' equipments with every binding, its zones, the sunlight) taken under the lock
    before each call; orders returned as intentions applied after the call. Cost: the snapshot is
    bounded by the home's 64 equipments, about 64 KB of PSRAM per call at the worst, built even
    for the reads the script never does; and `order()` could no longer answer `value refused` or
    `queue full` at once, which changes what Sowel's recipes see. Rejected.
  - **A2. Off the lock, a short lock per host call (chosen)**: no lock while QuickJS runs; each host
    call takes the lock for itself and copies out only what it answers (what `NativeHost` already
    returns); the call's other results are intentions applied under one short lock after it. Cost:
    about 0.4 KB per unit, no snapshot; the script API unchanged; the reads are fresher than A's.
    Risk: more lock traffic (each read a lock), and a call can see a change between two reads.
  - **B. The lock split per zone**: the note rules it out (deadlocks against today's single lock
    order), and a script reads across zones (a zone's equipments, the sunlight). Rejected.
  - **C. As is, with shorter limits**: a 50 ms call and 100 ms per turn still hold the radio for
    100 ms, and the call limit is the recipes' (Sowel's `motion-light` measured 83 ms at 160 MHz).
    Rejected.
- **Which thread runs the recipes**: the `script` thread, as the note says (it keeps its name, its
  32 KB PSRAM stack, its liveness counter and `script-stuck`), moved to core 1 at priority 2. The
  API's writes it ran go to a new `api` thread rather than back to the 10 KB workers: a body nested
  to serde_json's recursion limit is not measured on 10 KB, and the router has no depth guard
  (inbox). A third layout, the `script` thread serving both the recipes and the writes, was turned
  down: a write would wait up to 200 ms behind any recipe call, which the done-when forbids.
- **The engine's priority is not raised**: its read already blocks; the recipes task below it is
  enough. Priority 2 for the recipes: below the engine's 5, above the idle task.
- **The settles become asynchronous** (a short window where `GET` shows stale settings), rather than
  run in the request with the lock held, which would keep the API waiting on recipe calls.
- **The state read through a source** (an `Arc` per instance on the engine side) rather than a copy
  of the state, which 098 removed to save 8 KB, or a call into the task, which would wait.
- **`SCRIPT_TURN_LIMIT_MS` kept as a burst bound** (yield one tick after 300 ms of calls), so core
  1's idle task and the writes get their turn; its value unchanged.
- **The engine's stack to 16 KB and the `api` thread at 16 KB, each behind a gate**: the engine
  falls back to 24 KB of internal RAM, the `api` thread to 20 KB at most (its cap, margin 0 KB);
  past it the build stops for the user. The PSRAM sum corrected for the two stacks it left out,
  giving +4 KB.
- **A recipe write waits on the worker that received it**, not on the `api` thread, so no other
  write queues behind it; the 5 s bound covers only the wait to be taken, so a 503 never leaves a
  change made (a retry cannot make a duplicate).
- **Past 16 settles waiting, a generic check that disables** rather than a bounded set of every
  deleted id (64 equipments and 32 zones, about 6 KB in the engine's worst case, which 098 leaves
  531 B under its ceiling before its own gains): a stated, counted loss in a case that needs the
  recipes task to be far behind.
- **One spec, built in two stages**: stage A (core and host: R1 to R7, R10, on the Mac, no flash)
  then stage B (firmware: R8, R9, R11, QEMU gates), each with its own implementer brief and review;
  one pull request, merged after the box check with the user. The reviewer's split into 099a and
  099b was weighed: stage A alone would leave the box with an engine that no longer runs recipes
  and no task to run them.
- **The deviations listed in `docs/sowel-subset.md`** (the 503 and the settle's timing), beside
  the safe mode's 503, rather than only in this spec.
- **The 2026-11-28 inbox line** (a 306 ms call): this spec removes its likely cause (a call waiting
  on the lock held by an install); the roadmap review closes it once the box shows no call over
  200 ms with an install running.
- **Step 3's threshold**: `lock wait` above 20 ms on the box after this spec.

## How the user will check it

On the Mac (`cargo run -p solite-host -- --sim scenarios/garage.json --serve --speed 10` with
`--recipe-script crates/core/tests/fixtures/scripts/slow-190.js`, a test script added by this spec):
the interface stays responsive while the slow recipe runs; at the stop the `load:` line shows `lock
held` in a few ms and `recipe call` at about 190 ms; `GET /api/v1/system/resources` shows
`recipeQueue`.

On the box, with the user (a flash of the radio image with `--keep-storage`, the user's yes): one
pass of the interface and a motion on the box's sensor; the `load:` and `heap:` lines read against
spec 080's (lock held 12.3 ms, away 19.3 ms), and the supervisor's reason at the next boot.

## Input from spec 095 (2026-12-02, before the build)

While building spec 095 (fat LTO), the engine thread's 32 KB stack overflowed with a script running at
QuickJS's 16 KB limit (34,136 B used in a probe), writing over a mutex next to the stack; two
`#[inline(never)]` (`apply_batch` out of `run_metered`, `install_step`) bring it to about 27 KB. This
spec moves QuickJS to the `script` thread and lowers the engine's stack to 16 KB: the build measures
the high-water mark of the `engine` and `script` stacks in QEMU with fat LTO and a script at its depth
limit, and keeps at least 4 KB unused on each, or raises the stack and says so in the memory budget.

## Build notes (2026-12-02)

What the build did differently from the text above, and why (the living spec and D124 hold the
final figures):

- **The job steps are messages, not closures.** `ScriptThread::step(LoadStep) -> Option<LoadAnswer>`
  replaces `run(&mut dyn FnMut(&mut RecipeRunners))`: the core forbids `unsafe`, and a closure
  that borrows the caller's locals cannot cross to the task's thread without it. A `LoadStep` owns
  its data (the script's source, at most 32 KB, in one buffer); the tests lend the task with
  `Lend`, the programs go through the `TaskInbox`.
- **The engine's stack is 24 KB, not 16 KB.** In QEMU the loop and the realistic home's load use
  12.5 KB of it: 16 KB left 3,832 bytes unused, 300 under the gate of 4,096. The internal saving
  is 8 KB, not 16 KB (`docs/memory-budget.md`).
- **A JSON depth guard (decided 2026-12-02, after the `api` gate failed at its 20 KB cap).** A body
  of a recipe write nested 127 levels needed about 64 KB of stack in the router (65,232 bytes
  measured on a probe stack of 96 KB, QEMU); the same body overflowed the old 32 KB `script`
  thread, so this was not new. The router now refuses with 400 `JSON nested too deeply`, before any
  parse, a body declared JSON nested beyond `MAX_JSON_DEPTH` = 16 (one pass over the bytes counting
  `[` and `{` outside strings, no allocation), on every route that reads a JSON body: the public
  routes (`/auth/*`, `/system/sowel/pair`), the accounts', the recipe jobs' install by repository,
  and the general dispatch (`body_refusal`). Sowel's real bodies stay under 8 levels (a mode's
  actions, a recipe's parameters with a list of schedules): 16 is a margin of two. Tests:
  `crates/core/tests/json_depth.rs` (at the limit passes, one over is 400 with no parse, brackets
  in a string not counted, one route of each kind). Measured in QEMU with a body at the limit: the
  router needs 10,128 bytes (the create alone 4,048): the 10 KB workers would keep nothing, so the
  writes **stay on the `api` thread**, which goes back to **16 KB** as the spec first said
  (6,256 bytes unused, gate 4,096); the PSRAM worst-case margin is +4 KB again, not 0.
- **`MAX_PENDING_SETTLES` is 8**, the spec's own fallback: with 16 the engine's worst case
  (`memory_worst_case.rs`, which now queues the settles at their bound) went over its 1 MiB
  ceiling. It is 679 bytes under it with the 8 settles and the mode runs queued.
- **A settle keeps the equipment's name to 64 bytes** (as written), which shortens the log line
  `Equipment removed from settings: <name>` for a name of multi-byte letters over 64 bytes (it was
  cut at 200 bytes).
- **A mode's recipe actions** (`recipe_toggle`, `recipe_params`) call the recipes, so they run on
  the task, not in the request (the spec did not name them). The request runs the orders and
  queues one marker per activation (`ModeRun`: the mode and, for `apply-to-zone`, the zone; ids only:
  8 activations, a new one withdrawing its mode's waiting run so the latest wins, and 8 pairs); the task reads the mode's impacts again and merges the actions per instance in
  order (last toggle wins, params merged key by key over the instance's own at run time). The
  first version queued each action and dropped the ninth (review: 16 instances disabled by one
  mode lost 8); copying the params (up to 8 KB, the impacts file's cap) went over the 1 MiB
  ceiling by that much, the markers cost a third of a KB (`memory_worst_case.rs`). A ninth
  pair is 503 `Recipes busy` (`apply-to-zone`); an activation is never refused.
- **The `script` thread's work-waiting count** is the flag the task sets before each unit and
  clears just before its idle wait, plus `TaskInbox::unanswered()` read live (the bell the engine
  rings at each turn, a write, a load step): a hung unit, or a thread parked on an idle box by the
  spec 081 hook, shows as waiting with no beat and is restarted by the watch.
- **The depth guard scans every body that goes to the JSON parser**, whatever its method and
  declared type (a PATCH as `text/plain` included); the binary uploads never go through it.
- **The host's `--speed` scales the simulated radio only** (its clocks are real), so the host
  passes 1 to the task; `serve` divides the waits by the speed it is given, and the test gives it
  a clock that runs 10 times faster.
- **`Date` is pinned inside a call**, so `slow-190.js` and `reads-190.js` spend their time by
  counting, the test replacing `ITERATIONS` and `READS` by the count that takes 60 ms (15 ms for
  the reads) on its machine: calls of 190 ms failed the recipe on a machine busy with other work
  (the engine stops a call at 200 ms). The assertions read `recipe call` ≥ 40 ms.
- **`RecipeRig` is `Rig`'s task** (`rig.task`, `rig.step_all()`, `rig.settle()`, `rig.start_recipes()`);
  the settle tests call `rig.settle()` (the settle alone) where the spec says `step_all()`, so that
  the events and timers keep waiting for the next turn as they did.
