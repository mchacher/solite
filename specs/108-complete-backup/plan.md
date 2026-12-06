# Plan: Spec 108

## Steps

- [x] 1. Living spec and docs (D137)
- [x] 2. Core: list, bounds, script names, flags, marker
- [x] 3. Adapters: host, box (energy slots, link file, scripts)
- [x] 4. API flag; interface checkbox
- [x] 5. Tests
- [x] 6. Validate; box pass

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core full_backup | Full box (2 scripts, energy, 2 accounts, link) → empty box, wifi+accounts | Byte-identical files |
| core full_backup | Same without `accounts` | Empty box keeps its account; answer `accounts: false` |
| core full_backup | Same without `wifi` | Box keeps its link and Wi-Fi |
| core full_backup | Target box has a third script | Kept |
| core full_backup | Archive without new entries (older) | Restores as today: scripts, energy, accounts untouched |
| core full_backup | No energy in archive | Today's keep/drop rule |
| core full_backup | Accounts encrypted in the archive, scripts and energy plain | As flagged |
| core full_backup | Script name breaking the id rule; a ninth script; a repeated script; a script flagged encrypted | 400, nothing staged |
| core full_backup | Eight scripts at their bound | Accepted within 2 MiB |
| core full_backup | Marker naming a script and the new files | Parsed; one naming another path discarded |
| core full_backup | Older archive restored onto a box with energy, link, accounts, scripts | All four kept |
| core full_backup | Script with a 32-character id | Accepted |
| core full_backup | 22 entries and the longest manifest | Accepted; 23 refused |
| core full_backup | `energy.json` 9 KB, `users.json` 5 KB, `link.json` 300 B, `link` "usb" | 400, nothing staged |
| core full_backup | `accounts=true`, archive with no account / only one of the two files | 400, nothing staged |
| core full_backup | Refused ninth script | No staged file left |
| core full_backup | `apply_pending` stopped after the first script, run again | All promoted |
| core full_backup | Accounts restored | New login works, old session refused after restart |
| core full_backup_api | `?accounts=true` parsed; another value | Passed / ignored as `wifi` is |
| host full_backup | Export → restore into another folder after restart | Same files, scripts included |
| ui BackupPage | Accounts checkbox ticked | Request has `accounts=true`, confirmation line shown |
| box | Export, restore own backup with both flags | Recipes running, counters and login unchanged |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Box pass done, result in the spec
