# Architecture 058

- `crates/core/src/recipes/script/limits.rs`: `ScriptRuntimes::new_runtime` is called once by the
  engine (a `SharedRuntime` held by `RecipeEngine`, created at the first script); its limit is
  `SHARED_MEMORY_LIMIT`. Each `ScriptRecipe` holds a `Context` of that runtime (plus the shared
  `Runtime` handle: rquickjs keeps the runtime alive while a context lives) instead of its own
  `Runtime`.
- The share: the allocator (the box's `PsramAllocator`, `firmware/src/script_alloc.rs`, and a
  counting wrapper of the system allocator on the Mac where QuickJS's own count is per runtime)
  reads a "current recipe" slot that the core sets before each load and call and clears after
  (calls are serialised: one at a time on the engine or `script` thread). It adds each block to
  that recipe's counter and refuses past its share; a block remembers its owner (a small header,
  or a side table keyed by the block's address: measure the cost, pick the cheaper) so a free
  returns to the owner. With no current recipe (a collection run by the engine), allocations count
  to the runtime only.
- The gate (`limits.rs`: deadline, refusal flag) becomes per call: armed with the calling recipe's
  deadline and share before each call, read after it.
- `RecipeEngine` (`crates/core/src/recipes/mod.rs`): `MAX_SCRIPT_RECIPES` 8; the admission rule of
  R4 in the install path (`crates/core/src/home/script_install.rs`, `recipes/install/job.rs`).
- `GET /system/resources` (`scripts` entries): `held` is the recipe's share counted; a `runtime`
  entry with `held` and `limit`.
- Tests: `crates/core/tests/` (8 recipes together, a share overrun, a loop, removal/update freeing
  the share); `memory_worst_case.rs` with 8 recipes; the QEMU script phase loads 8 (the catalogue's
  7 and the 32 KB test script) and prints the runtime's total and each share.
