# Architecture: Spec 096

## Overview

```
radio report (0x0702 counter)
   │ measures.rs → Devices::measures_with (spec 090): energy_total (kWh) + energy (Wh delta)
   ▼
Home::measures callback ── data.key == "energy_total" ──▶ energy::Meters::credit(device, kWh, now, zone)
   │                                                        counter − accounted (MAX_DELTA_WH), periods
   │                                                        hour / day / month / year (+ unsaved flag)
Home::tick(now) ──▶ Meters::tick: close ended periods, clock-set credit, minute's pending events,
   │                 the hour's events for every meter
equipment ops (create/update/delete/bind/unbind), a device deleted, a device's first
   energy_total ──▶ Meters::reconcile(equipments, devices) (a place taken: content due at once)
   ▼
api/equipments.rs ── details() + computedData (4 ComputedDataEntry) ──▶ GET /equipments, /:id
live hub ── equipment.data.changed (previous: null) ──▶ /ws ──▶ useEquipments → EnergyDataPanel
   │
Saver::write_due ── every 30 min when unsaved, stop, flush ──▶ Storage::write("energy.json", chunks)
   ├─ Mac host: plain file energy.json
   └─ box: FatStorage → slot_files (ENERGY: Kept) → energy.slots, region "energy.json",
           Slots<FatMedium>::save_from (spec 089: sectors, header + CRC last, no sync, no rename)
start: load equipments, devices → engine::apply_energy_file(storage, &mut meters, ...) → reconcile
```

## Data

| Name | Type, unit | Where |
| ---- | ---------- | ----- |
| `MAX_ENERGY_METERS` | 5 | `crates/core/src/energy/mod.rs` |
| `ENERGY_FILE` | `"energy.json"` | `crates/core/src/engine/storage.rs`, beside `DEVICE_VALUES_FILE` |
| `MAX_ENERGY_FILE_BYTES` | 8,128 (2 sectors − the 64-byte header) | `crates/core/src/energy/mod.rs` |
| `ENERGY_WRITE_INTERVAL_MS` | 30 × 60 × 1000 | `crates/core/src/engine/saver.rs` |
| `ENERGY_EVENT_GAP_MS` | 60,000 | `crates/core/src/energy/mod.rs` |
| `ENERGY_SLOTS_FILE`, `ENERGY_REGIONS` | `"energy.slots"`, one `Region { name: ENERGY_FILE, max_payload: 8128 }`: 2 slots of 2 sectors, 16 KiB | `crates/core/src/engine/slots.rs` |
| `Meter` (RAM, about 120 bytes) | `equipment: Id`, `device: Id`, `accounted_wh: Option<u64>`, `hour: Option<u64>` (UTC ms of the local hour's start) + `hour_wh: u64`, `day: Option<LocalDate>` + `day_wh`, `month: Option<(i32, u8)>` + `month_wh`, `year: Option<i32>` + `year_wh`, `emitted_at: u64`, `pending: bool` | `energy::Meters`, a `Vec<Meter>` of capacity `MAX_ENERGY_METERS` (bound written beside it) |
| `Meters` flags | `unsaved: bool`, `last_hour: Option<u64>` (the hour of the last tick, for the hour's events), `clock_was_set: bool` | `energy::Meters` |
| `energy.json` | R4.1's JSON, about 330 bytes a meter, under 2 KB for 5 | Mac: plain file; box: `energy.slots` |

The `max_files` of the box's data partition goes from 6 to 7 (`firmware/src/storage.rs:85`): the kept
`state.slots`, the kept `energy.slots`, the probe's `probe.slots` while it runs, a save's `.tmp`, an
API read, a backup's staging and its source.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/energy/mod.rs` (new) | `Meters`, `Meter`, the bounds; `reconcile` (R1: qualify = binding alias and category `energy`, its device has `energy_total`; places; the main meter's precedence; the log lines), `credit` (R2.2: Wh from kWh, the cap from `devices/registry.rs`, made `pub(crate)`), `periods_at(now, zone)` and the rollover (R2.4, R2.5), `tick` (R2.6 clock-set credit, R3.2 pending and hourly events), `computed(equipment, now)` → `Vec<ComputedDataEntry>`, the JSON file `to_json` / `from_json` (R4.1, R4.4), `clear` (R5.1) |
| `crates/core/src/energy/periods.rs` (new, if `mod.rs` grows past ~400 lines) | Local hour start, date, month, year from `TimeZone::offset_at` and `crate::devices::civil_from_days` |
| `crates/core/src/lib.rs` | `pub mod energy;` |
| `crates/core/src/devices/` | `civil_from_days`, `days_from_civil` (already shared with `settings/tz.rs`) reused, no change |
| `crates/core/src/devices/registry.rs:30` | `MAX_DELTA_WH` `pub(crate)` (one constant for both credits) |
| `crates/core/src/home/mod.rs` | `Home.energy: Meters`; in `measures` the callback credits on `energy_total` (after the existing work, with the home's zone and `now ≥ CLOCK_SET_AFTER_MS`); `tick` calls `energy.tick(now, zone, &devices, &live)`; the factory reset clears it |
| `crates/core/src/home/equipment_ops.rs` | `energy.reconcile(...)` after each change of the equipments (create, update, delete, bindings); and after a device is deleted (its ops), and from the `measures` callback when a device's first `energy_total` is added |
| `crates/core/src/home/users_ops.rs` | the factory reset removes `ENERGY_FILE` beside `DEVICE_VALUES_FILE` (`remove_device_values_file` and its caller) |
| `crates/core/src/home/cursor.rs` or `energy/mod.rs` | `take_energy_cursor` (one chunk), `energy_unsaved`, `mark_energy_unsaved` |
| `crates/core/src/engine/storage.rs` | `ENERGY_FILE`; `apply_energy_file(storage, ...)`: never an error, R4.4 |
| `crates/core/src/engine/load.rs` | calls `apply_energy_file` after the devices, values and equipments, then `reconcile` |
| `crates/core/src/engine/saver.rs` | `energy_at`, `ENERGY_WRITE_INTERVAL_MS`; in `write_due` after the recipes' state, as it (own interval, forced on stop or flush, restart of the interval at the gate's opening); a failure marks it unsaved and waits for the next interval |
| `crates/core/src/engine/slots.rs` | `ENERGY_SLOTS_FILE`, `ENERGY_REGIONS` |
| `crates/core/src/equipments/view.rs` | `Details` gains `computed_data: Option<Vec<ComputedDataEntry>>` (`skip_serializing_if` none or empty), `ComputedDataEntry` (`alias`, `value`, `unit`, `category`, `last_updated`, camelCase) |
| `crates/core/src/api/equipments.rs` | the list and the one-equipment answers pass the meter's entries (lines 31, 99 and the list) |
| `crates/core/src/live/events.rs` | nothing: `EquipmentDataChanged` with `previous: Some(Value::Null)` serialises `null` |
| `firmware/src/slot_files.rs` | a third `static ENERGY: Kept = Kept::new(ENERGY_SLOTS_FILE, &ENERGY_REGIONS, true)`; `is_slotted`, `read`, `write`, `remove` dispatch a name to the `Kept` whose regions hold it |
| `firmware/src/storage.rs` | `max_files: 7` and its comment |
| `crates/host/` | nothing (a plain file through the existing store) |
| `crates/sim/` , `scenarios/energy-meter.json`, `scenarios/energy-meter-restart.json` (new) | the demo's plug: a counter report every 5 simulated minutes for 2 hours (and the restart file's higher first report); no new scenario field |
| `ui/src/components/equipments/EnergyDataPanel.tsx` (new) | Sowel's, unchanged (header: the Sowel commit) |
| `ui/src/components/equipments/ElectricalMeteringPanel.tsx` (new) | Sowel's, unchanged |
| `ui/src/lib/metering.ts` (new) | Sowel's `isSubmeterEquipment` and its constants (subset, header naming what is cut) |
| `ui/src/lib/energy-meter-display.ts` | the pickers (`pickVoltageV`, `pickCurrentA`, `pickPowerFactor`) and `formatWatts` ported back; header updated |
| `ui/src/components/equipments/EquipmentDetailPage.tsx` | Sowel's Energy card (R6.1) after the appliance panel; header comment |
| `ui/src/i18n/messages.ts` | `equipments.energy`, `energy.cumuls`, `energy.cumulsProduction`, `energy.cumul.{hour,day,month,year}`, `energy.powerFactor`, `reading.outdated`, `reading.ago` when missing, Sowel's words |
| `ui/src/types.ts` | `ComputedDataEntry` checked against Sowel's (already there) |
| `crates/core/tests/energy_counters.rs` (new) | the core rows of the test plan |
| `crates/core/tests/{saves,api,sowel_contract,memory_worst_case,memory_ceiling,power_cut_slots}.rs` | the rows named in the test plan; `INTERFACES` gains `ComputedDataEntry`, the snapshot regenerated from Sowel |
| `contract/sowel-snapshot.json` | `ComputedDataEntry` |
| `ui/src/components/equipments/EquipmentDetailPage.test.tsx`, `EnergyDataPanel.test.tsx`, `ui/src/lib/metering.test.ts` | the UI rows |
| `docs/living-spec/README.md`, `docs/sowel-subset.md`, `docs/memory-budget.md`, `docs/architecture.md`, `docs/decisions.md` (D121), `docs/specs-index.md` | the delta |

## Reused

- Spec 089's slots whole: `Slots::save_from`, the header and CRCs, `Kept` (its open-or-make, the
  kept handle, the pending removals, the announce line), `read_slotted`, `save_slotted_from`,
  `remove_slotted` and their old-file rule, `flash_line`. The only new thing on the firmware is a
  third `Kept` and the dispatch by name.
- The saver's pattern for `recipe-state.json` (own interval, forced on stop and flush, the gate,
  one cursor taken under the lock, `write_mark` against a backup in progress).
- `apply_device_values`'s pattern for a file that never fails the start.
- Spec 090's rules of the delta and `MAX_DELTA_WH`.
- `CLOCK_SET_AFTER_MS` and `observe_wall` (the clock's wait), `Settings::time_zone` and
  `TimeZone::offset_at` (D41), `STATUS_CHECK_MS`'s tick.
- The live hub's `emit` (built only when a client listens), `EquipmentDataChanged`.
- On the interface: `useEquipments`' merge of a computed alias (already there), `power-reading.ts`,
  `format.ts` (`formatEnergyParts`, `unitDecimals`), `format-relative.ts`, `EquipmentStatusBadge`.

## Not chosen

- 086's binary `energy.bin` with its own sector format: 089's slots give the same guarantee
  (spec, "Decided in autonomy" 1).
- A third region of `state.slots`: changes its size, which remakes it (readings and recipe memory
  lost at the update and at a rollback) (item 2).
- Summing the `energy` deltas: not exact after a power cut (the readings file is an hour old) (item 3).
- Sowel's 5-second debounce for the events (item 7).
- Writing at every credit, or every hour: 30 minutes is the user's figure.
