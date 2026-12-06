# Architecture: Spec 106

## Overview

```
caller: crate::sort::sort_by_key(&mut list, |x| key(x))      (generic wrapper, small, per type)
  └─ order(n, &mut |a, b| cmp(&list[a], &list[b]))           (one body, dyn comparator)
  └─ apply(list, &order)                                     (swaps, per type, tiny)
```

## Data

None stored. Two `Vec<usize>` of the list's length while a sort runs.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/sort.rs` | New: `order`, `sort_by`, `sort_by_key`, `sort` |
| `crates/core/src/lib.rs` | `pub mod sort` |
| `crates/core/src/{dashboard,home/users_ops,home/script_install,home/cursor,portal/mod,zones/mod,zones/aggregate,modes/mod,equipments/rules,devices/registry}.rs`, `firmware/src/storage.rs` | Their `sort*` calls through the module |
| `crates/core/src/zones/aggregate.rs` | Two `BTreeMap`s built by insertion |
| `crates/core/src/api/mod.rs` | The error bodies' object built by insertion |
| `crates/core/tests/sort.rs` | The sort's tests |
| `docs/memory-budget.md`, `docs/decisions.md` (D135), `docs/roadmap.html` | Figures, the decision, the inbox row |

## Reused

The footprint analysis's figures and call list; the existing tests of every sorted list.
