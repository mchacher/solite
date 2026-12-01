# Plan: Spec 083

## Steps

- [x] 1. Living spec updated
- [x] 2. Core: `LoopSaves`, `run_metered` takes it, `Saver` implements it
- [x] 3. Firmware: the shared saver, the `saver` thread, the engine's `LoopSaves`, the rare paths through the lock
- [x] 4. Host and QEMU image: pass the saver as `LoopSaves` (no change of behaviour)
- [x] 5. API, interface: not applicable
- [x] 6. Tests
- [x] 7. Box: one pass, a definition change and the 10-minute writes, `flash:` and `load:` lines read
- [x] 8. D111, memory-budget, roadmap

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| engine (core) | `run_metered` with a `LoopSaves` that writes nothing, a scenario with measures | The turns run, the measures are applied, nothing is written by the loop |
| engine (core) | A `LoopSaves` whose tick takes 1 s (another thread's save stands in) is not the loop's: a `LoopSaves` that writes nothing while a second thread ticks a slow `Saver` | `away from the radio` stays far under the slow save's time |
| saver (core) | A failing `Storage` ticked from the thread | Retried at the retry time, the loop unaffected |
| saver (core) | Unsaved change, the thread's stop flag set mid-file, then the forced tick | The forced tick writes what is left |
| engine (core) | `run` (the saver in the loop, as host and QEMU) | The existing engine and saver tests pass unchanged |
| engine (core) | `feed()` is called once per turn | Counted by the test's `LoopSaves` |
| saver (core) | `Saver` behind a `Mutex` ticked from another thread while the engine runs | Files written at the same moments as in the loop (the saver tests' scenarios through a second thread) |
| saver (core) | `Saver` is `Send` (a compile-time check) | Compiles |
| Existing behaviour | saves.rs, engine.rs, engine_load.rs, sim | Pass |

The firmware's thread has no Mac test (the firmware has none): it is proved on the box (step 7).

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Demo on the box done, written in the spec
