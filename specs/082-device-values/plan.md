# Plan: Spec 082

## Steps

- [x] 1. Living spec updated (the files, the load, the backup)
- [x] 2. Core: the values' writer and cursor, `WritePolicy` split, the Saver's two writes
- [x] 3. Core: `load_home` applies the values (newer wins, tolerant)
- [x] 4. Core: restore removes the values file
- [x] 5. Adapters: the measuring image's `saves:` line gains each device file's longest write (firmware/src/simulated.rs); the host unchanged
- [x] 6. API, interface: not applicable
- [x] 7. Tests of the plan; sizes in `memory_ceiling.rs` and `memory_worst_case.rs`
- [x] 8. Box: the radio image `--keep-storage`, each save timed by its `flash:` line (the measuring image's run needs the user's full-flash backup: inbox)
- [x] 9. D110, memory-budget, roadmap

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| saver (saves.rs) | Readings only, 10 minutes pass | One write of `device-values.json`, none of `devices.json` |
| saver | Readings only, a stop | `device-values.json` written, `devices.json` not |
| saver | A rename (definition), 2 s pass | `devices.json` written once; no values write at the same turn; the 10 minutes restart |
| saver | Definition and readings unsaved at a stop | `devices.json` only |
| saver | Nothing unsaved at a stop | No write |
| saver | `devices.json` write fails, retried after `RETRY_MS` | Written as a devices write (the definition reaches the file) |
| saver | Values file write fails | Retried as a values write |
| saver | An export streams when the values file is due | Skipped, written after |
| saver | `devices_only` mode with readings unsaved | Both device files written, nothing else |
| registry | Clock jump shifts `created_at` | `definitions` set: `devices.json` written once |
| saver | Saves held, readings change, flush | One write of the values file |
| saver | A clock jump (existing test of `DEVICES_FILE` at a jump) | Its expectations moved to the values file where they concern readings |
| persist | The values file of a home with 2 devices, one without readings | JSON as R1: one device, data without value left out, times in epoch ms |
| persist | Load: values newer than `devices.json` | Readings taken from the values file |
| persist | Load: `devices.json` newer (written after) | Its readings kept |
| persist | Load: a key or a device not found | Skipped, counted in one log line; the rest applied |
| persist | Load: a corrupt file, another version, an empty file | Ignored, logged; boot goes on; `devices.json`'s readings |
| persist | Load: no values file | `devices.json` as today |
| persist | Load: same `lastSeen`, later `updatedAt` (a status changed by silence) | Status and `updatedAt` from the values file |
| persist | Load: times under `CLOCK_SET_AFTER_MS` in the values file | Dropped, `values` flag set |
| cursor | A 5-device values file through the 4-per-chunk path | Valid JSON, round-trips |
| persist | `devices.json` written by this build read by the old reader types | Reads (format unchanged: the existing persist tests pass unchanged) |
| restore | A restore with a values file on the storage | Marker holds `remove device-values.json`; after `apply_pending` the file is gone |
| restore | A full archive (10 files) and the values file present | Marker of 11 steps parsed and applied |
| memory | `memory_ceiling.rs`: sizes of both files, realistic home | Printed; values file about a fifth of `devices.json` |
| memory | `memory_worst_case.rs`: the values file at 64 × 8 at their longest | Counted chunk by chunk; under the ceiling (not raised) |
| Existing behaviour | The saver, persist, backup, restore tests | Pass |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Demo on the box done, written in the spec
