# Plan: Spec 088

## Steps

- [x] 1. Living spec updated (the delta; the final figures left as marked placeholders until step 8)
- [x] 2. The feature branch's first commit, at main's code (no change to the shim or the runtime): the golden file. The hostile matrix of R5 runs through today's
      `ScriptRecipe` at the `Recipe` trait level, and `fixtures/shim_golden.json` and
      `shim_golden.rs` are committed. Then the baseline:
      - the engine study's next-context line with Rust-side bytes, and the shared-context layout
        removed;
      - `depth-host.js` extended (R9);
      - the QEMU `admission` line;
      - QEMU, `engine_layouts`, `memory_worst_case`, and the time over 5 runs, recorded in the
        "before" column.
- [x] 3. Piece 1 (built with 2, 3 and 4 in one go, see the table): `book.rs` with the state text (and the restore at start), timers (saturating due
      times), `now()`'s fields; `N` with these operations; the thin layer calls them. Golden file
      green. Measured
- [x] 4. Piece 2: subscriptions and event dispatch from the book; callbacks by id (`fns`, `call`,
      `drop`); the callback contract; `MAX_HANDLERS`; the generation. Golden file green. Measured
- [x] 5. Piece 3: `wfJson` in Rust, `toWellFormed` and `isWellFormed` bound, argument checks,
      `ROOM`/`LOG`/`FAIL` on `CallCx`, `settle`, `End` built from the book, `validate_end` as an
      invariant; the tamper test rewritten. Golden file green. Measured
- [x] 6. Piece 4: the per-instance API with the generic wrapper `W` and the five others; the function
      count checked against R6 (the design goal 8 KB per context). Golden file green. Measured
- [x] 7. The book at its bounds in `memory_worst_case`. `B` printed, and the engine's assertion
      checked less `B`. Rule: if `B` > 64 KB, make the book smaller; if still over, stop and report
- [x] 8. The ceiling. `S`, `D`, `G`, `B`, `L`, `C`, `SHARED_MEMORY_LIMIT = C − B` computed (R7).
      Rule: if `L` < 64 KB, stop and report. Otherwise set the constant and run the QEMU phase at the
      new limit (admission line, stacks, internal RAM)
- [x] 9. Time over 5 runs (R9): the QEMU average per call and the Mac burst median within 10 %; the
      maximum against 200 ms only
- [x] 10. Docs:
      - D115 with the figures and the sub-pieces kept in JS; D88's title;
      - memory-budget: :27-29, :74, :76, the arithmetic at :81-82, and the internal RAM row near
        :100;
      - architecture; the "No longer true" list;
      - the specs-index row `| 088 | shim-native | The shim's bookkeeping in Rust, the scripts' line lowered by the net saving | 2026-12-.. | done |`;
      - the roadmap K5 row and one inbox line: "the line tables (`pc2line`) dropped through a
        vendored define, about 2 KB per context".
- [x] 11. Box: not in this spec (no flash). The `scripts:` line is read at the next box session

### Measures by piece (filled by the build)

The pieces 1 to 3 were built together (the book and the thin layer depend on each other); the column
"pieces 1-3" is that state (every method a closure), "piece 4" the API bound to the native function,
"at the new limit" the final code (fewer functions, compact book, alias bound of 512 bytes, no line
tables, native stack check, collector rule). One QEMU run each, except the before and final time over
5 runs. The "Rust-side" bytes of a context are the heap's block headers, not Rust code (the review of
2026-12-01); the intrinsics are in neither S nor D.

| Figure | before | pieces 1-3 | piece 4 | at the new limit |
| ------ | ------ | ---------- | ------- | ---------------- |
| Shim, first context, QEMU, heap's count (B) | 42,464 | 23,912 | 23,592 | 21,180 |
| Shim, next context, QEMU, heap's count (B; pass <= 18,444 with B = 36,864, goal 8 KB not reached) | 31,244 | 17,836 | 17,384 | 15,204 |
| Shim, next context, Mac (B) | 37,264 | 21,528 | 20,808 | 18,512 |
| JS functions of the thin layer (count) | 54 | 37 | 28 | 23 |
| Block headers per next context, Mac / QEMU (B) | 216 / 1,500 | 24 / 944 | 24 / 1,008 | 24 / 840 |
| `motion-light`, 4th instance, QEMU (B) | 9,080 | 5,392 | 6,080 | 6,208 |
| `motion-light`, per instance after the first, Mac (B) | 6,512 | 4,560 | 5,144 | 5,368 |
| 8 scripts' runtime, QEMU (B) | 779,064 | 622,592 | 626,164 | 595,672 |
| Admission: runtime - smallest share vs limit - 160 KB, QEMU (B) | 705,704 vs 753,664 | 564,772 vs 753,664 | 568,100 vs 753,664 | 540,704 vs 634,880 |
| Internal RAM lowest / dip with the 8 scripts, QEMU (KB) | 94 / 161 | 90 / 163 | 90 / 163 | 94 / 160 |
| Internal RAM lowest / dip with 16 `book-bounds` instances, QEMU (KB; gate 64) | | | | 208 / 56 |
| Engine / `script` thread stack unused with the extended `depth-host`, QEMU (B; gate 2,048) | 1,984 / 7,372 | 1,584 / 6,964 | 1,936 / 7,324 | 2,880 / 8,268 |
| Book bytes `B`, 16 instances at the bounds, Mac, R7's peak difference (B; cap 64 KB) | 0 | not measured | not measured | 36,864 (heap_bytes sum 27,632) |
| Engine worst case less books, Mac (B, ceiling 1,048,576) | 1,046,845 | | | 1,047,468 |
| Average per call, QEMU, 5 runs (us) | 8,243 (8,262 8,204 8,367 7,995 8,386) | 6,617 (1 run) | 6,696 (1 run) | 6,853 (7,095 6,950 6,588 6,881 6,751) |
| Mac 16-instance burst, median of 5 (us, mean per batch) | 1,514 (1,361 1,577 1,518 1,514 1,393) | | | 911 (912 929 905 911 910) |
| Maximum per call, QEMU (us; limit 200,000) | 92,317 | | | 85,583 |
| Sub-pieces kept in JS (< 512 B per context) | none | | | see D115 |

Ceiling: S = 16,040, D = 183,392, G = min(128,320, D) = 128,320, B = 36,864 (R7: the engine's peak with
the books, 95,012, less without, 61,272, rounded up; `heap_bytes` sum 27,632), L = floor16(91,456 B =
89.3 KB) = 80 KB, C = 816 KB, `SHARED_MEMORY_LIMIT` = 780 KB, margin L - 54 = +26 KB.
Slacks: S 3,240 B under its line; stack 832 B above 2,048 (main: 1,984); L 16 KB above 64 KB (G - B
25.3 KB above 64 KB); B 27 KB under its cap; engine worst case less books 1,108 B under 1 MiB;
admission 94,176 B; the room above the 8 scripts 203,048 B (138,440 before).

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `shim_golden.rs` | The hostile matrix of R5: each hostile value × each argument of each call; `cancel("1")`, `cancel(1.5)`, `cancel(NaN)`; `now()` with the clock set and not set, and with no sunlight; `home.equipment("\ud800")` in `validate`; `api.params` after `refresh`; zone and motion events; a `start` that throws; `console.log` at load; edges of state, lines, timers and pairs; `after(1e300)` alone and beside a nearer timer; the callback contract (`this`, `arguments.length`, a `then` seen or not by a later callback of the same call); a timer cancelled within its tick; a stale API object | Updates, deadlines, host log lines, error kind and text equal to the file recorded at step 2 (main's code), after every piece |
| `book.rs` (unit) | `state.set` of new keys, a replace, a delete, on the one text | Keys in first-set order; a replaced key keeps its place; the text is `{"k":v,...}`, spliced in place |
| `book.rs` (unit) | State at 511, 512 and 513 bytes with ASCII and multi-byte keys and values, and with an escaped lone surrogate | 512 kept; 513 refused `state is over 512 bytes`, the text unchanged; `wfJson` leaves the length unchanged |
| `book.rs` (unit) | The state scanner on a text whose nested values hold `"k":` look-alikes (`{"a":{"k":1},"k":"\"k\":2"}`) and keys with escaped quotes (`"a\"b"`) | `get`, `set` (replace) and `delete` find the top-level key only; nested look-alikes and escaped quotes are left alone |
| `book.rs` (unit) | A refused `state.set` on a text of 500 bytes | The new length is computed before splicing; the text and its capacity are unchanged (`heap_bytes()` the same) |
| `book.rs` (unit) | `wfJson` on `\ud800`, `\udfff`, `\\ud800` (an escaped backslash), a valid pair written raw | The first two become `�`; the others are left alone |
| `book.rs` (unit) | 16 timers, then a 17th | `Too many timers (at most 16)`; nothing added |
| `book.rs` (unit) | `after` with a delay of `u64::MAX` ms at a large `mono` | `due` saturates, no overflow; the `End` carries a time past 2^53, and `validate_end` answers `bad end of call: a timer's time is out of range` |
| `book.rs` (unit) | `every` 1 s, the clock jumps 5.5 s | Fires once; next due at `mono + 1000` |
| `book.rs` (unit) | `at(7, 30)` while the clock is not set, then the first call with the clock set | Not fired before; `last` set at that call; fires at the next 07:30 (`next_at`) |
| `book.rs` (unit) | `at` with hour 24, minute 60, hour 7.5 | Refused `at: expected a time like "07:30"` |
| `book.rs` (unit) | A tick with two due timers, the first one's callback cancels the second | The second is not fired; its entry freed |
| `book.rs` (unit) | `now()` fields in a zone with DST, across midnight, before the clock is set, with no sunlight | `localTime` `HH:MM` and `localWeekday` (0 Sunday) of the zone; both `null` before the clock is set; the sun fields as `sunlight()`; keys in today's order with `time` first |
| `book.rs` (unit) | `End` with nothing changed | No `s`, no `l`; `d` with the earliest monotonic due time and the `at` list |
| natives | Each row of R4's table, valid and refused | Same text, class (`Error` or `TypeError`) and order of checks as the golden file |
| natives | `order` with `undefined`, a function, and a value whose text Rust cannot parse | TypeError `order: the value cannot be sent` from the thin layer for the first two; Error with the same text from Rust for the third |
| natives | A slot given as a symbol, as an object with a `toString`, as a number | As the golden file (coerced as a property key) |
| natives | `cancel(1)` on an existing timer, `cancel("1")`, `cancel(1.5)`, `cancel(NaN)` | `true`, then `false`, `false`, `false` |
| natives | `state.get` and `state.delete` with a missing key, a number key, a lone-surrogate key | `undefined` / `false` for missing; `String(key)` as today |
| natives | A log line of 401 units with a pair at 399-400; a lone high surrogate at 399 | Cut at 399 in both cases; U+FFFD for a lone half elsewhere |
| natives | 21 and 22 log lines in one call; `log` with a throwing `toString` after the 20th line and outside a call | 20 kept and `Log lines dropped` (warn); no throw in either case |
| natives | `on` with an alias holding a lone surrogate, with 65 bytes; the 33rd pair | `on: the alias is not valid text`; `on: the alias is over 64 bytes`; `Too many listened equipments (at most 32)` |
| natives | The 33rd handler, `on`, `onZone` and `onMotionReport` mixed | `Too many handlers (at most 32)`; nothing added |
| natives | `get` of a list slot, a single slot, and a zone slot (`motion`, `luminosity`, `motionSensors`, `other`) | An array; the first value; the zone's values; `Unknown zone data: other` |
| natives | A forged handle in `N` | The recipe fails: `called the engine with a handle that is not its own` |
| natives | A text Rust cannot convert reaches `N` (forced in a unit test of the conversion helper) | A thrown JS error; no panic |
| natives | `after`, `cancel`, `state.set` and `on` called from inside a timer callback and a handler | No deadlock; the book holds the changes; the listen set is sent at the end of the call |
| natives | Two instances of one recipe, A's API object called during B's call | The timer or state goes to A; the log line goes to the call under way (B) |
| natives | A script that rewrites `Function.prototype.call` and `String.prototype.toWellFormed` at load, then logs a lone surrogate and sets an alias with one | Same outcomes as without the rewrite (bound at load) |
| `runtime.rs` | Callback contract: a timer callback, an `onZone` handler, an `on` handler and a motion handler that each record `this` and `arguments` | `this` `undefined`; `arguments.length` 2 in every case (as `guard`'s `fn(a, b)` today); a timer gets (`undefined`, `undefined`), `onZone` (value, `undefined`), `on` and motion (value, equipment id); never `null` |
| `runtime.rs` | Two handlers on one event, the first schedules a `then`; the second records whether the `then` ran | The `then` has not run when the second handler runs; it runs once after the last callback |
| `runtime.rs` | `call` on an id whose entry was freed (an `after` cancelled from JS between the choice and the call) | Nothing runs, no error |
| `runtime.rs` | A stale API object: the instance stopped, its handle reused by `start_with_state`, the old object calls `after`, `state.set`, `on`, `get` | The new instance's book is unchanged; `get` answers by handle, as the golden file; the stale `after`'s return value is the one accepted difference (Edge cases) |
| `runtime.rs` | Event dispatch: two handlers on one alias, one equipment outside the slot, a handler added during the event | The two called in order for the equipment in the slot; none for the outsider; the new one not called for that event |
| `runtime.rs` | A call whose first callback fails the recipe (stack overflow) | No further callback runs; the recipe fails with `stack overflow` |
| `runtime.rs` | A promise rejected and not handled; one handled later in the same call; a stack overflow inside a `then` | `Script error: <message>`; nothing; the recipe fails, as today |
| `runtime.rs` | `validate` that logs | The lines are dropped (call output on `CallCx`, no instance) |
| `runtime.rs` | The restore at start of `{"b":1,"2":1.0,"a":"x"}`; of a state that is not an object | Keys `2`, `b`, `a`, values `1`, `1`, `"x"`; no state |
| `runtime.rs` | `refresh` that removes an equipment from a slot | Its pairs go; the listen set is sent again; the handler fires for the remaining ones; `api.params` stays the object given at start, as today |
| `script_recipes.rs` | The tamper script (`Object.prototype.toJSON`, rewritten `JSON`, rewritten entry) | The recipe runs on; the state served is what `api.state` wrote (Changed, R10) |
| `script_recipes.rs`, `script_engine.rs`, `script_memory.rs` | Every existing test | Pass with their texts unchanged (except the tamper test) |
| the catalogue | `motion_light.rs`, `motion_light_dimmable.rs`, `presence_heater.rs`, `presence_thermostat.rs`, `schedule_on_off.rs`, `state_trigger_light.rs`, `state_watch.rs`, `switch_light.rs`, and `big-recipe` | Pass with the sources unchanged (`git diff main -- recipes/scripts` empty) |
| `engine_layouts.rs` | The study with the real `N` and the thin layer | Prints the first and next context with Rust-side bytes; the shared-context layout gone |
| `script_memory.rs` | `motion-light` with 0, 1, 3 and 4 instances | The cost per instance not above its baseline (Mac) |
| `memory_worst_case.rs` | 16 instances with the book at every bound (a 512-byte state, 16 timers, 32 handlers, 32 aliases of 64 bytes, 32 pairs; 20 lines of 1600 B in a call) | `B` printed and ≤ 64 KB; the engine's peak less `B` under 1 MiB |
| `memory_worst_case_checks.rs` | 8 scripts pushed to 85 % of the Mac's limit, 16 instances | Pass at the new limit |
| `recipe_install.rs` | The runtime holding the new limit less 160 KB, then 1 byte more | Admitted; refused `Not enough room in the script engine for <id>: ...` with the new figures |
| `script_recipes.rs` | The 8 catalogue scripts loaded one after another through the admission rule at the Mac's limit | All 8 admitted |
| `box_session_script.rs` | The script-phase check with the `EIGHT` sample at the new limit; a runtime 1 byte over; an admission line that fails | Pass; refused `above the <n> KB limit`; refused for admission |
| QEMU script phase | The full phase at the new limit | 8 scripts loaded; runtime under the limit; the admission line passes; internal RAM above 64 KB; both stacks above the 2 KB gate and within 512 bytes of the step-2 baseline, with `depth-host` calling `state.set` (nested value), `log` and `now()` at its deepest |
| QEMU / Mac (R9) | The average per call over 5 QEMU runs; the Mac's 16-instance burst median over 5 runs | Within 10 % of the baseline; no maximum over 200 ms |
| Existing behaviour | `sh scripts/validate.sh --pre-merge` | Green |

## Validation

- [ ] Validate command green
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user (the QEMU before/after table and the budget line)
