# Architecture: Spec 089

## Overview

```
saver thread ──write(name, chunks)──▶ FatStorage ──slotted name?──▶ SlotFiles (static, Mutex)
                                          │ no                          │ Slots<FatMedium> (core logic)
                                          ▼                             ▼
                                  today's .tmp/.new save        state.slots, kept open:
                                                                seek + write whole sectors, no sync
```

The core owns the format and every decision (`engine/slots.rs`): header, CRC, which slot is
current, where the next save goes, the order of the writes, the old-file rule. The firmware gives it
a medium (a `std::fs::File` kept open on `/data/state.slots`) and routes the two slotted names to
it. The Mac host is unchanged.

## Data

`state.slots`, 528 KiB = 132 sectors of 4096 bytes:

| Offset | Content |
| --- | --- |
| 0 | region 0 (`device-values.json`), slot A, 33 sectors |
| 132 KiB | region 0, slot B |
| 264 KiB | region 1 (`recipe-state.json`), slot A |
| 396 KiB | region 1, slot B |

Slot = sector 0: header (64 bytes) + payload bytes 0..4032; sectors 1..32: the rest of the payload.

Header (little-endian): `magic [u8;4] = "SLT1"`, `version u16 = 1`, `region u16`, `sequence u32`,
`length u32`, `payload_crc u32`, `header_crc u32` (CRC-32 of the 20 bytes before it), zeros to 64.

`probe.slots`: one region of 2 slots of 3 sectors (24 KiB), payload 8 KB.

## Files changed

| File | Change |
| --- | --- |
| `crates/core/src/engine/slots.rs` (new) | `SLOT_SECTOR`, `Region`, `STATE_REGIONS`, `PROBE_REGIONS`, `SlotMedium`, `Slots<M>` (`load`, `save`, `invalidate`, `describe`), header encode/decode, `file_bytes(regions)`, `OldFiles` and the R2 functions |
| `crates/core/src/engine/mod.rs` | `pub mod slots;` and re-exports |
| `crates/core/Cargo.toml` | `crc32fast` (already in the lock file, through `flate2`/`miniz`) |
| `crates/core/tests/power_cut_slots.rs` (new) | the test plan's core scenarios, an in-memory medium that can cut a write |
| `firmware/src/slot_files.rs` (new) | `FatMedium` (File: seek + write_all / read_exact), the `static` kept handle, open-or-make (R3.3), the fallback flag, the per-name routing helpers used by `FatStorage`, the probe thread (R4) |
| `firmware/src/storage.rs` | `FatStorage` routes slotted names (R3.1); `max_files: 6`; the IMMEDIATE_FSYNC `compile_error!` |
| `firmware/src/backup_files.rs` | `remove` of a slotted name through R2.3 |
| `firmware/src/console.rs` | `saves probe` |
| `firmware/src/main.rs` | the start's `probe:` lines (R4.2); `power-cut-probe` start (R4.3) |
| `firmware/Cargo.toml` | feature `power-cut-probe` |
| `scripts/qemu.sh` | `--power-cut <n>` (R5) |
| docs | living spec, `architecture.md`, `decisions.md` (D116), `commands.md`, `memory-budget.md`, roadmap |

## Reused

- `flash_allowed`, `counted`, `flash_line`, `SaveSteps` of `firmware/src/storage.rs`.
- `qemu.sh --storage good`'s prefilled partition (spec 087) and its kill-on-exit handling.
- The console's `saves hold` / `saves flush` dispatch (`firmware/src/console.rs`).
- `job_thread::run` for a thread with an internal-RAM stack (the probe's flash writes, D59).
