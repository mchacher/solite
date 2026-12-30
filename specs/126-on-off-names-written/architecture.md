# Architecture: Spec 126

## Overview

The core, the simulator and the interface use Sowel's names (`on_off_state`, `toggle_power`). The
former names are known in one file, `devices/persist.rs`: a stored device that becomes a device in memory
takes the new ones (`From<StoredIn> for DeviceWithDetails`), and a device that is stored the former ones
(`StoredDataList`, `StoredOrderList`). A backup goes through the same write and read.

## Data

No new field, no migration step, and `devices.json` does not change: 0.14 reads it. Only the on/off data
and orders are copied to be written, one at a time.

## The two rules that meet

A relay's order now has the category the thermostat's on/off has.

| Rule | How |
| ---- | --- |
| Alias of a `toggle_power` order on a thermostat | `state` for a relay (reads `on_off_state`, no setpoint; Sowel's `plugRelayAlias`), else `power`, in the core's plan and the form's |
| Room's heating on / off | a `toggle_power` order of a thermostat device bound under `power` |
| Heating tile's buttons | a `toggle_power` order under `power` |
| Reading of a thermostat | `on_off_state` from a thermostat device only, under `state` |
| "All lights" | by type, unchanged: lights only |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/devices/persist.rs` | `FORMER_ON_OFF`, `current_name`, `former_name` |
| `crates/core/src/devices/catalog.rs`, `radio/measures.rs`, `devices/{registry,known}.rs` | the names |
| `crates/core/src/equipments/{rules,propose,light_modules}.rs` | the names; `is_thermostat_device`, `is_plug_relay`, the relay's alias |
| `crates/core/src/orders/zone.rs` | the names; `thermostat_switch` |
| `crates/core/src/{zones/aggregate,history/mod,recipes/native,recipes/script/runtime}.rs` | the names |
| `crates/sim` | the names, the scenario field included |
| `ui/src` | the names; `bindingUtils.ts`, `zone-sensors.ts` for the two rules |
| `scenarios/`, `firmware/fixtures/`, `scripts/box-session.sh` | the names |
