# Architecture: Spec 066

## Files
- `crates/recipe-sdk/src/recipe.rs`: `Recipe::start_with_state(.., state)`, default `start`.
- `crates/core/src/recipes/kept.rs` (new): `write_kept` (one instance's entry), `restore_kept`
  (tolerant read), the dirty flags (`kept_unsaved`, `take_kept`, `mark_kept`), `MAX_KEPT_FILE_BYTES`.
- `crates/core/src/recipes/mod.rs`: `Slot.restored` and `Slot.unsaved`, `removed_unsaved`;
  `start_slot` calls `start_with_state` with the kept state, once.
- `crates/core/src/recipes/script/{runtime.rs,shim.js}`: `Op::Start` carries the state; the shim
  loads it into the instance's `st` before `defn.start`.
- `crates/core/src/home/{cursor.rs,recipe_ops.rs}`: `ListCursor::saved_recipe_state`,
  `take_recipe_state_cursor`, `recipe_state_unsaved`, `restore_recipe_state`.
- `crates/core/src/engine/{storage.rs,saver.rs}`: `RECIPE_STATE_FILE`, `load_recipe_state`,
  `load_home` restores it; the saver writes it on `RECIPE_STATE_INTERVAL_MS`, outside
  `definitions_unsaved`.

## The file
```
[{"id":"<uuid>","state":{"timerExpiresAt":"..."},"log":[{"id":7,"instanceId":"<uuid>","timestamp":"...","message":"...","level":"info"}]}]
```
No version field: an array like `recipes.json`; an unknown field of a later release is ignored by
serde, a later release changing the layout names a new file.

## Decisions
- A file of its own (not fields in `recipes.json`): the params file is rewritten on every
  definition change; the state changes with every motion. Two schedules, two files. The older
  release never opens it (D54), and the backup archive does not carry it: a restore is a
  configuration restore, and the archive's unknown-file refusal stays untouched.
- Every 10 minutes at most, not every 2 s (D40): a log line is not a definition; the devices'
  values are written on the same scale (D13). 6 writes an hour; a power cut loses 10 minutes of
  log.
- Gate and retry: same gate as the other files (the clock wait); on failure `mark_kept` and the next
  interval, never a tight loop.
- The engine is given the state through a defaulted trait method, so no other recipe changes.
- Timers: not persisted, as Sowel; scripts resume from their own keys.
