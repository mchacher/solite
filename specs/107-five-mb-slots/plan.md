# Plan: Spec 107

## Steps

- [x] 1. Living spec and docs (figures, move procedure, D136)
- [x] 2. Table, `SLOT_BYTES`, QEMU's trailer
- [x] 3. `box.sh flash --keep-storage` table check
- [x] 4. Tests
- [x] 5. Validate `--pre-merge`
- [x] 6. Box move after the merge, on the user's go

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core update | Upload declaring 5 MB + 1 | Refused (over `MAX_UPLOAD_BYTES`) |
| core update | 5 MB image, 5 MB adapter | Accepted |
| core update | 4 MB + 1 image, 4 MB adapter (a box on the old table) | 413 `Image too large for the update slot`, nothing written |
| core storage_mount | Trailer of 0x5E0000 with 4 KB sectors | 0xD000; FAT region 0x5D3000 |
| host release_script | Image of 4,718,592 bytes | Signed |
| host release_script | Image of 4,718,593 bytes | Refused, message with 4608 KB |
| host box_session_script | Size lines | "of the 5120 KB ota_0 slot", ceiling KO at 4608 KB |
| host box_script | `--keep-storage`, box table = image table | Flashes, storage not erased |
| host box_script | `--keep-storage`, box table differs | Refused, nothing written |
| host box_script | `--keep-storage`, table unreadable | Refused |
| host box_script | `--keep-storage --table-change-ok`, table differs | Flashes, no table read |
| host release_script | `app.bin` 4,194,304 / 4,194,305 bytes | No warning / warning |
| core storage_mount | Trailer of 0x7E0000 | 0x11000 (old table still mounts) |
| host box_script | Flash without `--keep-storage` | Erases storage at 0xA20000, 0x5E0000 |
| host update_cli | `--update-sign` of an image over 5 MB | Refused |
| QEMU | Data partition made with the computed trailer | Mounts, the run green |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Box move done on the user's go, result in the spec
