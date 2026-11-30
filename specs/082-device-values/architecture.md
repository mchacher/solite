# Architecture: Spec 082

## Overview

```
Devices (registry.rs): flags definitions | values
        │
Saver::tick (saver.rs)
  definitions set (after 2 s, or stop/flush) ──▶ devices.json (ListCursor::saved_devices, unchanged)
                                                   └─ clears values, restarts the 10 min
  values set, 10 min passed (or stop/flush) ───▶ device-values.json (new cursor kind SavedValues)
        │
load_home (storage.rs): devices.json ─▶ Devices::from_list ─▶ apply device-values.json (newer wins)
restore (backup/restore.rs): marker gains `remove device-values.json`
```

## Data

| Name | Type | Where |
| ---- | ---- | ----- |
| `DEVICE_VALUES_FILE` | `"device-values.json"` | `crates/core/src/engine/storage.rs` |
| Values file | `{"version":1,"devices":[{id,status,lastSeen,updatedAt,data:[[key,value,lastUpdated,lastChanged]]}]}`, times epoch ms | `/data`, rewritten whole every 10 min |
| `WritePolicy` | split: `devices_due`, `values_due` | `crates/core/src/devices/persist.rs` |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/engine/storage.rs` | `DEVICE_VALUES_FILE`; `load_home` applies it (tolerant loader, as `load_recipe_state`) |
| `crates/core/src/devices/persist.rs` | `WritePolicy` split; the values' writer (`StoredValuesOut`) and reader (`apply_values`) |
| `crates/core/src/devices/registry.rs` | `apply_values` over the items (newer wins), the flags' rules (a devices write clears values) |
| `crates/core/src/home/cursor.rs` | `Kind::SavedValues` and its chunks |
| `crates/core/src/engine/saver.rs` | the two writes and their order (devices first, values after; values not written when devices was) |
| `crates/core/src/backup/restore.rs` | `EXTRA_REMOVALS` known by the emitter and `parse_marker`; step cap `MAX_FILES + 1` |
| `crates/core/tests/saves.rs`, `persist` tests, `memory_ceiling.rs`, `memory_worst_case.rs`, backup tests | the scenarios of the plan |
| `firmware/src/simulated.rs` | the `saves:` line gains `devices.json <ms> ms, device-values.json <ms> ms` |
| `crates/core/src/devices/registry.rs` (`shift_before_clock`) | a shifted `created_at` sets `definitions` |
| `docs/living-spec/README.md`, `docs/memory-budget.md`, `docs/decisions.md` (D110), `docs/roadmap.html` | delta, figures, decision, row |

## Reused

- `ListCursor` and its chunking (D15), `WritePolicy`, `load_recipe_state`'s tolerant loading, the
  restore marker's `remove` lines, the `.tmp`/rename storage path.
