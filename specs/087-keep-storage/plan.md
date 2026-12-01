# Plan: Spec 087

## Steps

- [x] 1. Living spec updated
- [x] 2. Core: `storage_mount` (trait, decision, lines)
- [x] 3. Firmware: the access, `mount_storage` on a kept partition
- [x] 4. box.sh and qemu.sh: the failure line; qemu.sh's blank and damaged partitions
- [x] 5. Tests
- [x] 6. D114, commands.md, roadmap
- [x] 7. Demo in QEMU (blank, good, damaged)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| storage_mount | Mount succeeds at once | Mounted, no raw read, no format |
| storage_mount | Mount fails once, then succeeds | Mounted, a warning, no format |
| storage_mount | Mount fails 3 times, partition all 0xFF | Formatted ("blank partition") |
| storage_mount | Mount fails 3 times, a byte at offset 0x2000 | Kept, offset 0x2000, never formatted |
| storage_mount | Data region 0xFF, trailer written (first attempt or cut first format) | Formatted |
| storage_mount | Data region not blank, trailer blank | Kept |
| storage_mount | Trailer size for 0x7E0000 / 4 KB | 0x11000 (data region [0, 0x7CF000)) |
| storage_mount | Raw read fails on a later chunk | Kept |
| storage_mount | The raw read fails | Kept (unknown is not blank), the error in the reason |
| storage_mount | Format of a blank partition fails | Error, as today |
| storage_mount | The lines | Exact texts of R2, `--out` included |
| box_script | `box.sh log --from-file` on a kept log | Fails, prints the way out |
| qemu (demo) | --storage blank / good / damaged / wl-damaged | formatted / mounted / kept / mounted (files kept); try_mount unmounts on failure (retries work) |
| Existing | qemu.sh's prefilled partition, box.sh log | Unchanged |

## Validation

- [x] Validate command green
- [x] Agent review done
- [x] Demo in QEMU
