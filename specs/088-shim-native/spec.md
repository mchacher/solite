# Spec 088: Room for more recipes (the shim's bookkeeping in Rust)

## Context

Roadmap row "Room for more recipes", work note K5. Source: `inputs/note-shim-natif.md` (2026-11-29).

The shim (`crates/core/src/recipes/script/shim.js`, 505 lines, 21 KB of source) sits between a
script recipe and the engine. It translates the calls, protects the engine and keeps each
instance's accounts. Each script recipe has its own QuickJS context (D88), so the shim is compiled
once per recipe. It is the scripts' largest memory item:

| Measure | QEMU (32-bit, spec 057) | Mac (64-bit, 2026-12-01) |
| ------- | ----------------------- | ------------------------ |
| The shim in a context | +35,244 bytes | 41 KB in the first context (13 KB of atoms, shared by the runtime), 28 KB in each next one |
| What it is made of | | 54 functions: 12.7 KB of function headers, 5.5 KB of bytecode, 2 KB of line tables; 8 KB of objects |
| One `motion-light` instance | +9,952 bytes, then +5,124 for the second | |
| The 8 scripts of the script phase loaded together | runtime about 770 KB of 917,504 (spec 076: 769,624 bytes) | |

The worst-case PSRAM budget is −54 KB on paper (`docs/memory-budget.md`, the arithmetic under the
PSRAM table): engine 1024 + transport 64 + workers' stacks 40 + TLS 64 + update 4 + backup 10 +
scripts 896 = 2102 KB, against 2048 KB. The −54 KB comes from the scripts' ceiling
(`SHARED_MEMORY_LIMIT`, 896 KB), not from what they use. Shrinking the shim alone changes nothing
on paper. The ceiling has to come down too.

**The user's decision (2026-12-01)**: cut the shim's cost per context AND lower the scripts' 896 KB
ceiling by what is saved, so the worst-case PSRAM budget goes above zero.

The compiled code of the shim cannot be shared between contexts. QuickJS ties it to its context,
and sharing it would break the isolation between recipes that D88 requires. The only way to share a
library and keep the isolation is native code: the Rust code lives once in flash, and each context
gets only small function objects.

## Goals

1. The shim's bookkeeping moves to Rust in `crates/core`. Each context gets one native function,
   and a thin JavaScript layer stays in each context.
2. The scripts' contract does not change. The 8 catalogue scripts in `recipes/scripts/` and
   `big-recipe` run without a single change. The outcomes recorded in the golden file (R5) are the
   same.
3. The shim's cost per context, counted with its Rust-side bytes, drops from about 35 KB to at most
   8 KB in QEMU in a context after the first (R6). The cost per instance does not grow.
4. The scripts' line is lowered by the net saving (R7), and the worst-case PSRAM budget goes above
   zero. The room above the 8 scripts never shrinks.
5. D74's 200 ms per call and 300 ms per turn stay.

## Out of scope

- **Precompiling recipes to QuickJS bytecode** (D115 gives the reasons).
- **A declarative format** in place of JavaScript (D73).
- **The other script limits**: the 224 KB share per recipe, 8 recipes, 4 instances per recipe, 16 in
  all, 32 KB of source. The admission room (160 KB) and the PSRAM reserve (512 KB) do not change.
  Replacing the cap of 4 instances per recipe with a memory-based admission is a later spec.
- **Sowel's draft** (one context per instance): any proposal goes to Sowel as an ordinary issue.
- **A box run.** No flash in this spec. The box's timing is read at the next box session.

## Requirements

### R1: What moves to Rust

A new module, `recipes/script/book.rs`, keeps each instance's **book** in Rust, inside the
`Instance` that `runtime.rs` already holds, behind a `Mutex`. Each context gets **one** native
function, `N(op, h, gen, ...)`, whose first argument names the operation (R6, the lever). The thin
layer captures it at load and deletes its global, as `__host` today. The pieces that move:

1. **Subscriptions.** The handlers of `on`, `onZone` and `onMotionReport` (slot index, alias,
   callback id) and the listened (equipment, alias) pairs, with `MAX_LISTEN_EQUIPMENTS` (32). Also
   the dirty flag and the rebuild on `refresh` (today `pairs`, `npairs`, `rebuildPairs`,
   `listenOf`). Rust chooses which handlers an event calls: alias equal and equipment inside the
   slot's current ids; the zone value by alias; motion reports. It works from a copy of the list
   taken when the event begins, and calls them in the order they were added.
2. **Timers.**
   - `after`, `every`, `at` (given hour and minute as numbers, R2), `cancel`, the ids and
     `MAX_TIMERS` (16).
   - The due times use `saturating_add` (R4).
   - `every` catches up as today: `due += period`, or `mono + period` when that is already past.
   - `at` keeps the instant it last fired, and starts counting at the first call with the clock set.
   - In `tick`, Rust chooses the timers that fire (with `next_at`, already Rust). A timer that an
     earlier callback of the same tick cancelled is skipped.
3. **State**: `state.set/get/delete`, kept as **one `String` per instance**. It holds the
   serialized object `{"k":v,...}` before `wfJson`, its keys in first-set order. A set or a delete
   splices the text in place, and a refused set leaves it as it was. Its length is checked against
   `MAX_STATE_BYTES` (512); `wfJson` does not change a text's length (`\udXXX` → `�`, 6 bytes
   each). The text the engine keeps and serves is `wfJson` of it. The restore at start (spec 066)
   also moves: QuickJS's intrinsic `JSON.parse`, then `Object.keys` order, then the intrinsic
   `JSON.stringify` per key.
4. **`now()`**: the object `{time, localTime, localWeekday, isDaylight, sunrise, sunset}`, keys in
   that order. Rust builds it from the call's clock, `utc_offset_seconds` and `sunlight()`. The thin
   layer fills `time` with the captured `Date.prototype.toISOString` (R2). The values are today's:
   `localTime` and `localWeekday` are `null` while the clock is not set, and weekday 0 is Sunday.
   The natives `sun`, `offset`, `atNext` and `dur` are no longer given to the context.
5. **Text helpers.**
   - `wfJson` runs in Rust on the state text.
   - `u8len` becomes `str::len()`: every text it measures is well formed by then.
   - `wf` is replaced by QuickJS's own `String.prototype.toWellFormed`, bound at load (R2). Rust
     never receives a text with a lone surrogate.
6. **Argument checks**: slot kind, `after` ≥ 100 ms, `every` ≥ 1 s, `at`'s range (whole hour 0-23,
   minute 0-59), alias length (`MAX_ALIAS_BYTES`, 64), the zone alias of `onZone`, and the bounds.
7. **The end-of-call summary.** Rust builds the `End` from the book and the call's output (R3):
   - the log lines (20, and the 21st, `Log lines dropped`);
   - the recipe's failure;
   - the state if it changed, the listen set if dirty;
   - the next monotonic deadline and the `at` timers.

   No JSON text goes back and forth.

### R2: What stays in JavaScript (the thin layer)

Whatever has to live in the context, holds JavaScript values, or would cost more in Rust than it
saves (R6):

- **Captures** at load: `N`; `JSON.stringify` and `JSON.parse`; the original `Date` and its
  `toISOString`. Also `toWellFormed` and `isWellFormed`, **bound** at load
  (`Function.prototype.call.bind(String.prototype.toWellFormed)`), never called through `.call` at
  use, which a script could replace.
- **`Date`** pinned to the call's wall clock, and **`console`**.
- **`recipe({...})` and `def()`**: reading the definition object, slots as ordered pairs.
- **The `validate` wrapper**: it parses the params, builds `home` and calls the script's
  `validate`. The `known` table goes: Rust already lets `facts` and `zoneFacts` answer only the ids
  the params name (`CallCx::named`, D75). A text that is not well formed is passed through
  `toWellFormed` first (`home.equipment("\ud800")` answers `null`, as today).
- **One API object per instance**, with today's syntax. Each method still works when detached
  (`var st = api.state`). Pass-through methods are closures made by **one generic wrapper**
  `W(op)`, whose bytecode and header are compiled once per context (R6).
- **The JS work some methods keep**:
  - the `String(x)` coercions, where they happen today;
  - `stringify` in `order` and `state.set`;
  - `at`'s `split(":")` and `Number()`, which pass two numbers to Rust;
  - the callback check (`typeof fn === "function"`) and storing the callback;
  - `isWellFormed` on an alias;
  - the 400-unit cut of a log line, never between the two halves of a pair, then `toWellFormed`.
- **The callbacks**, in a per-instance table keyed by id (R3).
- **`guard`, `failureOf`, `msg`**: they turn a callback's error into a `Script error: <message>`
  line or a recipe failure, and report through `N`.
- **The tracking of rejected promises** (`rejected`, at most 8 kept per call). At the end of the
  call, `settle` turns those never handled into log lines or a failure. This settles the note's
  open question: `guard` and `rejected` stay in JavaScript, because they hold exceptions and
  promises.

The functions R2 still defines, counted for the target (R6):

| Group | Functions |
| ----- | --------- |
| The outer function | 1 |
| `PinnedDate`, `PinnedDate.now` | 2 |
| `addLog`, `log`, `log.warn`, `log.error` | 4 |
| `recipe` | 1 |
| Entries: `def`, `validate`, `start`, `call`, `settle`, `refresh`, `stop`, `rejected` | 8 |
| `home.equipment`, `home.zone` | 2 |
| `guard`, `failureOf`, `msg` | 3 |
| `makeApi` | 1 |
| Wrappers: `W` (pass-through), callback-taking, `order`, `state.set`, `at`, `now` | 6 |
| `na` and its thrower | 2 |
| **In all** | **about 30** (today 54) |

### R3: Callbacks and the call's output

- **Callbacks stay in the context, by id.** Rust never holds a JavaScript function (no
  `Persistent`). A callback lives in the instance's JS table under an integer id, and the book holds
  only that id.
- **How Rust calls one**: through the thin layer's entry `call(h, id, a, b, drop)`, which runs it
  under `guard`. `drop` frees the entry first, for an `after` that fired.
  - `cancel` frees the entry when Rust says the timer existed.
  - `stop` drops the instance's table.
  - A `call` on an id with no entry does nothing.
- **The callback contract** is today's:
  - `this` is `undefined` (strict mode, a plain call).
  - Every callback is called with two arguments, as `guard` does today (`fn(a, b)`, `shim.js:116`):
    `arguments.length` is always 2, and a missing one is `undefined`, never `null`. A timer gets
    (`undefined`, `undefined`), an `onZone` handler (value, `undefined`), an `on` handler (value,
    equipment id), a motion handler (value, equipment id).
  - The promise jobs run **once**, after the last callback of the call, as today. They never run
    between two callbacks.
- **The call's output** (log lines, dropped flag, failure) lives on the **call** (`CallCx`), not on
  the instance. `validate` has no instance, and `log` and `console` carry no handle: a line goes to
  the call under way. What `validate` logs is dropped, as today.
- **A stale API object.** Each instance has a generation number, given with its handle;
  `start_with_state` gives a new generation even when it reuses a handle. The API object carries
  `(h, gen)`.
  - On a stale generation, the bookkeeping calls change nothing the engine keeps: `on`, `onZone`,
    `onMotionReport`, `after`, `every`, `at`, `cancel` and `state.*`. What they return is what the
    golden file (R5) records for today's dead object, but for one accepted difference: a stale
    `after`, `every` or `at` no longer returns the dead object's own next counter value (Edge
    cases).
  - `get` and `order` go by handle, as today.

### R4: Bounds and texts unchanged

Every refusal keeps today's text, its class (`Error` or `TypeError`) and the order of the checks.
The slot argument is coerced as a property key, as `hasOwnProperty` does today, so a symbol
behaves as it does today.

| Call | Checks, in order, texts, answer |
| ---- | -------------------------------- |
| `on(slot, alias, fn)` | `Unknown slot: <slot>` (Error); `on: a function is expected` (TypeError); `on: the alias is not valid text` (`isWellFormed`, in JS); `on: the alias is over 64 bytes`; `Too many listened equipments (at most 32)`; `Too many handlers (at most 32)` (new, R8) |
| `onZone(alias, fn)` | `Unknown zone data: <alias>`; `onZone: a function is expected` (TypeError); `Too many handlers (at most 32)` |
| `onMotionReport(fn)` | `onMotionReport: a function is expected` (TypeError); `Too many handlers (at most 32)` |
| `get(slot, alias)` | `Unknown slot: <slot>`; a zone slot: `motion`, `luminosity`, `motionSensors` or `Unknown zone data: <alias>`; a list slot answers an array, another slot its first value |
| `order(slot, alias, value)` | `Unknown slot: <slot>`; `order: the value cannot be sent` (**TypeError**, thrown by the thin layer when `stringify` gives `undefined`); `order: the value cannot be sent` (**Error**, thrown by Rust when the text does not parse); answers `[{id, reason}]` with today's reasons |
| `after(delay, fn)` | `after: a function is expected`; the duration's texts (`a duration is a number of milliseconds or a text like "10m"`, `parse_duration`'s); `after: the delay must be at least 100 ms`; `Too many timers (at most 16)`; answers the id |
| `every(period, fn)` | the same, with `every: the period must be at least 1 s` |
| `at(time, fn)` | `at: a function is expected`; `at: expected a time like "07:30"` (split and `Number()` in JS, range in Rust); `Too many timers (at most 16)` |
| `cancel(id)` | No error. `true` when a timer had exactly that id (strict equality: `cancel("1")`, `cancel(1.5)` and `cancel(NaN)` answer `false`), else `false` |
| `state.set(key, value)` | key `String(key)`; `state.set: the value cannot be kept` (TypeError); `state is over 512 bytes` |
| `state.get(key)` | key `String(key)`; the value parsed, or `undefined` |
| `state.delete(key)` | key `String(key)`; `true` when the key existed, else `false` |
| `log(text)`, `log.warn`, `log.error`, `console.*` | Nothing outside a call or after the 20th line (the 21st sets `Log lines dropped`), and then `text` is not converted; otherwise `String(text)` (its error is the caller's), cut at 400 units, made well formed |
| `now()` | No error; the object of R1.4 |
| `mode`, `energy.claim/release`, `history` | `Not available in Solite: <name>` |
| `after(1e300, fn)`, or any due time past 2^53 ms | Accepted when it is called. The due time saturates (`saturating_add`), and the end of the call fails the recipe with today's text, `bad end of call: a timer's time is out of range` (`validate_end`) |

### R5: The golden file is the referee

At plan step 2, **in the first commit of the feature branch, at main's code** (before any change
to the shim or the runtime), a test runs a hostile matrix through today's
`ScriptRecipe` at the `Recipe` trait level. It records, for each case: the updates, the deadlines,
the host's log lines, and the error's kind and text. The outcomes are written to
`crates/core/tests/fixtures/shim_golden.json` and committed. The test
(`crates/core/tests/shim_golden.rs`) compares against that file. It must stay green after every
piece; it is regenerated only by an explicit flag, never by the build to make it pass. The matrix:

- each hostile value against each argument of each call of R4. The hostile values: a lone surrogate
  (`"\ud800"`, `"a\udc00"`), an object whose `toString` throws, a symbol, `null`, `undefined`, a
  number, `NaN`, an empty text, a 65-byte alias;
- `cancel("1")`, `cancel(1.5)`, `cancel(NaN)`;
- `now()` with the clock set and not set, and with no sunlight;
- `home.equipment("\ud800")` and `home.zone(...)` in `validate`;
- `api.params` after a `refresh` (it stays the object given at start, as today);
- the callback contract: `this`, `arguments.length` and the values for a timer, an `on`, an
  `onZone` and a motion callback; a `then` scheduled by a first callback, seen or not by a second
  one of the same call;
- `after(1e300)` alone, and `after(1e300)` beside a nearer timer (the end of the call names only the
  nearest monotonic deadline, so the second case does not fail);
- zone and motion events, `onZone` with each alias;
- a `start` that throws; `console.log` at load;
- state at 511, 512 and 513 bytes, with ASCII and multi-byte keys;
- 20, 21 and 22 log lines, and lines of 399, 400 and 401 units with a pair straddling unit 400;
- 16 and 17 timers, 32 and 33 pairs, `after(1e300)`;
- an `after` cancelled by an earlier timer of the same tick;
- a stale API object used after its instance stopped and its handle was reused.

Any difference is either fixed, or written in this spec's "Edge cases" with the user's OK before the
merge. Today's `shim.js` is not kept as a fixture, and there is no feature flag for it.

### R6: Built by pieces, each measured, and the size lever

**The lever.** The function headers are 12.7 KB of the shim's 28 KB on the Mac (54 functions,
about 235 bytes each), and each native function object is a `Box<ClassCell>` on the Rust heap,
outside QuickJS's count. So the build uses:

- **one native** `N(op, h, gen, ...)`, not one native per operation;
- **one generic JS wrapper** `W(op)`, shared by every pass-through method. Each instance's methods
  are closures of it: one compiled function for all of them.

**The target**, from R2's count:

- About 30 functions at about 190 bytes of header on 32 bits is about 5.7 KB. Bytecode is about
  2 KB, line tables about 0.8 KB, and the natives' Rust-side bytes are under 0.5 KB.
- These parts sum to about 9 KB before the objects (the API objects, `fns`, the entry object),
  which come on top. **8 KB per context is the design goal**, not the pass/fail line.
- **The pass/fail criterion follows from `L ≥ 64 KB`** (R7). With `D` not the limit, `L ≥ 64` needs
  `8 × S ≥ 64 KB + B`. So the cost per context after the change (a next context, QEMU, Rust-side
  bytes included) must be at most **`S_before − (64 KB + B) / 8`**:
  - about 25 − 14 = **11 KB** with the estimated B = 48 KB;
  - about 25 − 16 = **9 KB** at the 64 KB cap.

  `S_before` is the step-2 baseline. The line is written in the plan once `B` is measured (step 7).

**Order** (pieces):

1. the measuring tools and the golden file (step 2);
2. state, timers and `now()`;
3. subscriptions and event dispatch;
4. text helpers, argument checks and the end-of-call summary built in Rust;
5. the thin per-instance API with `W`;
6. the ceiling (R7).

**After each piece**, the build records in `plan.md`'s table:

- `engine_layouts` (Mac): the shim in the first and in a next context;
- the QEMU script phase: the `engine study:` lines, the 8 scripts' runtime, `motion-light`'s first
  and second instance, the internal RAM's lowest and its dip, and both stack figures (engine thread
  and `script` thread, unused bytes, with `depth-host`);
- the Rust-side bytes: the book and the natives' boxes, counted by the Mac's counting allocator
  around the registration and the starts, and by the QEMU internal-RAM figures;
- `memory_worst_case`: the engine's peak and the book's bytes;
- the time: the average per call over N = 5 runs, and the median of the Mac's 16-instance burst over
  N = 5 runs.

**A sub-piece that saves less than 512 bytes per context** (QEMU, Rust-side bytes included) stays
in JavaScript, and the next sub-pieces still go. Each one kept in JS is recorded in D115 with its
measure. A piece that makes a figure worse is reworked or reverted, with the reason written down.

### R7: The new ceiling, computed from the measures

The engine study (`crates/core/tests/fixtures/engine_study.rs`, shared by `engine_layouts.rs` and
the QEMU script phase) gains a line for the shim's cost **in a context after the first**. It runs
the core's real registration, not a stand-in, and adds the Rust-side bytes the registration
allocates (the Mac's counting allocator; in QEMU the heap's free bytes before and after).

Definitions:

| Name | Meaning | Unit |
| ---- | ------- | ---- |
| `S` | the shim's cost in a next context, Rust-side bytes included, before minus after | QEMU bytes |
| `D` | the 8 scripts' runtime (the `script phase: 8 scripts ... runtime <n> B` line), before minus after | QEMU bytes |
| `G` | `min(8 × S, D)`, the gross saving | bytes |
| `B` | the book's worst case: 16 instances at every bound of R8, the engine's peak with them minus without, rounded up to 4 KB; capped at 64 KB | Mac bytes (64-bit, an upper bound for the box) |
| `L` | `floor16(G − B)`, the net saving, rounded down to a multiple of 16 KB | KB |

**The rule.** The scripts' line of the PSRAM budget becomes `C = 896 KB − L`. The book is counted on
that line, so the engine's line keeps 1024 KB, and the PSRAM sum moves only by the net saving. The
runtime's limit is the rest of the line: `SHARED_MEMORY_LIMIT = C − B`, written `N * 1024` (the form
`scripts/lib/firmware.sh` reads). The Mac's limit stays twice it.

**The room above the 8 scripts never shrinks:**

```
room after = SHARED_MEMORY_LIMIT − runtime after
           = (896 − L − B) − (runtime before − D)
           ≥ (896 − runtime before) + (D − G)        since L + B ≤ G
           ≥ room before                             since G ≤ D
```

It is about 148 KB today. The 8 scripts still load, and the install admission rule
(`SCRIPT_ADMISSION_ROOM`, 160 KB) still admits the catalogue one recipe at a time. The QEMU script
phase prints that criterion (R9).

**The margin.**

```
margin = 2048 − (1024 + 64 + 40 + 64 + 4 + 10) − C
       = 842 − (896 − L)
       = L − 54   KB
```

`L` is a multiple of 16, so the margin is above zero exactly when **`L ≥ 64 KB`**.

**Stop conditions** (the build stops and reports to the user; no other limit is touched to make up
for it):

- `L < 64 KB` once every piece has moved;
- `B > 64 KB` after the book was made smaller (R8).

**Estimate, now.**

- `B`: per instance on the Mac:
  - state 512 bytes;
  - 16 timers of about 40 bytes, 640;
  - 32 handlers of about 12 bytes, 384;
  - the aliases in one `String`, 2,048 at the worst;
  - vectors' headers, about 200.

  That is about 3.8 KB, less what `Instance` already holds (the 512-byte state and the `at` list,
  about 900): about 3 KB. For 16 instances, **B ≈ 48 KB**, under the 64 KB cap.
- `S`: QEMU's next-context shim is about 25 KB today (35 KB first, less the atoms); the 8 KB
  target gives S ≈ 17 KB.
- With `D` not the limit: G ≈ 136 KB, L = floor16(136 − 48) = 80 KB, C = 816 KB,
  SHARED_MEMORY_LIMIT = 768 KB, a **margin of +26 KB**.
- **Measured at the build** (D115): S = 16,040 B, D = 183,392 B, B = 36,864 B (the engine's peak with the
  16 filled instances less the same with empty books, rounded up), L = 80 KB, C = 816 KB,
  SHARED_MEMORY_LIMIT = 780 KB, margin +26 KB.

The margin depends on both the per-context target and the book's bound. That is why both are
measured after each piece.

The final numbers (`S`, `D`, `G`, `B`, `L`, `C`, `SHARED_MEMORY_LIMIT`, the margin) are fixed after
the build's last measure and written in D115. They are copied into every place that names 896 (see
"No longer true").

### R8: The book is bounded, and counted with the scripts

The book lives in the engine's Rust heap, outside the QuickJS runtime and the recipe's share. On the
box, its blocks of 512 bytes or less land in internal RAM (`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL=512`,
`firmware/sdkconfig.defaults:23`), and so do the natives' boxes. Bounds, written next to each:

| Part | Bound |
| ---- | ----- |
| State | one text of at most 512 bytes |
| Timers | 16 |
| Handlers | `MAX_HANDLERS` = 32 per instance (equipment, zone and motion together), new; refused with `Too many handlers (at most 32)`. The catalogue uses at most 5; today only the 224 KB share bounds them |
| Aliases | one `String` per instance, each distinct alias kept once, at most 64 bytes each and **512 bytes in all** (`MAX_ALIAS_TOTAL_BYTES`, approved by the user, 2026-12-01, against 32 x 64 = 2,048 before: the aliases were 33 of the book's 52 KB); a handler on an alias already listened to adds none; a distinct alias that would pass 512 is refused `Too many alias bytes (at most 512)`, after the checks of the pairs and the handlers; handlers hold indexes, not copies |
| Pairs | not stored: counted from handlers × slot ids, at most 32 |
| The call's output | on `CallCx`, one call at a time: 20 lines of at most 1600 bytes |

`Instance`'s own copy of the state text and its `at` list are replaced by the book, not doubled.

**How `B` is measured.** `Book::heap_bytes()`, a `#[doc(hidden)] pub` method, sums the capacities of
the book's vectors and strings. `memory_worst_case` reports the sum over the 16 instances, and checks
it against a second run without the instances (the difference of the engine's peaks). A refused
`state.set` computes the new length before it splices, so the 512-byte text is never grown past its
bound (its capacity never doubles on a refused write).

`memory_worst_case` fills 16 instances to every bound and prints the book's bytes (`B`) on their own
line. The engine's assertion compares its peak **less the book's bytes** with its unchanged 1 MiB
ceiling: the book is counted on the scripts' line (R7). If `B` is over 64 KB, the build first makes
the book smaller; if it is still over, it stops.

### R9: Admission, stacks and time

- **Admission (QEMU).** After the 8 scripts load, the script phase prints `script phase: admission
  runtime − smallest share <n> B, limit − 160 KB <n> B` and fails when the first is greater: the
  last of the 8 recipes would not have been admitted.
- **Stacks.** `firmware/fixtures/depth-host.js` also calls, at its deepest level:
  - `api.state.set` with a nested value;
  - `api.log`;
  - `api.now()`.

  The phase prints both stack figures, engine thread and `script` thread (today 3,292 bytes unused
  on the engine thread, `docs/memory-budget.md:28`). The existing 2 KB gate stays. Each figure must
  also not fall below its step-2 baseline (`depth-host` already extended) by more than 512 bytes.
- **Time.** D74's limits stay: 200 ms per call, 300 ms per turn. Pass/fail:
  - the average per call over 5 QEMU runs is within 10 % of the baseline;
  - the median of the Mac's 16-instance burst over 5 runs is within 10 % of the baseline;
  - the maximum per call is checked only against 200 ms.

  "No call gets closer to 200 ms on the box" is read at the next box session, not in this spec.

### R10: Safety

- The moved code is in `crates/core`, under `unsafe_code = "forbid"` (D11).
- The isolation by context, D88's shares and D75's slot allow-list do not change.
- A forged handle fails the recipe.
- A text Rust cannot read (one that is not valid UTF-8 slips through) is a thrown JavaScript error,
  never a panic.
- The book's lock is taken per operation and never held across a call into JavaScript.
- Because Rust builds the end of the call, a script can no longer forge it. `validate_end` stays, run
  on the `End` Rust built, as an invariant, with today's `bad end of call: ...` texts. A failure
  there is an engine bug, except for the saturated due time of R4, which is today's behaviour.

## Living spec delta

### docs/living-spec/README.md

- Changed (:150, the QEMU script phase): "the runtime holds more than 896 KB" → "more than
  `SHARED_MEMORY_LIMIT` KB"; and new: "or the runtime less the smallest share is above the limit
  less 160 KB".
- Changed (:1467-1468, script bounds): "one QuickJS runtime of at most 896 KB on the box (1792 KB on
  the Mac ...)" → `SHARED_MEMORY_LIMIT` and twice it.
- Changed (:1492-1494):
  - before: "The engine checks the end of each call (the state is a JSON object of at most 512
    bytes, at most 16 timers, aliases of at most 64 bytes, at most 21 log lines): a script that
    makes it otherwise fails the recipe."
  - after: "The engine keeps each instance's handlers, timers and state, and each call's log lines,
    itself, and holds their bounds at each call of the API (the state a JSON object of at most 512
    bytes, at most 16 timers, 32 handlers, aliases of at most 64 bytes, at most 21 log lines). A
    script reaches what the engine keeps only through the API. A call that leaves its nearest
    monotonic timer due past 2^53 ms fails the recipe."
- New (:1333, "What a script may do"): "at most 32 handlers (`on`, `onZone`, `onMotionReport`
  together; the 33rd answers `Too many handlers (at most 32)`)".
- Changed (:2748, memory): "896 KB for the one runtime of the engine" → "`C` KB for the scripts
  (the runtime's `SHARED_MEMORY_LIMIT` and the instances' bookkeeping)".

### No longer true

Found by `grep -rnw 896` and by `grep -rn "shim\|end of each call\|__host\|bad end"` over `docs/`,
`README.md`, `CLAUDE.md`, `.claude/`, `crates/`, `firmware/`, `scripts/` and `ui/src/` (main,
2026-12-01):

- **docs/memory-budget.md**:
  - :74, the scripts' row ("held to `SHARED_MEMORY_LIMIT` (896 KB)", "896 KB (ceiling ...)", the 8
    scripts' QEMU figures) → `C`, of which `SHARED_MEMORY_LIMIT` and `B`, and the build's figures.
  - :81-82, the arithmetic ("scripts 896 = 2102 KB, margin ... −54 KB", "the worst case, on paper,
    does not", "scripts 896 = 1506 KB, margin 542 KB", "The scripts' 896 KB is a ceiling") →
    "scripts `C` = `1206 + C` KB, margin `L − 54` KB"; the realistic home `610 + C` KB; the worst
    case fits.
  - :29, the study row ("the shim +35,244 / +47,208") → the first and next context, before and
    after, Rust-side bytes included.
  - :27-28, the QEMU script lines (`motion-light` with 3 and 4 instances; the script phase's
    `psram`/`internal` line) → the new figures.
  - :76, the recipe installs' row ("the install's own admission rule (the runtime's room of 160 KB
    plus a 512 KB reserve ...)", "the arithmetic is 54 KB over") → the rule is unchanged, the
    arithmetic is `L − 54` KB under.
  - :100 (the internal RAM table) → a new row: the scripts' Rust-side blocks (the book's blocks of
    512 bytes or less, and the natives' boxes), with their worst case and the QEMU lowest and dip.
  - The engine's row "1024 KB (ceiling" and "engine 1024" in the arithmetic: checked, unchanged,
    because the book is counted on the scripts' line (R7, R8). The row says so.
- **docs/decisions.md**:1790 (D88: "`SHARED_MEMORY_LIMIT`, 896 KB on the box, ... unchanged") → D88's
  title gains "896 KB: replaced by D115".
- **docs/architecture.md**:50 (`shim.js` "the script API, in the context: ... each instance's
  handlers, timers and state kept apart"; `runtime.rs` "the SDK's `Recipe` over the shim, the host
  functions") → `shim.js` the thin layer; `book.rs` the instances' handlers, timers and state, and
  the end of each call, in Rust.
- **crates/core/src/recipes/mod.rs**:61-68 (comments "896 KB", "8 recipes of 112 KB on average") →
  the new figures.
- **crates/core/tests/memory_worst_case.rs**:87 and :96 ("896 KB on the box") → the new figures;
  :262 `CEILING_BYTES` stays 1 MiB, its assertion less the book's bytes, with the comment saying why.
  `memory_ceiling.rs` (the realistic home, 300 KB): checked, unchanged (its home holds no script
  bookkeeping at the bound).
- **crates/core/tests/memory_worst_case_checks.rs**:188 ("the box's 896 KB") → the new figure.
- **crates/host/tests/box_session_script.rs**:2213 (the `EIGHT` sample "runtime 717824 B of
  917504 B") and :2853 ("above the 896 KB limit") → figures under the new limit, the admission
  line in the sample, and the text.
- **ui/src/components/settings/ResourcesCard.test.tsx**:260 (the sample answer "555 KB of 896 KB")
  → a sample under the new limit.
- **crates/core/src/recipes/script/limits.rs** (`MAX_ALIAS_BYTES` "The shim refuses a longer one;
  the engine checks the end of each call again"; `MAX_END_LINE_BYTES` "A log line the shim hands the
  engine"), **runtime.rs**:1-6, **load.rs**:56-57, the **shim.js** header → rewritten to the new
  split.
- **docs/sowel-subset.md**: none (it does not list the script bounds or the 896 KB).
- **README.md, CLAUDE.md, `.claude/skills`**: none found (searched "896", "shim", "end of each
  call").
- **docs/specs-index.md**:64 and older `specs/`: history, left as written.
- **docs/roadmap.html**, the K5 row and the follow-ups of spec 088's review (one inbox line each).

## Acceptance criteria

- [ ] The 8 catalogue scripts and `big-recipe` are unchanged:
      `git diff main -- recipes/scripts crates/core/tests/fixtures/scripts/big-recipe.js` is empty.
      Their tests pass.
- [ ] The golden file (R5), recorded at step 2 at main's code, passes after every piece, unchanged.
- [ ] The existing script tests pass with their texts unchanged, except the tamper test (R10), which
      now expects the recipe to run on.
- [ ] Per-context cost after the change, in a next context, in QEMU, Rust-side bytes included:
      **≤ `S_before − (64 KB + B) / 8`** (R6; about 11 KB with B = 48 KB). 8 KB is the design goal.
- [ ] `L ≥ 64 KB` and `B ≤ 64 KB`. `SHARED_MEMORY_LIMIT = 896 KB − L − B`. All the figures are in
      D115.
- [ ] `docs/memory-budget.md`'s worst-case arithmetic shows a margin of `L − 54` KB, above zero.
- [ ] The QEMU script phase passes at the new limit: 8 scripts loaded, runtime under the limit,
      the admission line (R9) passes, internal RAM above 64 KB, both stacks above the 2 KB gate
      and within 512 bytes of their step-2 baseline.
- [ ] `memory_worst_case`: the engine's peak less the book's bytes under 1 MiB.
- [ ] Time (R9): the average per call (QEMU, 5 runs) and the Mac's burst median (5 runs) are within
      10 %; no maximum over 200 ms.

## Edge cases

- **Lone surrogates.** In an alias: `on: the alias is not valid text`, as today. In a state key or
  value: the state text holds `�`, as today. In a log line: U+FFFD, as today.
- **The 400-unit cut.** Units 399 and 400 a pair: cut at 399. A lone high surrogate at 399: cut at
  399 (the cut runs before `toWellFormed`, as today).
- **`log` after 20 lines or outside a call**: the text is not converted (a throwing `toString` does
  not throw), as today. The thin layer asks Rust for room before `String(text)`.
- **Timers and handlers during a call.** A timer cancelled by an earlier callback of the same tick is
  not fired. An `after` added during a tick does not fire in that tick. A handler added during an
  event is not called for that event. `every` behind by several periods fires once, as today.
- **`after(1e300)`**: accepted when called. When it is the nearest monotonic timer, the end of the
  call fails the recipe with `bad end of call: a timer's time is out of range`, as today. Beside a
  nearer timer, nothing fails until that one has fired. Rust never overflows
  (`saturating_add`).
- **The callback contract**: `this` is `undefined`; `arguments.length` is always 2, a missing one
  `undefined`; the promise
  jobs run once, after the last callback; a `call` on a missing entry does nothing.
- **A stale API object** (its instance stopped, its handle reused by `start_with_state`): its
  bookkeeping calls change nothing the engine keeps; `get` and `order` go by handle, as today.
  **One accepted difference**: today a stale `after`, `every` or `at` returns the next value of the
  dead object's own counter; it now returns what the stale-generation rule answers (written in the
  golden file as the one recorded change, with the user's OK at review).
- **`cancel` with a text, a fraction or `NaN`**: `false`.
- **`refresh`** that removes an equipment from a slot: its pairs go, the handler stays, the listen set
  is sent again. `api.params` stays the object given at start, as today (`refresh` replaces only
  the shim's own copy, `shim.js:466`).
- **A kept state** that is not a JSON object at start gives no state. Restored keys keep
  JavaScript's own-key order (integer-like keys first).
- **A script that rewrites** `JSON.stringify`, `Object.prototype.toJSON`, `Function.prototype.call`,
  `String.prototype.toWellFormed` or the entry object: nothing the engine keeps changes. The recipe
  runs on (R10).
- **Two instances of one recipe** calling each other's API objects: allowed (D75). Bookkeeping goes
  to the object's own handle; log lines go to the call under way.
- **More than 32 handlers** (approved by the user, 2026-12-01): `Too many handlers (at most 32)`,
  new. Main let a script add any number; a script that registers a 33rd handler on an alias it
  already listens to, which main accepted, is now refused (golden case
  `pairs/thirty_two_and_a_33rd`'s last line; `pairs/the_same_alias_twice_is_one_pair`, which adds 40,
  is not compared).
- **A stale object's other answers** (approved by the user, 2026-12-01): beside `after`, `every` and
  `at` answering 0, a stale `cancel` and `state.delete` answer `false` and `state.get` answers
  `undefined`; main's dead object answered from its own timers and state, which the engine no longer
  holds.
- **Alias bytes** (approved by the user, 2026-12-01): the distinct aliases of an instance hold at
  most 512 bytes in all; `on` with a new alias past it answers `Too many alias bytes (at most
  512)`. The catalogue uses a few dozen bytes. No golden case changes.
- **More than 32 handlers** (approved by the user, 2026-12-01): see above, with the golden case
  `pairs/thirty_two_and_a_33rd` (one changed line) and `pairs/the_same_alias_twice_is_one_pair`
  (40 handlers, not compared).
- **A native call deep in the script's stack** (approved by the user, 2026-12-01): a call of the
  one native function made when the stack used since the call began passes `SCRIPT_STACK_BYTES`
  less 1.5 KB (the box's build only) fails as a stack overflow, as QuickJS fails a deep JavaScript
  call; `depth-host` looks for the deepest level that fits over 90 levels.
- **Error line numbers** (approved by the user, 2026-12-01): a function keeps no line table
  (`JS_NO_PC2LINE` in the vendored `rquickjs-sys`, about 2 KB a context); an error's `stack` has no
  line numbers; the engine reads an error's `message` only.
- **The collector** (approved by the user, 2026-12-01): above 85 % of the limit or the share, the
  runtime is collected after a call only when it grew by 8 KB since the last collection, and always
  above 90 %.
- **A forged handle** fails the recipe (`called the engine with a handle that is not its own`).

## Sowel contract

None. The script API (Sowel's script-recipe format, `docs/technical/recipe-development.md`, and
Sowel's draft `roadmap/ai-script-recipes/spec.md`) is unchanged. `MAX_HANDLERS` is a Solite bound,
like the 16 timers.

## Decided in autonomy

- **`MAX_HANDLERS` = 32 per instance**, text `Too many handlers (at most 32)`: the one new refusal of
  the script API. The book is Rust heap, which CLAUDE.md requires to be bounded.
- **The book is counted on the scripts' line.** Its worst case `B` (Mac bytes, capped at 64 KB) moves
  from the engine's line to the scripts' line, so the PSRAM sum is unchanged.
  - The scripts' line is lowered only by the net saving: `C = 896 KB − floor16(min(8 × S, D) − B)`,
    and `SHARED_MEMORY_LIMIT = C − B`.
  - The room above the 8 scripts never shrinks.
  - The build stops when `L < 64 KB` or `B > 64 KB`.
- **Box timing** is accepted from the Mac and QEMU trends and read on the box at the next box
  session. No flash in this spec.
- **The engine study's "one shared context" layout** (spec 057, `factory_text`, a layout D88 turned
  down) is removed. Its figures stay in `docs/memory-budget.md` as history.
- **Callbacks stay in the context by id**, never in Rust (R3): no GC rooting across the boundary.
- **`guard` and `rejected` stay in JavaScript** (the note's open question).
- **`at`'s split and `Number()`, and `toISOString`, stay in JavaScript**: moving them would mean
  reimplementing JavaScript's number reading in Rust, for no saving.
- **A sub-piece that saves less than 512 bytes per context stays in JavaScript** (R6). This reverses
  the note's precaution 4, which stopped the whole sequence once the gain became small: here each
  sub-piece is judged on its own measure, the next ones still go, and the ones kept are listed in
  D115.
- **A golden file recorded at main's code** (the branch's first commit) replaces a live comparison with the old shim. No feature flag,
  and the old shim is not kept.
- **`wf` is replaced by QuickJS's `toWellFormed` and `isWellFormed`**, bound at load. Rust never
  reads raw QuickJS bytes (that would need `unsafe`).

## Decision D115 (draft for `docs/decisions.md`)

D115: The shim's bookkeeping in Rust, the scripts' line lowered by the net saving (spec 088;
replaces D88's 896 KB).

- **Date**: 2026-12-01 (the user's decision; the figures are filled in at the build's last
  measure).
- **Context**: the shim cost about 35 KB per context in QEMU (Mac: 41 KB first, 28 KB next; 54
  functions, 12.7 KB of them headers). The worst-case PSRAM budget was −54 KB because of the
  scripts' 896 KB ceiling.
- **Choice**:
  - Each instance's handlers, timers and state, `now()`'s fields, the text helpers, the argument
    checks and the end of call are kept in Rust (`book.rs`), behind one native function per context,
    `N(op, h, gen, ...)`.
  - A thin JavaScript layer keeps the API objects (one generic wrapper `W`), `Date`, `console`,
    `recipe()`, `guard`, `rejected`, `at`'s parsing, `toISOString`, and the callbacks by id (never
    held by Rust).
  - The book is bounded (new: 32 handlers per instance) and counted on the scripts' line.
  - Scripts' line `C = 896 KB − L`, with `L = floor16(min(8 × S, D) − B)` and
    `SHARED_MEMORY_LIMIT = C − B`. Measured: S = `<n>` B, D = `<n>` B, B = `<n>` B, L = `<n>` KB.
    Worst-case margin `L − 54` KB.
  - Sub-pieces kept in JavaScript, with their measure: `<list>`.
  - Unchanged: the 224 KB share, 8 recipes, 4 instances, 160 KB admission room, 200 ms per call,
    300 ms per turn.
- **Why**: the compiled shim cannot be shared between contexts without breaking D88's isolation,
  while native code is in flash once. The function headers were the largest part, hence one native
  and one wrapper. The ceiling had to come down for the saving to show in the budget, and only by
  the net saving, so the room for recipes does not shrink.
- **Alternatives**:
  - **Precompiling the shim or the recipes to bytecode.** QuickJS-ng 0.16.2 copies the headers and
    the bytecode it reads into each context, so nothing is shared. Reading in place
    (`JS_READ_OBJ_ROM_DATA`) is obsolete. The bytecode loader needs `unsafe` in the core (against
    D11) and is not safe against hostile bytecode.
  - The shim compiled once in a shared context (D88 turned that layout down).
  - Callbacks held in Rust as `Persistent` (GC rooting, cycles never freed).
  - One native per operation (one function object and one box per operation per context).
  - Keeping 896 KB (the budget stays negative).

## How the user will check it

- **QEMU** (`sh scripts/quiet.sh sh scripts/qemu.sh`), before and after, side by side in a table:
  - `engine study: shim ...`: the first and the next context, Rust-side bytes included; pass at
    at most `S_before − (64 KB + B) / 8` for the next (8 KB the goal);
  - `script phase: 8 scripts 8 loaded, runtime <n> B of <SHARED_MEMORY_LIMIT> B` and the new
    `script phase: admission ...` line;
  - `motion-light`'s first and second instance;
  - the internal RAM lowest and dip;
  - both stack figures with `depth-host`;
  - the average per call.
- **The worst-case budget line** in `docs/memory-budget.md`: `engine 1024 + ... + scripts C =
  1206 + C KB, margin L − 54 KB`, above zero, with `S`, `D`, `B`, `L`, `C` in D115.
- **Mac**:
  - `cargo test -p solite-core --features script-recipes --test engine_layouts -- --nocapture` for
    the per-context figures;
  - `memory_worst_case`, with its book line and the engine's peak less the book under 1 MiB;
  - the golden file test, green.
- **Box**: nothing in this spec (no flash). The `scripts:` line's maximum call time is read at the
  next box session, against D74's 24 ms average and 83 ms maximum.
