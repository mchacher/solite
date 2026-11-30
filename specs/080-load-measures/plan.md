# Plan: Spec 080

## Steps

- [x] 1. Living spec updated (the `load:` line)
- [x] 2. Core: `engine/load.rs` (meter, snapshot, line) and its unit tests
- [x] 3. Core: `engine::run_metered` records the four figures; `run` calls it with its own meter
- [x] 4. Adapters: firmware radio image (static meter, `run_metered`, line after `heap:`), QEMU
      image (line at the end of the scenario), host (`serve.rs:792`, line when the run ends)
- [x] 5. API: not applicable (out of scope)
- [x] 6. Interface: not applicable (out of scope)
- [x] 7. Tests: `engine_load.rs`, the 16-instance burst in `lock_time.rs`
- [x] 8. Mac figures: `lock_time` (release, ignored tests); QEMU figure: `sh scripts/qemu.sh`
- [x] 9. Box pass: flash `--image radio --keep-storage` (update key), 8 minutes, one flow under
      `box.sh saves --budget`, lines read
- [x] 10. docs/memory-budget.md, D108, roadmap row K2

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `engine/load.rs` | A new meter's line | `load: longest since boot: lock wait 0.0 ms, lock held 0.0 ms, away from the radio 0.0 ms, save 0.0 ms` |
| `engine/load.rs` | Values recorded: 49 µs, 50 µs, 1,896 µs, 3,770,400 µs | `0.0`, `0.1`, `1.9`, `3770.4` ms (`(µs + 50) / 100` tenths, integers) |
| `engine_load.rs` | The first turn of a `run_metered` call | No `away` figure recorded before the second poll |
| `engine/load.rs` | Several records of one figure, smaller after larger | The maximum kept, the smaller ignored |
| `engine/load.rs` | `Duration::MAX` recorded; a `u64::MAX` snapshot printed | Saturates at `u32::MAX` µs (4294967.3 ms); the line's arithmetic does not overflow, no panic |
| `engine/load.rs` | Snapshot from another thread while the engine records | Each figure one of the recorded values (atomics); no lock |
| `engine_load.rs` (through `engine::run_metered`, simulated radio) | A scenario with measures, run to its stop | `lock held` > 0 and `away from the radio` > 0; `lock wait` and `save` ≥ 0 (no panic, no hang) |
| `engine_load.rs` | A save that takes long (a `Storage` whose write sleeps 20 ms; the save forced by a dirty home and the saver's delay passed on the fake clock; at least one more turn after it, the stop asked from a later turn) | The `save` figure ≥ 20 ms and the `away` figure ≥ the `save` figure |
| `engine_load.rs` | Another thread holds the home lock 20 ms, started after the engine's first turn (signalled from the sink or the storage, not a sleep), while the engine runs | The `lock wait` figure ≥ 15 ms (timer slack) |
| `engine_load.rs` | The run ends on a radio error | The figures recorded before the error stay readable |
| `lock_time.rs` (ignored measure) | 16 instances (8 script recipes × 2) on one zone, motion reports | Mean and longest hold printed; all 16 instances created (status 201 each) |
| Existing behaviour | `heap:` line unchanged (`crates/core/tests/memory.rs`, `box_script.rs`, `box_session_script.rs`) | Their tests pass unchanged |
| Existing behaviour | The engine's other tests (`tests/engine.rs`, sim, pairing, saver) and `script_phase` through the unchanged `run` | Pass, unedited |
| Existing behaviour | `memory_worst_case.rs` with the shared copy helper | Same figure, passes |

## Validation

- [ ] Validate command green (`sh scripts/validate.sh --pre-merge`)
- [ ] Agent review done, blocking findings fixed
- [x] Demo (box pass) done, written in the spec
