# Architecture: Spec 111

## Overview

One constant: `SHARED_MEMORY_LIMIT` 784 KB → 732 KB. The firmware's allocator
(`firmware/src/script_alloc.rs`), the admission rule (`home/install_ops.rs`), the Mac's limit
(`SYSTEM_SHARED_LIMIT`) and `scripts/lib/firmware.sh`'s QEMU check read it; none holds the figure
itself. `SCRIPT_MEMORY_LIMIT` (224 KB, a recipe's share) is separate and stays.

## Data

None.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/recipes/mod.rs` | the constant and its comments |
| `crates/core/tests/memory_worst_case.rs`, `memory_worst_case_checks.rs` | comments and a printed line naming the box's limit |
| `crates/host/tests/box_session_script.rs` | the script phase log fixture (limit 749,568 B) and the expected reason (732 KB) |
| `docs/memory-budget.md`, `docs/living-spec/README.md` | the figure and the sum |
| `docs/decisions.md`, `docs/specs-index.md` | D139 and the index row (the roadmap is edited on `main`, D101) |

## Reused

The memory budget's arithmetic (D123, D139) and QEMU's script phase.
