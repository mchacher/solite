# Architecture: Spec 107

## Overview

The partition table is the source of truth: `scripts/lib/firmware.sh` (`fw_build_table`) reads
`ota_0`'s offset and size for every script (validate, box, box-session, release, QEMU); the firmware
finds its slots and `storage` by type and label on the chip. Only a few constants and tests carry
today's numbers.

## Data

| Partition | Before | After |
| --- | --- | --- |
| ota_0 | 0x20000, 0x400000 | 0x20000, 0x500000 |
| ota_1 | 0x420000, 0x400000 | 0x520000, 0x500000 |
| storage | 0x820000, 0x7E0000 | 0xA20000, 0x5E0000 |

## Files changed

| File | Change |
| ---- | ------ |
| `firmware/partitions.csv` | R1 |
| `crates/core/src/update/mod.rs` | `SLOT_BYTES` 0x500000 |
| `crates/core/src/storage_mount.rs` (comment), `crates/core/tests/storage_mount.rs` | the new size's figures |
| `crates/core/tests/support/update_fake.rs` and update tests | 5 MB capacity; a 4 MB adapter case |
| `scripts/qemu.sh` | the trailer computed from the size |
| `scripts/box.sh` | R3: read 0x8000, compare, refuse |
| `crates/host/tests/box_script.rs`, `box_session_script.rs`, `release_script.rs`, `update_cli.rs` | fake tables, sizes, boundaries, the refusal test |
| `docs/living-spec/README.md`, `docs/architecture.md`, `docs/memory-budget.md`, `docs/release.md`, `docs/hardware.md`, `docs/decisions.md` (D136) | figures, the move procedure, the decision |

## Reused

`fw_build_table` and `fw_part`; the fake esptool of the box script tests; `storage_mount::trailer_size`.
