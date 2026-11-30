# Architecture: Spec 080

## Overview

```
engine::run (core) ──records──▶ LoadMeter (4 × AtomicU32, maxima in µs)
                                   │ snapshot()
       ┌───────────────────────────┼─────────────────────────┐
radio image: Link::read       QEMU image: end of        host: end of run
after heap_line every 240 s   scenario, after saves:    (--sim, --serve)
       └──────────── load_line(&snapshot) → "load: longest since boot: ..." ┘
```

The meter lives in the core (no OS dependency: `std::time::Instant` and atomics, as
`recipes/script/runtime.rs` already uses). Each image owns one meter: the firmware a `static`
(`LoadMeter::new()` is `const`), read by the heap printer in `Link::read`; the host a local one
passed to `engine::run_metered`.

## Data

| Name | Type | Unit | Where |
| ---- | ---- | ---- | ----- |
| `LoadMeter { lock_wait, lock_held, away, save }` | `AtomicU32` each (no 64-bit atomics on the ESP32) | µs, maximum since made, saturating at 71 min | RAM, 16 bytes, fixed |
| `LoadSnapshot` | four `u64` | µs | a copy for printing |

Nothing is stored, nothing grows.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/engine/load.rs` | New: `LoadMeter` (`const fn new`, `record_*`, `snapshot`), `LoadSnapshot`, `load_line`, unit tests of the format |
| `crates/core/src/engine/mod.rs` | `pub mod load`; `run_metered(..., load: &LoadMeter)` times the lock wait and hold of the main block, the stretch away from the radio, `saver.tick`; `run` unchanged in signature, calls it with a meter of its own (`script_phase.rs`, `tests/engine.rs` untouched) |
| `firmware/src/radio_engine.rs` | `static LOAD: LoadMeter`; `engine::run_metered` at :477; `load_line` logged after `heap_line` in `Link::read` |
| `firmware/src/simulated.rs` | `engine::run_metered` at :296 with a meter; its `load:` line at the end of the scenario |
| `crates/host/src/serve.rs:792` (the host's only caller) | `run_metered`; `log::info!` of the `load:` line after it returns, `Ok` or `Err` |
| `crates/core/tests/engine_load.rs` | New: the meter driven through `engine::run_metered` with the simulated radio |
| `crates/core/tests/lock_time.rs` | The 16-instance burst (ignored measure); the "6" comment corrected |
| `crates/core/tests/realistic/` | The helper that installs copies of `motion-light` under other ids, moved from `memory_worst_case.rs` and shared |
| `crates/core/tests/memory_worst_case.rs` | Uses the shared helper (no change of behaviour) |
| `crates/core/Cargo.toml` | `engine_load` registered if the crate lists its tests with required features |
| `docs/living-spec/README.md` | The `load:` line (delta) |
| `docs/memory-budget.md` | The figures (R5) |
| `docs/decisions.md` | D108 (the next free number): the load meter (a line of its own, maxima since boot, away from the radio) |

## Reused

- `lock_time.rs`'s `with_instances`, `time_turns`, `report`; `memory_worst_case.rs`'s way of making
  seven copies of `motion-light` under other ids.
- The `heap:` printing site in `Link::read` (`firmware/src/radio_engine.rs:157-165`).
- The QEMU end lines in `firmware/src/simulated.rs:310-325`.
