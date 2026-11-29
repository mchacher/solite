# Architecture: Spec 076

## Overview

```
qemu.sh ── SEED names (simulated.rs) ─► firmware/fixtures/*.json ─► wl_fatfsgen.py ─► storage.bin
        └─ merge_bin: bootloader, table, app, storage.bin at `storage`'s offset ─► QEMU
firmware: mount (no format) ─► seed() finds devices.json ─► engine ─► script phase (one replay of 4+4)
```

## Files

| File | Change |
| --- | --- |
| `scripts/qemu.sh` | The data partition made on the host for the sim image; merged into the flash image; fails on a format or a seed line; header and time-allowed comments |
| `firmware/src/script_phase.rs` | Step 4: four `motion-light` instances and the 32 KB script's four in one replay; `motion-light`'s deleted before the eight scripts |
| `scripts/lib/firmware.sh` | `fw_check_script_phase`: the four instances' peak at most the script memory limit |
| `docs/architecture.md`, `docs/decisions.md` (D103) | What QEMU runs and why |

## Reused

- `fw_part`, `fw_bytes`, `fw_find_idf` of `scripts/lib/firmware.sh` (the offset and size of a
  partition in the built table, ESP-IDF's Python).
- `seed()` of `simulated.rs`: it already skips a partition that holds `devices.json`.
- The owner counters of D88: each recipe's share apart.
