# Plan: Spec 099

Built after spec 098 is merged (its R1 and R5 are relied on): rebase on main first. Two stages, one
pull request (spec, Decided in autonomy): **stage A** steps 1 to 9 (core and host, the Mac), **stage
B** steps 10 and 11 (firmware, QEMU), each with its own implementer brief and review. A critical
change (memory, firmware, threads): a Sonnet implementer per step group with a precise brief, an
Opus review aimed at the risks named in the spec (lock order, stack gates, PSRAM on core 1, the
settle's timing, the write slot's bound). Every long command through `sh scripts/quiet.sh`; every
threaded test with its own timeout (docs/agents.md, "No hang").

## Steps

- [x] 1. **Read and confirm** (no code): list every path that reaches a `Recipe` or the runtime
      (`natives`, `recipe.`, `script_runtime`, `with_engine`, `engine_reads_home`, `ScriptThread`,
      `start_recipes`) into the plan's notes; confirm ESP-IDF's default thread priority (5) and
      `CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1`, and that `pthread_mutex` is a FreeRTOS mutex with
      priority inheritance that hands it to the highest waiter at release (ESP-IDF's `pthread.c`);
      that QuickJS measures its stack limit from the calling thread at each call
      (`JS_UpdateStackTop`, `limits.rs:272`), else the task updates it before each call; measure the baseline (Mac: `lock_time` and
      `engine_load` with 16 instances; QEMU: the script phase's stacks) and write it in D124.
- [x] 2. **Living spec, D124, memory budget, architecture**: the delta of spec.md applied first.
- [x] 3. **SDK**: `StateSource`, `Recipe::state_source` (no default); every implementor (scripts,
      the core's test recipes).
- [x] 4. **Core, the split** (R2, R5): `RecipeRunners` and `RunnerFigures`; `RecipeEngine` without
      `Recipe` objects; the books as `Arc<Mutex<Book>>`, the state sources, `state_of` and
      `write_kept` through them; `RecipeRig` in the tests' support and the existing tests moved to
      it (R7's list), `lock_time.rs` rewritten.
- [x] 5. **Core, `LockedHost` and the call context** (R4): `NativeHost`'s code run inside a short
      lock per method; `book.fire` and `next_at` on the context's time zone.
- [x] 6. **Core, `RecipeTask`** (R3): units, plan/call/apply, the order (a)-(e), the burst yield,
      `Idle { until }`; the `TaskInbox`; `LoopRecipes` (`Inline` capped at 64 units, `Doorbell`) in `run_metered`, `run_recipes`
      removed; the counters; the two `LoadMeter` maxima and the `load:` line.
- [x] 7. **Core, the API** (R6): `Reply::RecipeWrite` for the instance writes (and the Sowel routes
      that make or change one); settles queued with the merge; `recipeQueue` in
      `/system/resources`; `Reason::ApiStuck` (code 16).
- [x] 8. **Core, jobs and boot** (R7): the load steps as units, the boot load building the
      runners, the first unit starting the instances.
- [x] 9. **Host** (`crates/host/src/serve.rs`): the `recipes` thread with `Doorbell` under
      `--serve`, its wait divided by `--speed`, the write handed through the inbox (5 s to be
      taken), the recipe jobs' `ScriptThread` through the inbox (`:463`), `Inline` without `--serve`; the test scripts
      `slow-190.js`, `loop-200.js`.
- [x] 10. **Firmware** (R8, R9, R7): `job_thread::spawn` with core and priority; the `script` thread
      as the recipes task (core 1, priority 2, PSRAM 32 KB); the `api` thread (core 0, PSRAM
      16 KB) with the old `script_loop`; `Watched::Api`; the engine's 16 KB; `ScriptFiles` over
      `JobStorage`; the `heap:` line's stacks; the QEMU image (`simulated.rs`, `script_phase.rs`)
      running the recipes on the `script` thread on core 1 with the burst and the gates.
- [ ] 11. **Stack gates** (QEMU): engine ≥ 4,096 B unused at 16 KB; `api` ≥ 4,096 B at 16 KB with
      the deepest write and a body nested 128 levels; `script` ≥ 2,048 B with `depth-host`. A gate
      that fails: the engine 24 KB, the `api` thread 20 KB (its cap); the figure in D124 and the
      memory budget; the `api` gate failing at 20 KB stops before the merge (spec R8, R11).
- [x] 12. **Search and correct** what the change makes false (feature skill 3.4): the names of the
      spec's "No longer true", plus the code's doc comments.
- [ ] 13. **Validate** (2026-12-02: after the JSON depth guard, see spec.md, Build notes): `sh scripts/validate.sh --changed` while building, `--pre-merge` before the
      pull request; QEMU (`sh scripts/quiet.sh sh scripts/qemu.sh`).
- [x] 14. **Box check with the user** (flash only on their yes): one pass of the interface and a
      motion; the `load:`, `heap:` lines and the supervisor's reason; the result written in
      spec.md.

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `recipes/task.rs` | Nominal: one motion event, one `motion-light` instance, `Inline` | The light's order queued, the state and log applied, the same as before this spec (the existing `script_recipes.rs` scenario) |
| `recipes/task.rs` | No lock during a call: a native test recipe whose `on_event` spawns a thread that must take and release the home lock within 100 ms | The thread succeeds (it would time out if the lock were held); the test fails after 2 s, never hangs |
| `recipes/task.rs` | Unit order: a write, a settle, a restart due and two events all waiting | Served in the order write, settle, restart, event 1, event 2 |
| `recipes/task.rs` | Burst: calls of 120 ms each, three in a row | `step` answers `Yield` after the third (360 ms ≥ 300), not before a call finishes |
| `recipes/task.rs` | Idle: no work, a timer due in 400 ms | `Idle { until }` = that due time; nothing earlier than 1 s ahead otherwise |
| `recipes/task.rs` | Apply finds a different handle (test hook: the instance restarted between plan and apply) | Intentions dropped, orders pushed stay, a debug line |
| `recipes/locked_host.rs` | A value changed between two reads of one call (the test changes the home from another thread between them, through a barrier) | The first read the old value, the second the new one |
| `recipes/locked_host.rs` | `order()` answers: sent, disabled, no binding, refused, queue full (33rd) | The same `[{id, reason}]` as today |
| `recipes/locked_host.rs` | Time zone changed during a call | `now()` and `at` timers of that call use the zone of its start; the next call the new one |
| `recipes/locked_host.rs` | Lock order: a `GET` reading a state (home → book) while the task fires a timer (book held) on another thread, 1,000 rounds | No deadlock (each round under 1 s, the test's own timeout 30 s) |
| `recipes` ordering | Two instances ordering the same light in one event, then one instance getting two events | Orders queued in the call order; the state and logs applied in event order |
| `recipes` state source | `GET /recipe-instances/:id` while the instance's recipe is in a 190 ms call | Answers in under 50 ms with the state of the last applied call; equal to 098's `Recipe::state` |
| `recipes` queues | 129 events queued with the task blocked (test hook) | The oldest dropped, `recipeQueue.dropped` 1, `waiting` 128 |
| `recipes` queues | 129 carried deliveries | Same policy for the carried queue, counted in `dropped` |
| `recipes` settles | 16 equipment deletions queued, then a 17th, before the task runs | The 16 settled as today (pruned, `Equipment removed from settings: <name>`); the 17th becomes the generic check: the instance whose settings became invalid is disabled with the generic reason, not pruned; `settlesMerged` 1, the log line |
| `recipes` settles | The same deletion queued twice | Queued once |
| `recipes` settles | A write waiting while a settle of 4 instances runs | The write is taken after the settle's sub-unit in progress, before the next |
| `recipes` settles | Equipment deleted, `GET /recipe-instances` before and after one `step` | Before: the old settings; after: pruned (spec 024's result unchanged) |
| `api` recipe writes | `POST /recipe-instances` while a 190 ms call runs | Answered after it, under 1 s, the same body and status as before |
| `api` recipe writes | The task blocked for good before taking it (test hook), a create | 503 `{"error":"Recipes busy"}` after 5 s, no instance created (a 5 s test with its own 10 s timeout) |
| `api` recipe writes | The task takes the create, then a hook holds it 6 s | 201 after 6 s, never 503; one instance |
| `api` recipe writes | A light order while a recipe write waits behind a 190 ms call | The order answers in under 100 ms |
| `api` recipe writes | Task not started | 503 `Recipes busy` at once |
| `api` recipe writes | Two writes at once (two threads on the Mac) | Served one after the other, both answered |
| `api` resources | `GET /system/resources`, idle and during a 190 ms call | `recipeQueue: {waiting, dropped, settlesMerged}` numbers; `scripts[]` and `runtime` from `RunnerFigures`, the same as before the call started, updated after it |
| `recipes/locked_host.rs` | Fairness: a recipe calling `get` in a loop for 190 ms while the engine turns (threaded) | The engine's `lock wait` < 20 ms |
| `engine` `Inline` | A recipe whose restart keeps failing, units answering `Worked` | `after_turn` returns after 64 units or a `Yield` |
| Host `--speed 10` | A recipe timer of 10 s of scenario time | Fires after about 1 s of real time (within 300 ms) |
| Boot | The first events after the boot | Delivered to instances already started (the boot waited for the start unit) |
| Safe mode | A boot in the safe mode | The `script` thread not started; non-`GET` requests answer as today on the `api` thread |
| `engine` (threaded, `crates/core/tests/recipes_off_lock.rs`) | 16 instances of `slow-190.js` woken by one motion, `Doorbell` and a recipes thread; 50 simulated radio frames and 20 `GET /equipments` meanwhile | Engine `lock held`, `lock wait` < 20 ms; `away` < 100 ms; each `GET` < 100 ms; `recipe call` ≥ 190 ms in the `load:` line; all 16 calls run; test timeout 60 s |
| `engine` (threaded) | The same with `loop-200.js` (loops to its 200 ms limit) | The recipe fails (`Script recipe failed: ...`) as today; the same bounds |
| `engine` (threaded) | Baseline: the same scenario through `Inline` on the engine's thread (today's behaviour, kept for the comparison) | `lock held` ≥ 190 ms: the test proves it measures the difference |
| `engine/load.rs` | The line with the two new fields; zero; rounding; saturation | `..., save 0.0 ms, recipe call 0.0 ms, recipe lock 0.0 ms`; the existing four tests updated |
| `supervisor` | `api-stuck` code 16, counted toward the safe mode; reason text | As the other stuck reasons; the order `script`, `api`, `recipe`, `live`, `workers` |
| `recipes/install/job.rs` | An install's load while a 190 ms call runs | The load waits for the call, runs with no home lock (a concurrent `GET` answers during the load), the recipe listed after |
| `home/script_install.rs` | Boot: three installed scripts, enabled instances | Loaded before the task; started by its first unit; the same lines as today |
| Firmware `scripts.rs` | A failed script's restart reads its file from the PSRAM-stack task (QEMU) | The read goes through `JobStorage`; no `flash access from a PSRAM stack refused` line |
| QEMU script phase | Recipes on the `script` thread, core 1, PSRAM stack; realistic home; 16-instance burst | Completes, no reset (smoke check for the 2026-11-27 restart, QEMU does not model the cache); the three stack gates printed and passed |
| Unchanged behaviour | Every existing recipe test (`recipes.rs`, `script_recipes.rs`, `recipe_settle.rs` with its settle step added, `recipe_state_kept.rs`, `recipe_install.rs`, `script_engine.rs`, 098's `shim_golden.json`, `memory_worst_case.rs`, `memory_ceiling.rs`, `lock_time.rs`) | Pass through `Inline`; the worst case under its ceiling with the new state sources and settles counted |

## Validation

- [ ] `sh scripts/validate.sh --pre-merge` green
- [ ] QEMU run green with the stack gates
- [x] Agent review (Opus `code-reviewer`) done, blocking findings fixed (2026-12-02, in the pull request)
- [x] Box check with the user (flash on their yes): `load:`, `heap:`, no `TG1WDT` (2026-12-05, spec.md)
- [ ] Demo seen and approved by the user
