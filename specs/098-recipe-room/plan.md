# Plan: Spec 098

## Steps

- [x] 1. **Baselines, at main's code, before any change** (the branch's first measures):
      QEMU (`sh scripts/quiet.sh sh scripts/qemu.sh`): the 8 scripts' runtime, blocks, PSRAM drop,
      admission, internal RAM, both stacks with `depth-host`, the average per call over 5 runs; the
      engine study's next context (its count and its PSRAM free drop), from which
      `HEAP_BLOCK_OVERHEAD` is derived (drop less count, over the context's blocks, rounded up to a
      multiple of 4, at least 4); the honest room before (R6). Mac: `memory_worst_case`,
      `memory_worst_case_checks`, `engine_layouts`, the 16-instance burst over 5 runs. Written in the
      table below.
- [x] 2. Living spec delta applied (`docs/living-spec/README.md`).
- [x] 3. **Lever 3, the state kept once** (R1): `Recipe::state`, `Update.state: Option<String>`,
      `Running.state` removed, `state_of` asks the recipe; the three test doubles. Mac measures.
- [x] 4. **Lever 2, the books charged** (R2, R3, R7): `Owners::books`, the native's `MAX_BOOK_STEP`
      check and the delta charge, the credit at stop and removal, `total_held` and `begin` with the
      books, the allocator's `fits` with the books; `SHARED_MEMORY_LIMIT` 784 KB, `BOOK_BYTES`
      removed. Mac measures, then QEMU.
- [x] 5. **Lever 1, the owner in QuickJS's header** (R4): the C patch and its `_Static_assert`s,
      `SOLITE.md`; 24-bit owners in `Owners::claim`; the allocator without its prefix, with
      `HEAP_BLOCK_OVERHEAD` and the unknown-owner counter; the QEMU lines and gates of R8. QEMU
      measures. If it cannot pass on the three platforms: reverted alone, reported (Risks).
- [x] 6. **The compile-depth check** (R5): `crates/core/tests/shim_compile_depth.rs`, the QEMU study's
      12 KB load. Measured on the Mac and in QEMU; the Linux debug figure read from the CI.
- [x] 7. **Lever 4's sub-pieces**, one at a time, (a) slot lookup inlined, (b) `stop` into `call`,
      (c) one entry dispatcher: each measured (QEMU next context, engine stack, compile depth on the
      Mac and QEMU), kept or reverted by R5's rule; the golden file green after each.
- [x] 8. Docs: `docs/memory-budget.md` (the rows and arithmetic of "No longer true"), D123 with the
      final figures, D115's and D88's titles, `docs/architecture.md`, the code comments and samples
      listed.
- [x] 9. Interface: not applicable beyond the test sample (`ResourcesCard.test.tsx`); no screen
      changes.
- [x] 10. Box: not in this spec (no flash); read at the next box session.

### Measures (filled by the build)

| Figure | baseline (main) | lever 3 | lever 2 | lever 1 | lever 4 kept |
| ------ | --------------- | ------- | ------- | ------- | ------------ |
| Mac: engine worst case less charged books (B; ceiling 1,048,576) | 1,048,141 (435 B under; 1,048,045 before spec 096) | 1,047,165 | 1,047,165 | 1,047,653 (final, with spec 097 merged: 923 B under) | none kept |
| Mac: 16 books at every bound, peak growth / charged growth (B) | 33,740 / 25,552 | 25,578 / 25,552 | 25,578 / 25,552 | 25,578 / 25,552 | |
| QEMU: 8 scripts' runtime count (B) / limit (B) | 595,796 / 798,720 | | | 599,641 / 802,816 (books 3,845 inside) | |
| QEMU: 8 scripts' blocks | 7,442 | | | 7,442 (4,517 in the PSRAM window) | |
| QEMU: 8 scripts' PSRAM free drop (B) | 536,128 | | | 518,960 | |
| QEMU: honest room before / room after (B, R6) | 171,880 (H = 4) | | | 203,175 | |
| QEMU: engine study next context, count / heap drop (B) | 39,228 / 41,180 (488 blocks) | | | 39,308 / 39,308 | (a) 39,060, (a)+(b) 38,736: reverted |
| QEMU: after unload runtime beyond its base / anchor / books / foreign owners | | | | 33,964 / 26,276 / 0 / 0 | |
| QEMU: admission (B) | 540,840 vs 634,880 | | | 544,350 vs 638,976 | |
| QEMU: internal RAM lowest (KB) | 94 | | | 94 | |
| QEMU: engine / `script` stack unused with `depth-host` (B) | 2,592 / 8,168 | | | 2,824 / 8,396 (after spec 097's merge; 2,744 / 8,308 before it; 2,472 / 8,036 before the start's locals moved to `admit`) | none kept |
| Shim compile depth, Mac / Linux CI (B of 32,768); QEMU loads under 12,288 B | 14,080 (debug, Mac, at main's shim) / read from the CI | | | 14,080 / read from the CI; QEMU ok | 14,080 (a)+(b) |
| `HEAP_BLOCK_OVERHEAD` (B, from the study's drop less count over its blocks) | 4 (1,952 B over 488 blocks) | | | 4 | |
| QEMU: average per call (us), 3 instances / 4 instances, median of 5 runs | 6,648 / 6,543 (runs 6,927 6,647 6,648 6,582 6,748 / 6,719 8,362 6,459 6,454 6,543) | | | 6,895 / 6,643 (runs 6,940 6,895 6,761 6,995 6,751 / 6,806 6,648 6,562 6,643 6,588): +3.7 % / +1.5 % | |
| Mac: 16-instance burst median (us), `script_burst.rs`, release | 811 (runs 809 811 811 812 809) | | | 842 (runs 842 845 840 838 843): +3.8 % | |

The baseline column is this branch's own at main's code (QEMU 2026-12-02, two runs; the Mac's by `memory_worst_case`). The lever columns are filled where a lever was measured alone (the Mac's, for lever 3); the QEMU figures are those of the final build, levers 1 to 3 together (a QEMU run is 5 minutes of build and emulation).

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `shim_golden.rs` | The whole golden matrix, after every step | Unchanged outcomes (`shim_golden.json` not touched) |
| the catalogue tests and `big-recipe` | Every existing test | Pass with the sources unchanged |
| `recipes/mod.rs` (unit) | A running instance's state served by `state_of` | The book's text through `wfJson`, the same text as before the change |
| `recipes/mod.rs` (unit) | A call that changes only the state; a call that changes nothing | `recipe.instance.state.changed` and unsaved for the first; neither for the second |
| `recipes/mod.rs` (unit) | `state_of` for a stopped, a failed, a restored-not-started and an unknown instance | `{}`, `{}`, `{}`, `None` |
| `recipes/mod.rs` (unit) | A call that changes only the listen set (`state: None`, `listen: Some`) | No `state.changed`, not marked unsaved for the state; the listen set applied |
| `recipe-sdk` (unit) | `Update::check` with `state: None`; with a state over 512 B | Ok; refused as today |
| `script_recipes.rs` | A start with an empty book and no restored state | The update carries `Some("{}")`-equivalent state, as a start always does |
| `kept.rs` (unit) | `write_kept` for a running instance and for one restored but not started | The recipe's state; the restored text |
| `recipes/mod.rs` (unit) | An instance restored at boot (spec 066), before and after its first start | The restored text is given to `start_with_state`; after the start the state comes from the recipe; the engine keeps no copy |
| `script_recipes.rs` | `recipe-state.json` taken with 4 running instances whose states differ | The file holds each instance's state, as before; the engine's peak during the write grows by at most one state (one instance at a time) |
| `book.rs` (unit, R7) | Every growing operation (`on` with a new alias, `onZone`, `onMotionReport`, `after`, `every`, `at`, `state.set`, `state_restore`) through every `Vec` doubling its bound allows, with the real `Handler` and `Timer` sizes | `heap_bytes` grows by at most `MAX_BOOK_STEP` |
| `book.rs` (unit) | A `state.set` refused over 512 bytes | `state is over 512 bytes`; `heap_bytes` unchanged; the share not asked |
| `script_memory.rs` | One instance's book filled: its recipe's `held` and the runtime's held | Both grow by the book's `heap_bytes` growth |
| `script_memory.rs` | A recipe in a test runtime whose share leaves less than `MAX_BOOK_STEP`; its script calls `on` with a new alias, then `after`, then `state.set` | Each refused: the recipe fails alone with `out of memory (limit <share> KB)`; a second recipe in the runtime runs on |
| `script_memory.rs` | In one call, the script first allocates its own memory (an array) to within `MAX_BOOK_STEP` of its share, then calls `on` with a new alias (the Mac's live term) | Refused `out of memory`; without the array the same `on` is accepted |
| `script_memory.rs` | A start with a restored state of 512 B, the share left smaller than the book's charge | The start fails as out of memory; the share unchanged |
| `script_memory.rs` | A runtime whose limit leaves less than `MAX_BOOK_STEP`, the share not full | The same refusal, through the runtime's limit |
| `script_memory.rs` | An instance stopped; then its recipe removed | Its book's bytes leave the recipe's `held` and the runtime's at the stop; the share returns to 0 at the removal |
| `script_memory.rs` | 16 instances at every bound (8 × `book-bounds`, 2 each) | All start; runtime held (books included) under the Mac's limit; each recipe's `held` includes its two books |
| `memory_worst_case.rs` | The main worst case | The engine's peak less the charged books under 1 MiB, not above the baseline |
| `memory_worst_case.rs` | 16 books at every bound against empty books | The engine's peak grows by at most the books' charged growth plus 1 KB (it grows 8,188 B more at main: the test fails on main, passes after lever 3) |
| `memory_worst_case_checks.rs` | 8 scripts pushed to 85 % of the Mac's limit, 16 instances | Pass at 1,568 KB, books included |
| `recipe_install.rs` | The runtime (books included) at the new limit less 160 KB, then 1 byte more | Admitted; refused `Not enough room in the script engine for <id>: ...` with the new figures |
| `shared.rs` (unit) | `claim` at 16,777,215, the next claim with number 1 held by a place | 16,777,215, then 2 (1 skipped); never 0 |
| `shared.rs` (unit) | `sub` on a released or unknown number, and below 0 | No count changes; never below 0 |
| `shared.rs` (unit) | Books added to an owner, then `release` | `books_total` back to what the other owners hold (0 alone); `held` of the released number 0 |
| `shared.rs` (unit, the box's path) | `fits` with `used + books_total + size` at the limit and 1 byte over; `held(owner)` with books at the share and 1 byte over | Fits; refused; fits; refused |
| `shared.rs` / `limits.rs` (unit) | A `SharedRuntime` dropped (Mac, Linux) | The runtime frees with no panic; Owners' counts at 0 |
| `quickjs_header.rs` (new, core test) | The patch's self-test `JS_SoliteHeaderSelfTest()` (C, in the vendored `quickjs.c`), called through a safe wrapper `rquickjs_sys::solite_header_self_test() -> bool` in the vendored crate (its `unsafe` stays there; the core keeps `forbid`): it allocates a block through a runtime, writes the three owner bytes, and reads `gc_obj_type`, `mark` and `ref_count` back | `true` on the Mac and Linux; QEMU's study calls it and prints `engine study: header self-test ok` |
| `shim_compile_depth.rs` | The shim's load under decreasing stack limits | Prints `shim compile depth: <n> B of <limit> B`; passes when `n ≤ 3/4 × RUNTIME_STACK_BYTES` (Mac, CI Linux debug) |
| QEMU engine study | A next context: the allocator's count against the PSRAM free drop | `counted ≥ drop` |
| QEMU engine study | The shim loaded under a 12 KB stack in the study runtime | `engine study: shim compiles under 12288 B: ok` |
| QEMU script phase | The 8 scripts with the owner in QuickJS's header | 8 loaded; PSRAM drop at least 4 B × blocks − 2 KB under the baseline; room after ≥ honest room before; admission passes; internal RAM above 64 KB |
| QEMU script phase | The 8 scripts unloaded (each recipe removed, instances stopped first) | `after unload runtime <n> B, anchor <n> B, books 0 B, foreign owners 0`; frees under released numbers or 0 not counted |
| QEMU engine study | A study runtime dropped | Its `JSRuntime` freed with owner 0 read from its header; foreign owners 0 |
| QEMU script phase | A block grown in another recipe's call (the existing runtime-wide atom case) | Charged to its first owner (header copied by `realloc`); no unknown owner at unload |
| QEMU script phase | `depth-host` at its deepest, after each lever-4 sub-piece | Engine stack ≥ 2,560 B unused to keep the sub-piece; ≥ 2,048 B always |
| `box_session_script.rs` | The `EIGHT` sample with the new lines; a room below the room before; an unload that does not return to the anchor; an unknown owner; a runtime 1 byte over 784 KB | Pass; each of the four refused with its reason |
| `ResourcesCard.test.tsx` | The sample answer at 784 KB | "555 KB of 784 KB. 5 recipes installed out of 8 possible" |
| QEMU / Mac time | Average per call over 5 QEMU runs; the Mac's burst median over 5 runs | Within 10 % of the baseline; no call over 200 ms |
| Existing behaviour | `sh scripts/validate.sh --pre-merge` | Green on the three platforms (Mac, Linux, Xtensa/QEMU) |

## Validation

- [x] Validate command green (`--pre-merge`; the QEMU job included)
- [x] Agent review done (Opus `code-reviewer`: a critical change, memory and the firmware's
      `unsafe`), blocking findings fixed
- [ ] Demo seen and approved by the user (the QEMU before/after table, the budget line): the figures are in spec.md, measured on 2026-12-02 in the night run the user delegated (merge granted); the user reads them
