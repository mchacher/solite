# Architecture: Spec 087

## Overview

```
mount() ─ok─▶ Mounted
   │fail ×3 (200 ms apart)
   ▼
raw read of `storage` (4 KB chunks, stop at the first byte ≠ 0xFF)
   ├─ all 0xFF ─▶ format ─▶ Mounted { formatted: "blank partition" }
   └─ data at <offset> ─▶ Kept { reason, offset } ─▶ main: two lines, sleeps, starts nothing
```

## Data

No stored data. A core type for the outcome; a trait for the two hardware calls.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/storage_mount.rs` (new) | `trait PartitionAccess { mount(format: bool), read(offset, buf), size() }`, `decide(access, sleep) -> MountOutcome { Mounted, Formatted(reason), Kept { reason, offset } }`, the log lines |
| `crates/core/tests/storage_mount.rs` (new) | the plan's scenarios with a fake access |
| `firmware/src/storage.rs` | the access on ESP-IDF: `try_mount` (with `wl_unmount` on failure), `esp_partition_find_first` + `esp_partition_read`; `mount` uses `decide` |
| `firmware/src/main.rs` | `mount_storage` on `Kept`: the lines, a 60 s loop, nothing started |
| `scripts/box.sh`, `scripts/qemu.sh`, `crates/host/tests/box_script.rs` | box.sh log fails on `storage: cannot mount` (before the missing-line check); qemu.sh `--storage blank\|good\|damaged\|wl-damaged`; not in validate |
| `docs/living-spec/README.md`, `docs/commands.md`, `docs/decisions.md` (D114) | delta, recovery, decision |

## Reused

`firmware/src/storage.rs` `try_mount`; qemu.sh's prefilled partition (`wl_fatfsgen.py`, `merge_bin`); the boot lines pattern of `solite_core::network` (`loaded_line`...).
