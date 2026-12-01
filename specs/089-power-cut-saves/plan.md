# Plan: Spec 089

## Steps

- [x] 1. Living spec updated
- [x] 2. Core: `engine/slots.rs` and its tests
- [x] 3. Firmware: `slot_files.rs`, `FatStorage` routing, `max_files`, backup's remove
- [x] 4. Firmware: the probe (console line, start lines, feature)
- [x] 5. `qemu.sh --power-cut <n>`
- [x] 6. D116, architecture, commands, memory budget, roadmap; "No longer true" searched
- [x] 7. QEMU: the sim run and `--power-cut 10`
- [ ] 8. Box session (the user): AC5

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| slots | Save then load (small payload, 1 sector) | same bytes |
| slots | Save then load (payload of several sectors) | same bytes |
| slots | Three saves | slots A, B, A; sequences 1, 2, 3; load gives the last |
| slots | Empty medium (all zero) / all 0xFF | no content |
| slots | Writes order | payload sectors after the first, then the first sector last |
| slots | Written range | a 7 KB payload writes exactly 2 sectors |
| slots | Cut before each sector write of a save (k = 0..n) | load gives the previous payload |
| slots | Cut with the sector left blank (0xFF) at each write | previous payload |
| slots | Cut with the sector half written at each write | previous payload |
| slots | Cut during the very first save | no content (none existed) |
| slots | Save after a cut | goes to the torn slot, not over the current one |
| slots | Payload CRC wrong | that slot invalid, the other current |
| slots | Header CRC wrong | invalid |
| slots | Header of another region, other magic, other version, length over cap | invalid |
| slots | Payload over the cap (bound) | refused with the line of R1.6, nothing written, previous stays; at the cap exactly: saved |
| slots | Invalidate | an empty save (one sector, next sequence): no content; a save after it works |
| slots | Cut during an invalidation | the previous content stays (it is a save) |
| slots | Shorter payload than the slot's previous one | the short payload back (stale tail ignored) |
| slots | A medium write fails | error; RAM state unknown; the next save goes to the torn slot, never over the current |
| slots | Payload at the cap exactly (128 KiB) | saved in 33 sectors, read back |
| slots | Sequence at `u32::MAX` | save refused, current unchanged |
| slots | Old `.new` present, no old file | the `.new`'s text (recovered as today) |
| slots | Old file removal fails after a save | logged; retried (removed) at the next save |
| slots | Two regions | a save of one leaves the other's content |
| slots | State kept in RAM | the second save reads no header (medium read count) |
| slots | Streamed save (R1.8) | same as a slice save; over the cap or a chunk error mid-stream leaves the previous content, the next save works |
| slots | Load CRC (R1.8) | a payload changed after its state is cached: not returned |
| slots | File size | `state.slots` is 528 KiB, the probe's 24 KiB |
| slots | Old file present, slots valid | old file's text (R2.1) |
| slots | Old file absent, slots valid | the slot's payload |
| slots | Save with old file present | slot written, then the old file removed (R2.2) |
| slots | Remove | region invalidated and old file removed (R2.3) |
| slots | Probe region | 2 slots of 3 sectors, 8 KB payload round trip |
| slots | `describe` lines | `seq <n> in slot A, the other invalid` / `empty` (R3.6) |
| firmware | (no tests, D: logic in the core) | checked by QEMU and the box |
| qemu (demo) | sim image | passes as before, internal RAM minimum ≥ 64 KB |
| qemu (demo) | `--power-cut 10` | all intact |
| firmware build | `CONFIG_FATFS_IMMEDIATE_FSYNC` set | compile error |
| release.sh | an image with `probe: started at boot` | refused |
| Existing | device_values, recipe_state_kept, full_backup, users tests | unchanged (the Mac's plain files) |

## Validation

- [x] Validate command green (`--pre-merge`)
- [ ] Agent review done (Opus, firmware and power-cut risks)
- [x] QEMU sim and power-cut runs
- [ ] Box session (AC5), the user present
