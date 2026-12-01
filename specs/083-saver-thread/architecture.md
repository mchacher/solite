# Architecture: Spec 083

## Overview

```
before:  engine thread: poll radio → lock home (measures, recipes) → pings → orders → saver.tick (≈1 s on a save)
after:   engine thread: poll radio → lock home → pings → orders → LoopSaves::tick (returns the saver's error, writes nothing)
         saver thread (12 KB internal, TWDT): every 200 ms: lock Arc<Mutex<Saver>> → tick(home, now, false)
         stop / last rung / radio ladder: lock the same saver → tick as today
```

## Data

| Name | Type | Where |
| ---- | ---- | ----- |
| `LoopSaves` | trait `feed()`, `tick(home, now) -> Result<(), String>` | `crates/core/src/engine/mod.rs` |
| shared saver | `Arc<Mutex<Saver<FatStorage>>>` | `firmware/src/radio_engine.rs` |
| saver thread's stop flag | `AtomicBool` static | `firmware/src/radio_engine.rs` (or a `saver_thread.rs`) |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/engine/mod.rs` | `LoopSaves`, implemented by `Saver<S>`; `run_metered` takes `&mut dyn LoopSaves`; `run` unchanged |
| `crates/core/src/engine/saver.rs` | `Send` bounds on the gate, feed and sink; the comment at :233 |
| `firmware/src/storage.rs` | the `flash:` line's per-step timing (write, sync, names) |
| `firmware/src/supervisor.rs` | the task watchdog's subscription per task |
| `crates/core/tests/engine_load.rs` or `engine.rs` | a loop driven with a `LoopSaves` that writes nothing: the turns run, its error ends the loop |
| `firmware/src/radio_engine.rs` | the shared saver, the `saver` thread, the engine's `LoopSaves`, the stop/last rung/ladder through the lock |
| `firmware/src/simulated.rs`, `crates/host/src/serve.rs` | pass `&mut saver` as `&mut dyn LoopSaves` (no behaviour change) |
| `docs/living-spec/README.md`, `docs/architecture.md`, `docs/memory-budget.md`, `docs/decisions.md` (D111), `docs/roadmap.html` | delta, internal RAM row, decision, reprioritised rows |

## Reused

- `Saver` unchanged (gate, control, coalesce, feed), `supervisor::subscribe`/`feed` (per calling task),
  the job threads' stack line.
