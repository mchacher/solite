# Architecture: Spec 086

A design kept for a later build. The files named are those of today's tree; each increment's own
spec confirms them.

## Overview

```
radio report (0x0702 counter, 0x0B04 power, current, voltage, power factor)
   │ measures.rs: scale, then the counter becomes energy_total + energy (Wh since the last)
   ▼
Devices (registry.rs) ──▶ bindings ──▶ equipment.data.changed ──▶ /ws ──▶ interface, Sowel
   │ energy (delta)          power (086f: integrated)
   ▼
energy::Meters (RAM, 8 × 96 bytes)
   accounted counter · open half hour · hour, day, month, year · HP/HC of the open half hour
   │ tariff::classify (086e)                 │ computedData, events (086b)
   │ every 30 minutes, at a stop, before an update's restart (Saver, on the box the saver thread)
   ▼
energy.bin (flash, 68 KB, written in place, one 4 KB sector at a time)
   head A | head B | 7 day sectors (48 half hours × 5 meters) | 8 sectors of daily totals
   ▲ read in 1 KiB chunks, never held (the storage handle of D98, the job thread on the box)
   │
GET /history/:id/energy   GET /energy/status|history|by-usage   (api/history.rs, api/energy.rs)
```

Attached to Sowel, nothing more runs on the box. Sowel's side (its issues, in the spec):

```
/ws: energy_total, power ... ──▶ Sowel: credit (counter − accounted) ──▶ its own InfluxDB
link back after a gap ──▶ GET /history/:id/energy?aggregation=raw ──▶ dated half hours
                          (equipment.data.changed with sourceTimestamp, Sowel's aligned window)
```

## Data

| Name | Type, unit | Where |
| ---- | ---------- | ----- |
| `energy` (device data) | number, Wh since the previous report, 3 decimals; category `energy` | `Devices`, `device-values.json` |
| `energy_total` (device data) | number, kWh, 3 decimals; category `generic`; the baseline of the delta | the same |
| `voltage` (device data) | number, V, 1 decimal (mains) or mV (battery, unchanged); category `voltage` | the same |
| `power_factor` (device data) | number, −1 to 1, 2 decimals; category `generic` | the same |
| `MAX_ENERGY_METERS` | 5 | `crates/core/src/energy/mod.rs` |
| `MAX_DELTA_WH` | 10,000 Wh, Sowel's plugin's | `crates/core/src/radio/measures.rs` |
| `STALE_THRESHOLD_S` | 600 s, Sowel's integrator's | `crates/core/src/energy/integrate.rs` |
| `ENERGY_WRITE_INTERVAL_MS` | 60 min, spec 085's measures | `crates/core/src/engine/saver.rs` |
| `HALF_HOUR_DAYS`, `DAILY_DAYS` | 7 closed days and today; 816 days | `crates/core/src/energy/file.rs` |
| A meter, in RAM (96 bytes) | equipment id (16), kind and flags (4), accounted counter in mWh (`u64`), fraction of a Wh (`f32`), four counters in Wh (`u32`) and their period stamps (8), the open half hour's Wh and HC share (`u32` × 2), two closed half hours not written (`u32` × 2), the integrator's last time and power (8), the last event's time (4), the day the place was taken (`u16`) | `energy::Meters` |
| Head sector (2.5 KB used of 4 KB) | magic, version, sequence, CRC-32; the 5 meters; today's 48 half hours × 5 meters (`u32` Wh); the main meter's 48 HC shares | `energy.bin`, sectors 0 and 1 in turn |
| Day sector | day number, CRC-32, 48 × 8 `u32` Wh, 48 HC shares | sectors 2 to 8, a ring by day number |
| Daily record (40 bytes) | day number (`u16`), 8 `u32` Wh, the main meter's HC Wh (`u32`) | sectors 9 to 16, 102 records each |
| Tariff, in RAM (0.4 KB) | 2 seasons × 4 schedules (a weekday mask, 8 slots of start, end, kind) and two prices | `settings`, from `settings.json` key `energy.tariff` (Sowel's key) |

## Files changed

| File | Change | Increment |
| ---- | ------ | --------- |
| `crates/core/src/radio/measures.rs` | The counter to `energy_total` and the delta `energy`, unrounded; RMSVoltage and PowerFactor read and scaled; the reporting records of R1 | a |
| `crates/core/src/devices/catalog.rs`, `persist.rs` | The data specs; the stored `energy` in kWh converted at load; one `voltage` per device | a |
| `crates/core/src/energy/mod.rs` (new) | `Meters`: tracking, crediting, period changes, the events and `computedData` | b |
| `crates/core/src/energy/file.rs` (new) | The sectors, their checksums, the choice of the head, the reads in chunks | b, c |
| `crates/core/src/engine/storage.rs`, `saver.rs` | `ENERGY_FILE`; the in-place write of the save plan; the half-hourly write, the stop and the flush | b |
| `firmware/src/storage.rs`, `crates/host/src/store.rs` | The pre-allocated write (the host: an ordinary file) | b |
| `crates/core/src/equipments/view.rs`, `api/equipments.rs` | `computedData` in the equipment's answers | b |
| `crates/core/src/api/history.rs`, `history/mod.rs` | The `energy` alias answered from the file, as sums | c |
| `crates/core/src/api/energy.rs` (new), `api/mod.rs` | The three `/energy` routes, streamed in chunks (D15) | d |
| `crates/core/src/energy/usage.rs` (new) | The by-usage arithmetic of `metering-nesting.ts`, the palette, the costs | d |
| `crates/core/src/energy/tariff.rs` (new), `settings/mod.rs`, `api/settings.rs` | Sowel's `classify`, `slotRanges`, `isSummer`; the tariff route and its validation | e |
| `crates/core/src/recipes/script/shim.js`, `runtime.rs` | The tariff snapshot | e |
| `crates/core/src/energy/integrate.rs` (new) | The trapezoid and its stale guard | f |
| `crates/core/src/orders/`, `api/orders.rs` | Sowel's timed action | g |
| `crates/core/src/backup/restore.rs`, the factory reset | The file's fate at a restore and a reset | b |
| `ui/src/components/equipments/` | Sowel's `EnergyDataPanel`, `ElectricalMeteringPanel`, `lib/energy-meter-display.ts`, unchanged | b |
| `ui/src/components/energy/` (new), the menu | The Energy page: Sowel's `PeriodSelector`, `PeriodHeadline`, `UnitToggle`, formats; SVG bars | d |
| `ui/src/components/settings/` | The schedule part of Sowel's `TariffSettings` | e |
| `crates/core/tests/energy.rs`, `energy_file.rs`, `energy_api.rs`, `tariff.rs` (new); `measures.rs`, `sowel_contract.rs`, `memory_worst_case.rs`, `memory_ceiling.rs`, `saves.rs`, `history.rs` | The plan's scenarios | all |
| `scenarios/energy.json` (new), `firmware/src/simulated.rs` | A synthetic plug, main meter and clamp with counters that grow | a |
| `contract/sowel-snapshot.json`, `docs/sowel-subset.md` | The routes, types and data names; the bounds as deviations | a to g |
| `docs/living-spec/README.md`, `docs/memory-budget.md`, `docs/decisions.md`, `docs/roadmap.html`, `docs/design-system.md` | Delta, figures, one decision per increment, the row, the SVG bars | all |

## Reused

- The half-hour bucket and its clock rules (`history/mod.rs`), the read-on-demand storage handle
  and the job thread (D98, D104, D105), the streamed answers (D15), the `Saver` and its `saver`
  thread (D110, D111), spec 085's two cadences, the save plan's pre-allocated write, the home's
  time zone and its daylight-saving rules (D41), the optional equipment fields (`extras.rs`), the
  live hub's batches, Sowel's `Sparkline`.

## Not chosen

- JSON files for the counters and the log: each write would rewrite the file system's tables.
- The log in RAM: 5 meters × 8 days × 48 × 4 bytes = 7.5 KB, more than twice the room under the ceiling.
- NVS (ESP-IDF's key-value store in its own partition): set aside by the save plan.
- A queue of unsent energy events for Sowel: the device's counter makes it useless.
