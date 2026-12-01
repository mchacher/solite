# Architecture: Spec 085

## Overview

```
measure (number) / lastSeen ──▶ registry.measures ──┐
state (not number) / status ──▶ registry.states  ───┼─▶ WritePolicy: states && 10 min, or measures && 60 min ─▶ device-values.json
recipe log / state ───────────▶ recipes dirty ──────┴─▶ every 60 min if changed ─▶ recipe-state.json
```

## Data

Two flags instead of one in `Devices`; two interval constants; no stored format change.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/devices/registry.rs` | `values` → `states` + `measures`, set by kind |
| `crates/core/src/devices/persist.rs` | `STATE_WRITE_INTERVAL_MS`, `MEASURE_WRITE_INTERVAL_MS`, the due rule |
| `crates/core/src/engine/saver.rs` | the readings' due rule; `RECIPE_STATE_INTERVAL_MS` 60 min |
| `crates/core/tests/saves.rs`, `devices.rs` | the plan's scenarios; existing interval tests moved |
| `crates/core/src/devices/mod.rs`, `tests/device_values.rs`, `engine_load.rs`, `orders.rs`, `crates/host/src/store.rs`, `firmware/src/simulated.rs` | the renamed constant and marking functions |
| `docs/living-spec/README.md`, `docs/decisions.md` (D113), `docs/roadmap.html`, `inputs/note-sauvegardes.md`, `inputs/README.md` | delta, decision, the plan's row and note |
