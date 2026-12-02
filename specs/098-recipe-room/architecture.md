# Architecture: Spec 098

## Overview

```
before:  QuickJS block = [owner u32][JSMallocBlockHeader 8 B][data]   counted: allocated size (heap header not)
         runtime limit 780 KB          books (Rust heap) 36 KB beside it      engine: Running.state copy

after:   QuickJS block = [JSMallocBlockHeader: owner 3 B | gc 1 B | ref_count 4 B][data]
                                       counted: allocated size + HEAP_BLOCK_OVERHEAD
         runtime limit 784 KB = runtime count + books (charged to each recipe's share)
         engine: no state copy; Recipe::state(handle) reads the book
```

A book operation that can grow (`on`, `onZone`, `onMotionReport`, `after`, `every`, `at`,
`state.set`):

```
native N ──▶ check MAX_BOOK_STEP fits share and runtime (live counts) ──no──▶ refuse: flag set, throw "out of memory"
                 │yes
                 ▼
            book op ──▶ delta = heap_bytes after − before ──▶ Owners: held[owner] += delta, books += delta
```

An instance's start (its empty book and a restored state) is checked and charged the same way.
Stop, failure or removal of an instance: its `heap_bytes` is credited back before the book drops;
an owner released with books still charged has them taken off the total by `release`.

## Data

| Name | Type | Unit | Where |
| ---- | ---- | ---- | ----- |
| `Owners::books[i]`, `Owners::books_total` | `AtomicUsize` per owner place, and their sum | bytes | `shared.rs`: each owner's books (zeroed and taken off the total by `release`), read by `held(owner)`, the allocator's `fits` and `SharedRuntime::total_held` |
| Owner number | 24 bits | | the first 3 bytes of each block's `JSMallocBlockHeader` (box only) |
| `HEAP_BLOCK_OVERHEAD` | `usize` const | bytes | `firmware/src/script_alloc.rs`, measured in QEMU at plan step 1 |
| `MAX_BOOK_STEP` | `usize` const, 1024 | bytes | `crates/core/src/recipes/script/limits.rs` |
| `SHARED_MEMORY_LIMIT` | 784 × 1024 | bytes | `crates/core/src/recipes/mod.rs` (`BOOK_BYTES` removed) |
| `Running.state` | removed | | `crates/core/src/recipes/mod.rs` |
| `Recipe::state(&self, handle) -> Option<String>` | new trait method | | `crates/recipe-sdk/src/recipe.rs` |

Nothing new is stored on the data partition. `recipe-state.json` keeps its format.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/recipe-sdk/src/recipe.rs` | `Recipe::state(handle)`, no default; `Update.state` becomes `Option<String>`: `Some` when the state changed since the last update the engine was given (a start always gives one); `Update::check` checks it when present |
| `crates/core/src/recipes/kept.rs` | `write_kept` (:110-119) asks the recipe for a running instance's state, one instance at a time; the restored text for one not started |
| `crates/core/src/home/cursor.rs` | :323 takes the owned text of `state_of` |
| `crates/core/src/recipes/mod.rs` | `Running.state` removed; `state_of` answers an owned text from `recipe.state(handle)` (`{}` when not running); the change detection reads `update.state.is_some()` where it compared `*update.state != *running.state` (the script recipe decides it with the book's `sent` hash); `BOOK_BYTES` removed; `SHARED_MEMORY_LIMIT` 784 KB and its comment; the three test doubles (`Failing`, `Counting`, `Slow`) answer `state` |
| `crates/core/src/recipes/script/runtime.rs` | `ScriptRecipe::state(handle)`: `wfJson` of the book's text; the book's charge credited when an instance stops or the recipe drops (`:392` already sums `heap_bytes`) |
| `crates/core/src/recipes/script/runtime/native.rs` | Before a growing operation: the `MAX_BOOK_STEP` check (refuse: set the runtime's refusal flag, throw QuickJS's `out of memory`); after it: the delta of `heap_bytes` charged to the instance's owner and to `Owners::books` |
| `crates/core/src/recipes/script/book.rs` | Unchanged logic; a unit test of `MAX_BOOK_STEP` (R7); `heap_bytes` stays the charge |
| `crates/core/src/recipes/script/shared.rs` | `Owners::books[i]` and the total (add, sub, read; `release` takes the owner's books off the total); `fits` with the books term (unit-tested here: the box's path); `claim` wraps at 2^24 − 1 to 1 skipping held numbers; `SharedRuntime::total_held` adds the books; `Slot::begin`'s room for the Mac's QuickJS limit counts the books; a `live_held` for a check during a call on the Mac (held + what the runtime gained since `begin`) |
| `crates/core/src/recipes/script/limits.rs` | `MAX_BOOK_STEP`; the collector's thresholds read the total with the books (through `total_held`) |
| `firmware/src/script_alloc.rs` | `HEADER` 4 → none: the owner written as 3 little-endian bytes at the block's start, read at free and realloc; `fits` adds `owners.books()`; each block charged `allocated size + HEAP_BLOCK_OVERHEAD`; a counter of frees under an unknown owner (sim builds, for the QEMU phase); the `SAFETY` comments rewritten |
| `vendor/rquickjs-sys/quickjs/quickjs.c` | Under `JS_ARENA_LARGE_BLOCKS_ONLY`: `arena_malloc_large`, `arena_calloc_large` and the large branch of `js_arena_realloc` no longer write `u.block_idx` / `block_size_idx`; `js_arena_free`, `js_arena_usable_size`, `js_arena_realloc` tell a large block from the zero-size one by address only; the small-arena branches under `#if !JS_ARENA_LARGE_BLOCKS_ONLY`; `JS_NewRuntime2` and `JS_FreeRuntime` allocate and free the `JSRuntime` behind a `JSMallocBlockHeader` (:2325 calloc, :2335 usable size given the header's address, :2847 free, :2834 the `ENABLE_DUMPS` size); `_Static_assert`s on sizes and offsets (byte 3 checked by a test) |
| `vendor/rquickjs-sys/src/lib.rs` | A safe `solite_header_self_test() -> bool` over the patch's C self-test |
| `crates/core/tests/quickjs_header.rs` (new) | Calls it on the Mac and Linux |
| `vendor/rquickjs-sys/SOLITE.md` | The fifth change |
| `crates/core/src/recipes/script/shim.js` | Lever 4's sub-pieces, each kept or reverted (R5) |
| `crates/core/tests/shim_compile_depth.rs` (new) | The compile-depth check (R5) |
| `crates/core/tests/memory_worst_case.rs` | The books' assertion of R8 (growth ≤ charged growth + 1 KB); `BOOK_BYTES` assertion removed; comments |
| `crates/core/tests/script_memory.rs` or `script_engine.rs` | The share and runtime refusal of a book (a small-share test runtime) |
| `crates/core/tests/memory_worst_case_checks.rs`, `crates/host/tests/box_session_script.rs`, `ui/src/components/settings/ResourcesCard.test.tsx` | Figures and samples at 784 KB; the new QEMU lines parsed and gated |
| `firmware/src/script_phase.rs` | The lines of R8: room before and after, after unload and unknown owners, the engine study's heap drop against the count, the compile under 12 KB |
| `scripts/lib/firmware.sh` | The new gates of the QEMU phase (room, after unload, unknown owners, study count); the heap gate's comment |
| `docs/living-spec/README.md`, `docs/memory-budget.md`, `docs/decisions.md` (D123, D115's and D88's titles), `docs/architecture.md` | The delta and "No longer true" of the spec |

## Reused

- Spec 088's measuring frame: the engine study (`crates/core/tests/fixtures/engine_study.rs`,
  shared with QEMU), `memory_worst_case`'s `books_at_every_bound` and `book-bounds.js`, the QEMU
  script phase's 8 scripts, `depth-host.js`, the golden file as referee.
- `Owners`' existing per-owner counts and the allocator's `fits` (one more term).
- The refusal path of an allocation (`RefusedFlag`, `out of memory (limit N KB)` in
  `runtime.rs:426` and `:750`): a book refusal goes through it unchanged.
- The book's `sent` hash (`book.rs`): already says whether the served state changed.

## Risks

- **The C patch** runs on the three platforms. A missed read of `u.block_idx` would mistake a block
  for an arena block: the `_Static_assert`s pin the layout, and every Rust and QEMU test runs over
  the patched source. If the patch cannot be made to pass, lever 1 is reverted alone (the heap
  headers then stay "not added", as today), and levers 2 and 3 still reach +58 KB.
- **The engine's 1 MiB ceiling** has 531 B of slack (2026-12-02). Lever 3 only lowers the engine's
  peak; the transient state text of an `Update` lives for one call.
- **The stack** (lever 4): each sub-piece is gated by its own measure and reverted otherwise.
