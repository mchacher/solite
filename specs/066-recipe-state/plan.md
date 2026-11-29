# Plan: Spec 066

One pull request.

## Steps
- [x] 1. Living spec and spec files, the index row, the roadmap row, D93.
- [x] 2. Core: `start_with_state`, `kept.rs`, the engine flags, the shim, the cursor, the
      saver's interval, the loader.
- [ ] 3. Tests (`crates/core/tests/recipe_state_kept.rs`), memory header and budget, the
      living spec.
- [ ] 4. `sh scripts/validate.sh --changed`; the full run with QEMU before the merge.
- [ ] 5. Box: the firmware's `Storage` already writes any name; nothing to add. After the next
      release: a restart (`box.sh log`, one write) shows the log and state kept.
