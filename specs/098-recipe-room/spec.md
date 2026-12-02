# Spec 098: Even more room for recipes

## Context

Roadmap row "Even more room for recipes" (Next), work note K5b, and the six inbox lines of
2026-12-01 from spec 088's review placed under "Inbox lines placed in K", with the line of
2026-11-29 about the shim's compile depth. The user lifted the wait on 2026-12-01.

Spec 088 (D115) moved the shim's bookkeeping to Rust and lowered the scripts' line of the PSRAM
budget from 896 KB to 816 KB: the runtime's `SHARED_MEMORY_LIMIT` (780 KB) plus the instances'
books (`BOOK_BYTES`, 36 KB). The worst-case margin went from −54 KB to +26 KB. Its review left six
levers, in this order:

| # | Lever | Figure from the review |
| - | ----- | ---------------------- |
| 1 | The recipe's owner kept in QuickJS's own block header instead of a 4-byte prefix of the allocator | 4 bytes a block: 37,652 B on the 8 scripts before spec 088 (9,413 blocks), **29,768 B after it** (7,442 blocks, `docs/memory-budget.md`, the block headers' row). Then the heap's own block headers, about 6 B a block measured (44,652 B at 7,442 blocks) and on no budget line today, can be counted |
| 2 | The books charged to their recipe's share and to the runtime's count | `B` leaves the formula: L = floor16(128,320 B) = 112 KB, margin +26 → **+58 KB** |
| 3 | The state kept once, served from the book | −8 KB of what the engine keeps beside the books (a change of the `Recipe` trait) |
| 4 | The two reverted shim trims (the slot lookup inlined, `stop` merged into `call`) and one entry dispatcher | 592 B a context for the two trims (QEMU), reverted because the engine thread's stack fell to 1,872 B |
| 5 | Per-instance API methods as getters on a per-context prototype | about 35 KB at 16 instances |
| 6 | A lazy `Map`/`Set` for scripts that never name them | about 26 KB |

Measured on the Mac at the start of this spec (2026-12-02, `memory_worst_case`, main's code):

- the engine's worst case less the books of its 16 instances: **1,048,045 B, 531 B under 1 MiB**;
- the books of 16 instances at every bound: `Book::heap_bytes` 27,632 B (2,080 B empty); the
  engine's peak with them 95,100 B, with empty books 61,360 B: a growth of 33,740 B, of which
  25,552 B are the books and **8,188 B the engine's own copy of the 16 states** (16 × 512 B), held
  beside the books.

That last figure is why levers 2 and 3 go together: once the books are charged inside the runtime's
limit, nothing else on the scripts' line would count the engine's copy of the states.

## Goals

1. **The worst-case PSRAM margin reaches +58 KB** (K5b's target), counted honestly: the books inside
   the runtime's limit (lever 2), the state kept once (lever 3).
2. **The 8 scripts take about 30 KB less real PSRAM** (lever 1), and the allocator's count of the
   runtime includes the heap's own block headers, so the budget no longer leaves about 37 KB on no
   line.
3. **The room above the 8 scripts never shrinks**, counted honestly before and after (R6).
4. **The shim's compile depth has a measured margin** on every platform (the 2026-11-29 line), and
   the shim trims of lever 4 come back only where that margin and the stack gate hold.
5. The scripts' contract does not change: the 8 catalogue scripts and `big-recipe` run unchanged,
   and spec 088's golden file (`crates/core/tests/fixtures/shim_golden.json`) passes unchanged.

## Out of scope

- **Lever 5** (API methods as getters on a per-context prototype) and **lever 6** (a lazy
  `Map`/`Set`): not needed for K5b's target, and both touch what a script sees (a detached method,
  a global looked up by a computed name). They stay in the inbox, one line each.
- **Lowering the ceiling by lever 1's or lever 4's saving.** Their saving stays as room for recipes
  (the roadmap row's title); the margin target is reached by levers 2 and 3. A later spec can
  convert room into margin with spec 088's rule.
- **The other script limits**: the 224 KB share, 8 recipes, 4 instances per recipe, 16 in all,
  32 KB of source, the 160 KB admission room, the 512 KB PSRAM reserve, 200 ms per call, 300 ms per
  turn.
- **A box run.** No flash in this spec. The box's figures are read at the next box session.
- **K6** (recipes out of the home lock): separate row.

## Requirements

### R1: The state kept once (lever 3)

- The engine no longer keeps a copy of a running instance's state (`Running.state` in
  `crates/core/src/recipes/mod.rs` goes). The state of a running instance lives in its recipe: the
  script instance's book.
- The `Recipe` trait (`crates/recipe-sdk/src/recipe.rs`) gains
  `fn state(&self, handle: u32) -> Option<String>`: the state text the engine serves and saves
  (for a script, `wfJson` of the book's text, as served today), `None` for an unknown handle. No
  default implementation: every implementor answers it.
- What a call returns (`Update`) carries the state only when it changed since the last update the
  engine was given (`Update.state: Option<String>`; a start always gives one). The script recipe
  decides it with the book's `sent` hash, which already exists. The engine still marks the instance
  unsaved and sends `recipe.instance.state.changed` exactly when it does today, and does not keep the
  text after the call.
- `RecipeEngine::state_of` answers an owned text, asked of the recipe; `{}` when the instance does
  not run (restored at boot but not started included), `None` for an unknown id, as today. Its
  caller, `crates/core/src/home/cursor.rs:323`, takes the owned text.
- `write_kept` (`crates/core/src/recipes/kept.rs:117`, the snapshot of `recipe-state.json`) asks
  the recipe for a running instance's state **one instance at a time**, as it writes it, and still
  writes the restored text for an instance restored but not started, as today. Asking all 16 at
  once would put up to 8 KB back into the engine's peak.
- `Update::check` checks the state's size only when it is present; a call that changes only the
  listen set returns `state: None, listen: Some(..)`.
- Unchanged: an instance that fails, stops or whose recipe is removed has no state (`{}`), as today
  (the engine already dropped its copy then); the state restored at boot (`restored`, spec 066) is
  held by the engine until the instance's first start, as today.

### R2: The books charged to their recipe's share and to the runtime (lever 2)

- An instance's book is charged to its recipe's share and to the runtime's count: its
  `Book::heap_bytes()` (the book and its collections' capacities). The charge follows each change of
  the book, and is given back in full when the instance stops, fails or its recipe is removed.
- **Before a book operation that can grow it** (`on`, `onZone`, `onMotionReport`, `after`, `every`,
  `at`, `state.set`), the engine checks that `MAX_BOOK_STEP` (1 KB, the largest growth of one
  operation, R7) fits the recipe's share and the runtime's limit, counted live (R3). When it does
  not, the operation is refused exactly as an allocation QuickJS was refused: the script gets
  QuickJS's `out of memory` error, the runtime's refusal flag is set, and the recipe fails alone
  with today's text, `Script recipe failed: out of memory (limit 224 KB)`.
- **An instance's start** charges its empty book and, for a restored instance, its restored state
  (`Book::state_restore`, at most 512 B): checked the same way before the start, with the room the
  book will hold (its `heap_bytes` after the restore, at most 1 KB; the 160 KB admission room is
  unchanged). A start refused there fails as a start that ran out of memory does today.
- **The runtime's limit covers the books.** `SHARED_MEMORY_LIMIT` becomes the whole scripts' line:
  `C = 896 KB − L`, with `L = floor16(G)` and `G` = 128,320 B, spec 088's measured gross saving
  (D115, unchanged by this spec): L = 112 KB, **C = `SHARED_MEMORY_LIMIT` = 784 KB** (802,816 B).
  `BOOK_BYTES` is removed. The Mac's limit stays twice the box's (1,568 KB).
- What the runtime holds (`runtime.held` in `GET /system/resources`, the admission rule, the
  collector's 85 % and 90 % thresholds) is the runtime's count plus the books. A script's `held` is
  its share including its instances' books.
- `RunStats::book` stays (the books' own bytes, for the measures).

### R3: Counting live, on the box and on the Mac

The books are counted **per owner**: `Owners` (`crates/core/src/recipes/script/shared.rs`) gains
`books[i]` beside `held[i]`, and a total that is their sum. `release` subtracts the owner's books
from the total and zeroes them, so a recipe dropped with books still charged leaves nothing behind.
`held(owner)` answers the runtime's bytes plus the owner's books.

The book check (R2), one rule written once, with `step` = `MAX_BOOK_STEP`:

- **The box**: `held(owner) + step ≤ share` and `used + books_total + step ≤ SHARED_MEMORY_LIMIT`,
  read live (`used` is the allocator's count, which moves as QuickJS allocates). The allocator's own
  `fits` gains the `books_total` term.
- **The Mac**: the same, with `held(owner) = held_at_begin + (usage_now − usage_at_begin)` and
  `used = usage_now` (QuickJS's own count). At a call's start QuickJS's limit for the call is
  `usage + min(share − held(owner), SHARED_MEMORY_LIMIT × 2 − usage − books_total)`.
- **No double count**: the books are Rust heap, never in QuickJS's usage; the Mac's "gained around
  the call" delta is QuickJS's usage only, and the books' changes go to `books[i]` directly.

### R4: The owner in QuickJS's own block header (lever 1)

- **The vendored patch** (`vendor/rquickjs-sys/quickjs/quickjs.c`, under
  `JS_ARENA_LARGE_BLOCKS_ONLY`, which `build.rs` always sets): every block QuickJS asks of the
  backing allocator begins with QuickJS's own 8-byte `JSMallocBlockHeader`, whose first three
  bytes (today `u.block_idx` and `block_size_idx`, written only as "a large block" markers when the
  small-object arena is off) belong to the backing allocator: QuickJS never reads nor writes them.
  - The patch replaces the "large block" test by the zero-size block's address test, which is
    already how that block is told apart.
  - The small-arena branches of `js_arena_malloc`, `js_arena_free`, `js_arena_usable_size` and
    `js_arena_realloc` are put under `#if !JS_ARENA_LARGE_BLOCKS_ONLY` (dead code today, removed
    from the build).
  - The `JSRuntime` itself, allocated by `JS_NewRuntime2` without that header today, gets one: its
    calloc (`quickjs.c:2325`), its `js_malloc_usable_size` read (`:2335`, given the header's
    address), its free (`:2847`) and the `ENABLE_DUMPS` arithmetic with `sizeof(JSRuntime)`
    (`:2834`). Every block the backing allocator gives then has the three bytes.
  - `_Static_assert`s pin the layout on every platform: `sizeof(JSMallocBlockHeader) == 8`,
    `sizeof(u) == 2`, `offsetof(block_size_idx) == 2`, `offsetof(ref_count) == 4`. Byte 3 (a
    bitfield, which `offsetof` cannot take) is checked by a test (plan): the three owner bytes
    written, then `gc_obj_type`, `mark` and `ref_count` read back unchanged. The test is a C self-test in the patch
    (`JS_SoliteHeaderSelfTest`), reached through a safe wrapper in the vendored crate
    (`rquickjs_sys::solite_header_self_test`), so the core keeps `unsafe_code = "forbid"`.
  - `vendor/rquickjs-sys/SOLITE.md` lists the patch.
- **The box's allocator** writes the owner's number in those three bytes (little-endian, 24 bits)
  and reads it at free and at realloc: no 4-byte prefix any more. The block QuickJS gets is the
  heap's block itself. Alignment is the heap's own 4 bytes, as today.
- **Owner numbers are 24 bits.** `Owners::claim` gives numbers from 1 to 16,777,215, then starts
  again at 1, skipping a number a place still holds. A claim is made at each load of a recipe; at one
  a minute the numbers last 31 years before they start again. A block that outlives its owner and
  meets a reused number is counted to that later owner: accepted (Edge cases).
- **The heap's own block headers are counted.** Each block's charge is its allocated size
  (`heap_caps_get_allocated_size`) plus `HEAP_BLOCK_OVERHEAD`, the heap's own header, a constant
  measured in QEMU at plan step 1 (the PSRAM free drop less the allocator's count, divided by the
  blocks, rounded up to a multiple of 4, at least 4: 8 B if the measure is the 6 B of spec 088's
  review) and written next to it. QEMU's engine study checks it (R8). The same constant counts the
  room before and after (R6).
- The Mac and Linux have no allocator of their own (the core forbids `unsafe`, D11): the patch only
  stops QuickJS from touching three bytes nothing else reads there. Every test on the three
  platforms runs over the patched source.

### R5: The shim's compile depth, then the trims (lever 4)

- **The compile-depth check** (the 2026-11-29 line). A test compiles the shim (an empty recipe's
  load) under decreasing stack limits, in steps of 256 B, and prints the smallest limit at which it
  loads: `shim compile depth: <n> B of <RUNTIME_STACK_BYTES> B`. It fails when `n` is above three
  quarters of the platform's `RUNTIME_STACK_BYTES` (32,768 B on the Mac and the CI's Linux, 64 bits;
  16,384 B on the box, 32 bits): a margin of 25 %. Step 1 records the baseline on each platform. It runs on the Mac and in the
  CI's Linux debug build (`validate.sh --only rust`), so it fails before a load does. QEMU's engine
  study loads the shim under three quarters of the box's 16 KB (12 KB) in its own study runtime and
  prints `engine study: shim compiles under 12288 B: ok`.
- **Then the trims**, each a sub-piece of its own, in this order: (a) the slot lookup inlined;
  (b) `stop` merged into `call`; (c) one entry dispatcher in place of the separate entry functions
  of the thin layer (`def`, `validate`, `start`, `call`, `settle`, `refresh`, `stop`, `rejected`).
  A sub-piece is kept only when, measured after it:
  - it saves at least 512 B in a next context in QEMU (spec 088's rule);
  - the engine thread's stack keeps at least 2,560 B unused with `depth-host` in QEMU (the 2,048 B
    gate plus 512 B);
  - the compile-depth check passes on the Mac, the CI's Linux and QEMU.

  Otherwise it is reverted, its measure written in D123, and its inbox line stays.

### R6: The room above the 8 scripts never shrinks, counted honestly

"Honest" means the heap's real use, block headers included. Before this spec, the allocator's
count left out the heap's own headers (about 6 B a block, `docs/memory-budget.md`).

- **Before** (plan step 1, QEMU, main's code): `room before = 798,720 B − (runtime count of the 8
  scripts + their blocks × HEAP_BLOCK_OVERHEAD)`, the same constant as after.
- **After**: `room after = 802,816 B − (the runtime count of the 8 scripts, books and heap headers
  included)`.
- Pass: `room after ≥ room before`. The QEMU script phase prints both (R8). Estimate, in bytes,
  with `HEAP_BLOCK_OVERHEAD` = 8 and 7,442 blocks: before 798,720 − 595,672 − 59,536 = 143,512 B;
  after 802,816 − (595,672 − 29,768 + 59,536 + books of the mix, about 4,000) = 173,376 B. Without
  the heap headers counted the after-room would be about 232,900 B.

### R7: The bounds of the book's charge

- `MAX_BOOK_STEP` = 1 KB, in `crates/core/src/recipes/script/limits.rs`: above the largest growth
  of `Book::heap_bytes()` one operation can make. The state text uses `reserve_exact` and holds at
  most 512 B (`book.rs:479`, `:488`); the other steps are the `Vec` doublings of the handlers (6 B
  each), the timers (24 B each) and the aliases' text (at most 512 B). A unit test runs every
  growing operation through every doubling its bound allows, with the real `Handler` and `Timer`
  sizes, and checks the growth is at most `MAX_BOOK_STEP`.
- A refused `state.set` (over 512 bytes) does not grow the text (spec 088's rule), so it is
  refused with today's `state is over 512 bytes` before the share is asked.
- The books' worst case is unchanged (16 instances at every bound, `Book::heap_bytes` 27,632 B
  on the Mac, 1,727 B an instance). It is now inside the 784 KB.

### R8: The measures that judge it

Each measured on main's code at plan step 1 (baseline) and after each piece, written in
`plan.md`'s table:

- **QEMU** (`sh scripts/quiet.sh sh scripts/qemu.sh`): the `script phase: 8 scripts` runtime and
  shares; the blocks and what their owner costs; the room before and after (R6, a new line
  `script phase: room above the 8 scripts <n> B, honest before <m> B`); the 8 scripts' PSRAM free
  drop (the `psram` figure); the engine study's next-context cost and, new, `engine study: next
  context heap drop <n> B, counted <m> B` (pass: `m ≥ n`); the admission line; the internal RAM's
  lowest; both stacks with `depth-host`; the average per call over 5 runs.
- **QEMU, memory returned**: after the 8 scripts are unloaded, in the phase's order (each recipe
  removed, its instances stopped first, before `book-bounds` loads), `script phase: after unload
  runtime <n> B, anchor <m> B, books <b> B, foreign owners <k>`: pass when `n ≤ m + 12 KB` (the runtime keeps atoms and tables QuickJS never shrinks: 7,688 B measured in QEMU, see "Decided in autonomy"), `b = 0` and `k = 0`. `k`
  counts the frees that read a number that is not 0 and was **never claimed** (above the last
  number given): a corrupt header. A free under a released number (a block that outlived its
  recipe) or under 0 (the runtime's own blocks) is legitimate and not counted in `k`.
- **Mac**: `memory_worst_case` (the engine less the charged books under 1 MiB; the books' line);
  `memory_worst_case_checks`; `engine_layouts`; the 16-instance burst median over 5 runs.

## Living spec delta

### docs/living-spec/README.md

- Changed (:174, the heap gate of the QEMU phase): "38 KB for the engine's one runtime: its empty
  context, 26 KB, and the owner of each block, 11 KB" → "its empty context, 26 KB, and the heap's
  headers of a share's blocks (the owner is in QuickJS's own header since spec 098); the gate stays
  612 KB".
- Changed (:182, the QEMU script phase): "the count of blocks with what their owner costs" → "the
  count of blocks, the room above the eight scripts against the room before spec 098 (heap headers
  counted in both), and what the runtime holds after they are unloaded against the empty context
  kept first"; "more than `SHARED_MEMORY_LIMIT` KB (780 KB)" → "(784 KB)". New: "the run fails
  when the room is below the room before, when the runtime after unloading is not the empty
  context's, or when a block is freed under an owner it was not charged to".
- Changed (:1614-1620, script bounds):
  - "one QuickJS runtime of at most `SHARED_MEMORY_LIMIT` (780 KB)" → "(784 KB, the instances'
    bookkeeping included)";
  - "on the box the allocator remembers the owner of each block in a 4-byte header, a block that
    grows keeping its first owner, owner numbers never given twice" → "on the box the allocator
    remembers the owner of each block in three bytes of QuickJS's own block header, counts each
    block with the heap's own header, a block that grows keeping its first owner, owner numbers of
    24 bits given again only after 16,777,215 claims";
  - new: "Each recipe's share also holds its instances' bookkeeping (handlers, timers, state): an
    API call that would take it past the share, or the runtime past its limit, fails the recipe
    alone with the same `out of memory (limit 224 KB)`."
- Changed (:1641, "The engine keeps each instance's handlers, timers and state ... itself") →
  "... itself, once (the state an instance serves and saves is the one its calls keep)".
- Changed (:1707-1714, "Shows its resources"): "A script's `held` is its share as counted" → "its
  share as counted, its instances' bookkeeping included"; "`runtime` ... what the engine's one
  runtime holds in all" → "... in all, the instances' bookkeeping included".
- Changed (:2924, memory): "816 KB for the scripts (the runtime's `SHARED_MEMORY_LIMIT`, 780 KB, 8
  recipes of at most 224 KB each, and the instances' bookkeeping, 36 KB at its bounds), counted
  beside the engine's" → "784 KB for the scripts (the runtime's `SHARED_MEMORY_LIMIT`, 8 recipes
  of at most 224 KB each, their instances' bookkeeping and the heap's block headers included),
  counted beside the engine's".

### No longer true

Found by `grep -rn "BOOK_BYTES\|\b780\b\|\b816\b\|798720\|4-byte owner\|header of 4\|never given
twice"` over the repository (`specs/`, `target/`, `vendor/` excepted; 2026-12-02):

- **docs/memory-budget.md**:
  - :29 (the engine study row): the next context's figures and the new heap-drop line.
  - :31 (the heap's block headers, "**not added**") → counted since spec 098 (`HEAP_BLOCK_OVERHEAD`
    per block), with the before and after figures.
  - :75 (the scripts' row: "780 KB", "816 KB = 780 KB for the runtime + 36 KB of books", "a 4-byte
    owner before each block", "the owner of each block: 9,413 blocks, a 4-byte header 37,652 bytes")
    → 784 KB with the books and heap headers inside, the owner in QuickJS's header, the new QEMU
    figures.
  - :76 ("the arithmetic is 26 KB under") → 58 KB.
  - :83-84 ("scripts 816 = 2022 KB, margin ... +26 KB", "scripts 816 = 1426 KB, margin 622 KB",
    "The scripts' 816 KB") → "scripts 784 = 1990 KB, margin +58 KB"; the realistic home 1394 KB,
    margin 654 KB.
  - :116 (the small Rust blocks: "since spec 088 the instances' books join them") → the books are
    also charged to their recipe's share; the engine keeps no copy of a running instance's state.
- **docs/decisions.md**: D115's title gains "formula amended by D123"; D88 :1796 ("the allocator
  writes the owner in a 4-byte header") and :1810 ("owner numbers are never given twice") → gain
  "(in three bytes of QuickJS's header, 24 bits, given again after 16,777,215 claims: D123)".
- **crates/core/src/recipes/kept.rs**:110-119 and **crates/core/src/home/cursor.rs**:323 (they read
  `running.state` and a borrowed `state_of`) → the owned text asked of the recipe (R1).
- **docs/architecture.md**:50 (the script runtime row): `shared.rs` counts the books in each share;
  the owner in QuickJS's header (`vendor/rquickjs-sys`).
- **crates/core/src/recipes/mod.rs**:60-74 (`MAX_SCRIPT_RECIPES`'s comment, `BOOK_BYTES`,
  `SHARED_MEMORY_LIMIT` = 780 KB) → 784 KB, the books inside, `BOOK_BYTES` gone.
- **crates/core/src/recipes/script/shared.rs**:1-12 and :25-31 (the owner "written in the header of
  each block", "never given twice") → three bytes of QuickJS's header, 24 bits.
- **crates/core/tests/memory_worst_case.rs**:85-103 and :1262-1346 ("780 KB on the box, and the
  books' 36 KB beside it", `BOOK_BYTES`) → the books inside 784 KB; the books' assertion of R8.
- **crates/core/tests/memory_worst_case_checks.rs**:189 (the Mac's limit text) → checked against the
  new limit.
- **crates/host/tests/box_session_script.rs**:2213 (`EIGHT`: "runtime 595672 B of 798720 B") and
  :2853 ("above the 780 KB limit") → the new sample, its new lines and 784 KB.
- **ui/src/components/settings/ResourcesCard.test.tsx**:260 ("555 KB of 780 KB") → "of 784 KB".
- **firmware/src/script_alloc.rs**:49-52, :128-141 (the 4-byte header and its alignment note) → the
  three bytes of QuickJS's header, `HEAP_BLOCK_OVERHEAD`.
- **firmware/src/script_phase.rs**:812 and :964 (`owner of a block: ... a header of 4 bytes`) → the
  new lines of R8.
- **scripts/lib/firmware.sh**:279-285 (the comment of `SCRIPT_PHASE_HEAP_LIMIT_KB`: "the 4-byte
  owner of each block ... (37,652 bytes)") → the owner is in QuickJS's header; the gate's value is
  unchanged (612 KB: the heap's real use only falls).
- **vendor/rquickjs-sys/SOLITE.md**: a fifth change (R4).
- **README.md, CLAUDE.md, `.claude/skills`, docs/sowel-subset.md**: none found (searched the same
  names).
- **docs/specs-index.md** and older `specs/`: history, left as written.

## Acceptance criteria

- [ ] `git diff main -- recipes/scripts crates/core/tests/fixtures/scripts/big-recipe.js
      crates/core/tests/fixtures/shim_golden.json` is empty; their tests pass.
- [ ] `SHARED_MEMORY_LIMIT` = 784 KB, `BOOK_BYTES` gone; `docs/memory-budget.md`'s worst case reads
      `scripts 784 = 1990 KB, margin +58 KB`; D123 written.
- [ ] `memory_worst_case`: the engine's peak less the charged books under 1 MiB; with 16 books at
      every bound, the engine's peak grows by at most the books' charged growth plus 1 KB (8,188 B
      over it at main).
- [ ] A recipe whose book would pass its share, or the runtime's limit, fails alone with
      `out of memory (limit 224 KB)`; the other recipes run on.
- [ ] QEMU: the 8 scripts' PSRAM free drop, in bytes, falls by at least 4 B × their blocks − 2,048 B
      (the slack covers blocks at the heap's minimum size, which do not shrink); the engine
      study's next context counted ≥ its heap drop; the room after ≥ the room before (R6); after
      unloading, the runtime holds the empty context's bytes and at most 12 KB more (atoms and tables
      QuickJS never shrinks), and no block is freed under an owner number nobody was given; 8 scripts loaded, the admission line passes, internal RAM above 64 KB.
- [ ] The compile-depth check passes on the Mac and the CI's Linux (at most 24,576 B of 32,768 B)
      and QEMU (the shim loads under 12,288 B), with step 1's baselines in `plan.md`.
- [ ] Each lever-4 sub-piece kept meets R5's three conditions; each reverted one is in D123 with its
      measure.
- [ ] Both stacks above their 2,048 B gate with `depth-host`; the average per call (QEMU, 5 runs) and
      the Mac's burst median (5 runs) within 10 % of the baseline, read by the build and written in
      `plan.md` (not asserted in the CI: the Mac's figure is noisy); no call over 200 ms.

## Edge cases

- **16 instances at every bound** (8 copies of `book-bounds.js`, 2 instances each): all start; their
  books are inside 784 KB; the engine keeps nothing beside them that grows with them (R8).
- **A recipe's share exceeded by its book**: a script near its share (its own allocations) calls
  `on`, `after` or `state.set`: refused before the book grows, `out of memory`, the recipe fails
  alone; its books' charge goes back with its instances; the others run on.
- **The runtime full while the share is not**: the same refusal, through the runtime's limit.
- **A refused `state.set` over 512 bytes**: `state is over 512 bytes`, as today; the share is not
  asked (R7).
- **An instance removed**: its book's charge returns to its recipe's share at once
  (`script.held` falls by `RunStats::book`'s part); a recipe removed: its share returns to 0 and its
  blocks, freed later, count for nobody, as today.
- **A block that outlives its recipe** (a runtime-wide atom): freed under a released number, it
  counts for nobody, as today; if its number was given again (after 16,777,215 claims), it is
  credited to the later owner, never below 0 (accepted, decided in autonomy).
- **A block grown by another recipe's call**: keeps its first owner, as today (the owner's bytes are
  in the header, copied by `realloc`).
- **The `JSRuntime` block**: the engine's runtime lives with the engine (`SharedRuntime` keeps its
  anchor), but a runtime is dropped in the tests and in QEMU's study runtimes: freed with its owner
  (0) read from its header, not from its first field.
- **A start with a restored state near the share**: refused before the book grows, as a start out of
  memory (R2).
- **A call that changes only the listen set**: `state: None`, no `state.changed`, the listen set
  sent.
- **The stack check**: the trims of lever 4 never take the engine thread under 2,560 B unused with
  `depth-host`; the shim's compile keeps 25 % of the stack on each platform.
- **A script naming `Map` lazily** (`globalThis["Ma" + "p"]`): not applicable, lever 6 is out of
  scope; `Map` and `Set` stay as today (the golden file and the catalogue's tests cover them).
- **A failed or stopped instance's state**: `{}`, as today; the state restored at boot is held by the
  engine until the first start, as today.
- **A call that changes only the state**: `recipe.instance.state.changed` sent and the instance
  marked unsaved, as today, with no copy kept by the engine.

## Sowel contract

None. The script API (Sowel's script-recipe format, `docs/technical/recipe-development.md`) is
unchanged; `GET /system/resources` is a Solite route whose fields do not change (only what `held`
counts).

## Decided in autonomy

- **The runtime after unload: the empty context plus at most 12 KB** (amended at the review, 2026-12-02;
  the spec first said equal). QEMU measured 33,964 B beyond the runtime's base against the anchor's
  26,276 B after the 8 scripts were unloaded, 7,688 B more: the atom table and the shape and class
  tables the 8 contexts grew, which QuickJS never shrinks. A recipe's share left charged would be
  50 KB or more, and a leak under 4.6 KB above the measure goes unseen. The gate is
  `RUNTIME_LEFT_AFTER_UNLOAD` in `scripts/lib/firmware.sh`; the living spec says the same.
- **Timing, measured at the review** (2026-12-02; main's code then this change; median of 5): QEMU
  average per call, 3 instances 6,648 then 6,895 us (+3.7 %), 4 instances 6,543 then 6,643 us (+1.5 %),
  no call over 113 ms; the Mac's burst of 16 calls (`crates/core/tests/script_burst.rs`, release)
  811 then 842 us (+3.8 %). All within 10 %. A first reading of the burst gave 1,260 us (+55 %): the
  runtime's count, which walks the heap on the Mac, was read three times in `Slot::end` instead
  of twice; fixed.
- **The room before is a constant**, 171,880 B (QEMU, main's code, 2026-12-02, step 1), not a figure
  recomputed from the run, so that the gate can fail.
- **`solite_malloc_size` is a safe function over a context's pointer** (the Mac's live term needs it
  and the core forbids `unsafe`): a documented exception of D11, D123 says so; its one caller passes
  `Ctx::as_raw()`.

- **Scope: levers 1 to 4; 5 and 6 out.** Levers 2 and 3 reach K5b's +58 KB margin. Lever 1 gives
  the most room (about 30 KB real) and makes the count honest, for a small C patch under an existing
  `#ifdef` and an allocator change in the firmware, which already holds the scripts' only `unsafe`.
  Lever 4 is gated by its own measures. Levers 5 and 6 touch what a script sees, for room the target
  does not need.
- **Levers 2 and 3 together**: charging the books inside the limit without removing the engine's
  copy of the states would leave 8,188 B on no line (measured 2026-12-02).
- **Lever 1's and lever 4's savings stay as room**, not taken off the ceiling: the row's title is
  room, and the margin target is met without them.
- **The heap's block headers are counted** (`HEAP_BLOCK_OVERHEAD` per block): the +58 KB margin is
  then a real figure; lever 1 pays for most of it.
- **24-bit owner numbers, reused after 16,777,215 claims**: three bytes are what QuickJS's header
  leaves; a fourth would take the GC byte. A reuse needs a block to outlive its recipe for
  16 million loads; its bytes would be credited to a later recipe, never below 0.
- **The book's check before a growing operation uses `MAX_BOOK_STEP` (1 KB)**, not the exact
  growth: one rule, no undo of a half-made change, and a refusal at most 1 KB early.
- **A book refusal is QuickJS's own `out of memory`**: the script and the engine see one kind of
  memory refusal, with today's handling and text.
- **`Recipe::state` without a default**: every implementor (the script recipe and three test
  doubles) answers it; a default answering `None` would hide a state silently.
- **The books' small blocks are charged to the PSRAM line** although on the box a block of 512 B or
  less lands in internal RAM (`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL`): one rule, conservative, so
  +58 KB is a floor; `docs/memory-budget.md`'s row says so (spec review question, answered here).
- **A book refusal up to 1 KB early** for a recipe at the edge of its share is accepted: today such a
  recipe is at most 1 KB from failing on its next allocation anyway (spec review question).
- **The start's charge is checked too** (R2), so no growth of a book escapes the limit.
- **G stays spec 088's 128,320 B**: this spec does not re-measure spec 088's per-context saving, and
  its own savings are room (above).
- **The trims of lever 4 are kept or reverted one by one** with spec 088's 512 B rule and a stack
  gate with 512 B of slack.

## Decision D123 (draft for `docs/decisions.md`)

D123: The books inside the scripts' limit, the state kept once, the owner in QuickJS's block header
(spec 098; amends D115's formula and D88's owner header).

- **Date**: 2026-12-02 (autonomous run; the figures are filled in at the build's last measure).
- **Context**: D115 left the scripts' line at 816 KB = `SHARED_MEMORY_LIMIT` 780 KB + the books'
  36 KB, a worst-case margin of +26 KB, with the heap's own block headers (about 37 KB at the 8
  scripts' mix) on no line and the engine keeping a second copy of each running state.
- **Choice**:
  - The books are charged to their recipe's share and to the runtime's count; a growing API call is
    checked first against `MAX_BOOK_STEP` (1 KB) and refused as QuickJS's `out of memory`.
  - The engine keeps no copy of a running instance's state; `Recipe::state(handle)` serves it.
  - `SHARED_MEMORY_LIMIT` = `C` = 896 KB − floor16(G) with G = 128,320 B (D115) = 784 KB;
    `BOOK_BYTES` removed. Worst-case margin +58 KB.
  - The owner's number in the first three bytes of QuickJS's own `JSMallocBlockHeader` (vendored
    patch, `JS_ARENA_LARGE_BLOCKS_ONLY`; the `JSRuntime` given that header too); 24-bit numbers,
    reused after 16,777,215 claims. Each block counted with `HEAP_BLOCK_OVERHEAD` = `<n>` B.
    Measured: `<blocks>` blocks, PSRAM `<n>` B less; room `<before>` → `<after>` B.
  - The shim's compile depth checked at 25 % of the stack on each platform: `<Mac>`, `<Linux>`,
    `<QEMU>` B. The lever-4 sub-pieces kept: `<list, with measures>`; reverted: `<list>`.
- **Why**: the books and the heap's headers are real memory of the scripts; the budget is only
  worth its margin when they are on its line. The engine's copy of the states had to go for the
  books' charge to be the whole of what they cost. The owner's 4-byte prefix duplicated three bytes
  QuickJS writes and never needs when its arena is off.
- **Alternatives**:
  - Charging each book its bound at the start (2.3 KB an instance): the room above the 8 scripts
    would shrink by about 25 KB.
  - Keeping the engine's copy and a residual on the scripts' line (8 KB): margin +50 KB.
  - A side table of owners (8 bytes an entry at least, 59 KB at the mix).
  - Levers 5 and 6 (getters on a prototype, a lazy `Map`/`Set`): they change what a script sees.

## How the user will check it

- **QEMU**, before and after, side by side in `plan.md`: the 8 scripts' runtime, blocks and PSRAM
  drop; the room before and after (R6); the after-unload line; the engine study's next context
  counted against its heap drop; the compile depth; the internal RAM; both stacks; the time.
- **The worst-case budget line** in `docs/memory-budget.md`: `scripts 784 = 1990 KB, margin
  +58 KB`.
- **Mac**: `cargo test -p solite-core --features script-recipes --test memory_worst_case --
  --nocapture` (the engine less the books under 1 MiB, the books' line); the share-refusal test;
  the compile-depth line.
- **Resources page** (host, `--sim scenarios/garage.json --serve`): the Recipes bar reads against
  1,568 KB on the Mac (784 KB on the box), each recipe's held including its instances' books.
- **Box**: nothing in this spec (no flash); read at the next box session.
