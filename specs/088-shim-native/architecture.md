# Architecture: Spec 088

## Overview

```
before:  engine ──call(entry.event/tick/start)──▶ shim.js (per context, about 35 KB compiled, 54 functions)
                                                    │ handlers, pairs, timers, state, logs, now(), wf/wfJson/u8len,
                                                    │ argument checks, end-of-call summary (JSON text)
                                                    └──▶ __host: 10 natives (get, order, zone, sun, offset, atNext, dur, facts, zoneFacts)
         engine ◀── end() JSON text ── serde parse ── validate_end ── apply

after:   engine (runtime.rs) ── chooses handlers/timers in the book ──▶ thin layer entry `call(h, id, a, b, drop)`
                                                                         │ guard(fns[h][id]) → the script's callback
                                                                         └──▶ N(op, h, gen, ...)   one native per context
                                                                                 └──▶ book.rs (per instance, Rust heap, bounded)
                                                                                      CallCx (per call: clock, logs, dropped, fail)
         engine ◀── End built from the book and CallCx (no JSON) ── validate_end (an invariant) ── apply
```

One call, after the change (event kind 1):

1. `ScriptRecipe::call` sets up `CallCx`: host, instances, gate, named ids, the call's clock (mono,
   wall, clock set) and the call's output (logs, dropped, fail). It applies the `begin` rule for
   `at` timers.
2. Rust copies the handler ids that match: alias equal, equipment in the slot's current ids. For
   each, unless the call has failed: `entry.call(h, id, value, equipmentId)`. Missing arguments are
   `undefined`. No promise job runs between two callbacks.
3. Inside a callback, the script calls `api.after(...)`. The method, a closure of the
   callback-taking wrapper, checks `fn`, calls `N(AFTER, h, gen, delay)` and stores `fn` in
   `fns[h][id]`. Rust takes the book's lock only for that write.
4. The pending jobs run once (`execute_pending_job`), as today. Then `entry.settle()` turns the
   rejections never handled into log lines or a failure, through `N`.
5. Rust builds `End` from the book and `CallCx`. `validate_end` checks it (an invariant, and today's
   failure for a due time past 2^53), then `apply` runs as today.

`tick` works the same way, one timer at a time from a copy of the ids. Before each one, Rust checks
the timer is still in the book and applies its update: an `after` dropped (`drop` = true), `every`
moved on, `at`'s last instant set.

## Data

| Name | Type | Where | Bound |
| ---- | ---- | ----- | ----- |
| `Book` | struct per instance: `gen`, `handlers`, `aliases`, `timers`, `tid`, `state`, `last_state`, `dirty` | `crates/core/src/recipes/script/book.rs`, held in `runtime.rs`'s `Instance` behind a `Mutex` (`Send` under rquickjs' `parallel`) | below |
| `gen` | `u32`, the instance's generation, new at each start (R3) | `Book` | — |
| `Handler` | `{kind: Equipment(slot index u8) \| Zone(alias enum) \| Motion, alias: u8, fn_id: u32}` | `book.rs` | `MAX_HANDLERS` 32 (new, `limits.rs`) |
| `aliases` | one `String` and the offsets of up to 32 distinct aliases | `book.rs` | 32 × 64 bytes |
| `Timer` | `{id: u32, kind: After \| Every \| At, due: u64 ms (saturating), period: u64 ms, hour: u8, minute: u8, last: Option<u64> ms}` | `book.rs` | `MAX_TIMERS` 16 |
| `state` | one `String`: the serialized object before `wfJson`, keys in first-set order, spliced in place | `book.rs` (replaces `Instance::state`) | `MAX_STATE_BYTES` 512 |
| pairs | not stored: counted from handlers × slot ids at `on` and at the end of a dirty call | — | `MAX_LISTEN_EQUIPMENTS` 32 |
| call output | `logs: Vec<(u8, String)>`, `dropped: bool`, `fail: Option<String>` | `CallCx` (per call; `validate` and handle-less `log` write here) | 20 lines of ≤ 1600 bytes |
| `CallCx` clock | `mono: u64`, `wall: u64`, `set: bool` | `runtime.rs` | — |
| the callbacks | `fns`: a per-instance object `{id: function}` | the recipe's context (QuickJS heap, the recipe's share) | one per live handler or timer |
| `N` | one native function per context, `N(op, h, gen, ...)`; `op` a small integer | `runtime.rs` `register` | one `Box<ClassCell>` per context |
| `SHARED_MEMORY_LIMIT` | `C − B`, written `N * 1024` | `crates/core/src/recipes/mod.rs` | — |

The operations of `N`: `ON`, `ON_ZONE`, `ON_MOTION`, `GET`, `ORDER`, `AFTER`, `EVERY`, `AT`, `CANCEL`,
`NOW`, `ST_SET`, `ST_GET`, `ST_DEL`, `ROOM`, `LOG`, `FAIL`, `FACTS`, `ZONE_FACTS`. `sun`, `offset`,
`atNext` and `dur` are no longer given to the context.

The thin layer's entries (one frozen object, hidden global as today): `def`, `validate`, `start`,
`call`, `settle`, `refresh`, `stop`, `rejected`.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/recipes/script/book.rs` | New: `Book` (with a doc-hidden `heap_bytes()`), `Handler`, `Timer`, the state text (splice, 512-byte rule, `wfJson` when served), `now()`'s fields, the tick and event choice, `End` from the book and `CallCx`; unit tests |
| `crates/core/src/recipes/script/shim.js` | Shrinks to the thin layer (R2): captures (bound `toWellFormed`/`isWellFormed`), `Date`, `console`, `recipe()`, `def`, `validate`, `makeApi` with `W` and the five other wrappers, `fns` by id, `call`, `guard`, `failureOf`, `msg`, `rejected`, `settle`, the 400-unit cut |
| `crates/core/src/recipes/script/runtime.rs` | `register` gives `N`; `Instance` holds the book; `CallCx` gains the clock and the call's output; `call` dispatches from the book, then `settle`, and builds `End` directly; `validate_end` kept; the generation checked |
| `crates/core/src/recipes/script/load.rs` | The restore of the kept state moves to Rust (intrinsic `JSON.parse`, `Object.keys`, intrinsic `JSON.stringify` per key); comments |
| `crates/core/src/recipes/script/limits.rs` | `MAX_HANDLERS` (32); comments |
| `crates/core/src/recipes/script/mod.rs` | `book` module; a `#[doc(hidden)] pub` entry that makes a context with the real `N` and the thin layer, for the engine study |
| `crates/core/src/recipes/mod.rs` | `SHARED_MEMORY_LIMIT` = `C − B` (last step); comments |
| `crates/core/tests/shim_golden.rs`, `fixtures/shim_golden.json` | New: the hostile matrix (R5) at the `Recipe` trait level; the file recorded at step 2, the branch's first commit, at main's code |
| `crates/core/tests/fixtures/engine_study.rs` | The real registration; the next-context line with Rust-side bytes; the shared-context layout (`factory_text`) removed |
| `crates/core/tests/engine_layouts.rs` | Prints the next-context figure; the shared-context test removed |
| `crates/core/tests/script_recipes.rs` | The tamper test (the recipe runs on); `MAX_HANDLERS`; the callback contract; the stale API object; the 8 catalogue scripts admitted one by one at the Mac's limit |
| `crates/core/tests/memory_worst_case.rs`, `memory_worst_case_checks.rs` | 16 instances with the book at every bound, `B` printed; the engine's assertion less `B`; texts naming 896 |
| `crates/core/tests/recipe_install.rs` | The admission rule's edge at the new limit |
| `firmware/src/script_phase.rs` | The next-context shim line (through the shared study); the `admission` line and its gate; both stack figures |
| `firmware/fixtures/depth-host.js` | Also `state.set` with a nested value, `log` and `now()` at its deepest |
| `scripts/lib/firmware.sh` | The admission line's check beside the 8 scripts' gate (it already reads `SHARED_MEMORY_LIMIT`) |
| `crates/host/tests/box_session_script.rs` | The `EIGHT` sample at the new limit with an admission line; the "above the ... KB limit" text; a case where the admission line fails |
| `ui/src/components/settings/ResourcesCard.test.tsx` | The sample answer's limit |
| `docs/living-spec/README.md`, `docs/memory-budget.md`, `docs/architecture.md`, `docs/decisions.md` (D115, D88's title), `docs/specs-index.md`, `docs/roadmap.html` | Delta, figures, internal RAM row, decision, row, inbox line (line tables) |

## Reused

- `next_at`, `parse_duration`, `read`, `order_one`, `resolve_sensors`, the slot allow-list
  (`CallCx::instance`, `equipments`), `Gate`, the shares and `Slot::begin/end`: unchanged.
- `with_call`, `throw`, and rquickjs' `Exception::throw_type` for the `TypeError`s.
- `ctx.json_parse` and `ctx.json_stringify` (QuickJS's intrinsics, which a script cannot replace)
  for `ST_GET` and the restore.

## Risks

- **The QuickJS boundary in rquickjs 0.14** (`parallel`, vendored `rquickjs-sys`).
  - A JS string with a lone surrogate does not convert to a Rust `String`: QuickJS writes it as 3
    WTF-8 bytes, and rquickjs runs `str::from_utf8` on them. The thin layer therefore makes such a
    text well formed (bound `toWellFormed`) or refuses it (`isWellFormed`) before it reaches Rust.
  - Any conversion error that still occurs becomes a thrown JS error, never a panic (R10).
  - Reading the raw bytes (`CString::as_str`) would be undefined behaviour, so it is not used.
- **GC rooting.** A JS function held in Rust (`Persistent`) is outside QuickJS's cycle collector,
  and a context dropped with one alive trips the runtime's "objects left" assertion. Avoided:
  callbacks stay in the context, by id (R3).
- **Re-entrancy.** `N` is called from a callback that Rust called. The book's `Mutex` is taken per
  operation and never held across a call into JavaScript. A test calls `after`, `cancel`,
  `state.set` and `on` from inside a timer and a handler.
- **Memory moves place.**
  - The book and `N`'s box are Rust heap. On the box, blocks of 512 bytes or less go to internal
    RAM (`sdkconfig.defaults:23`), the tight resource.
  - Each piece's table records the internal RAM's lowest and dip, and the Rust-side bytes.
  - `S` counts the Rust-side bytes, and `B` is counted on the scripts' line.
- **Stack.**
  - Rust code called at the deepest JS recursion (`ST_SET`'s splice, `NOW`'s offset and sunlight,
    `LOG`) uses native stack on the engine thread (32 KB, 3,292 bytes unused at the deepest,
    `docs/memory-budget.md:28`)
    and on the `script` thread.
  - `depth-host.js` calls them at its deepest. Both figures are recorded after each piece, with a
    the existing 2 KB gate and no more than 512 bytes below the step-2 baseline.
- **Crossing cost.** One Rust→JS call per callback fired, and one JS→Rust call per API call. These
  are read against the baseline (R9). The box is read at the next box session.
- **Exactness.** The key order of a restored state, the 400-unit cut, `cancel`'s strict equality, a
  symbol as a slot, a stale API object. The golden file (R5) is the referee, not a reading of the
  code.
- **The margin is thin by estimate.** `L ≈ 80 KB` (margin ≈ +26 KB) with the 8 KB design goal and
  `B ≈ 48 KB`. A miss on either moves `L` under 64 KB, which stops the build (R7).
