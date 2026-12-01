# Plan: Spec 084

## Steps

- [x] 1. Living spec updated
- [x] 2. Core: rules and aliases of the three types
- [x] 3. Core: water valve counts
- [x] 4. Recipe: `presence-heater.js` and its tests
- [x] 5. Interface: types, labels, icons, controls, the pill, the binding mirror
- [x] 6. Contract: subset table, snapshot, D112
- [x] 7. Demo: Mac (host and interface), box (one relay bound once)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| rules | A metered relay bound as `water_heater` | Bindings `state`, `power`, `energy`; temperature as `water_temperature` |
| rules | A relay with `R1` bound as `heater` | Order aliased `state` |
| rules | A valve bound as `water_valve` with `irrigation_duration`, `current_device_status`, `valve_toggle` | Aliases `duration`, `status`, `state` |
| rules | A temperature sensor's `temperature` offered to a `water_valve` | Not relevant: the valve's relevant data stay `light_state`, `battery`, `generic` |
| rules | `water_heater` order `R1` (no category); with category `light_toggle`; its `power` and `energy` | Alias `R1` (no aliasing, as Sowel's `STANDARD_ALIASES`); alias `state` by the category; aliases `power`, `energy` |
| rules | The six `water_valve` aliases, one by one | As R1 |
| rules | A heater with `light_state` data | Alias `state` |
| propose | A plain relay | Still proposed as `light_onoff`; never as the three |
| rules | `has_rules` | True for the 11, false for the 20 others |
| zones | Two valves, one with `state` on | `waterValvesTotal` 2, `waterValvesOpen` 1 |
| zones | A valve without a `state` binding | Total 1, open 0 |
| zones | An offline valve | Not counted |
| zones | Valves in a child zone | Rolled up into the parent |
| zones | A valve's `light_state` | Not in the zone's `unavailable` nor its lights |
| zones | A water heater's temperature in a zone with a sensor | The room's temperature is the sensor's only |
| dashboard | Pin a `water_heater` | Accepted (was 400) |
| dashboard | Pin a `door` | 400, unchanged |
| contract | `check_subset` | The table's 11 rows match `has_rules` |
| presence-heater | Motion in the zone | Heaters' relay off (comfort), state `comfort` |
| presence-heater | No motion for `timeout` | Relay on (eco) |
| presence-heater | Motion inside the night window (across midnight) | Stays eco |
| presence-heater | Comfort longer than `maxOnDuration` | Back to eco |
| presence-heater | A heater without a `state` order | Validation refused, Sowel's text |
| presence-heater | The order's value for a heater whose `state` enum is `on`/`off` and one with none | `on`/`off`; "ON"/"OFF" |
| presence-heater | The clock not set | No night window |
| presence-heater | `currentMode` in the state after each change | `comfort` / `eco` |
| presence-heater | Memory and time | Within 224 KB with 4 instances, calls under 200 ms (as the other catalogue tests) |
| ui | The form lists the three types with their labels (en, fr) | Shown |
| ui | A water heater's row toggles, shows power and water temperature | Order sent; values |
| ui | heater-contract: relay true, false, "ON", "OFF", missing | eco, comfort, eco, comfort, unknown |
| ui | HeaterControl: eco and comfort buttons | Orders ON and OFF; unknown shows both |
| ui | A pinned water heater, heater, valve | Their control on the tile |
| ui | The zone pill with valves | "1/2" |
| Existing behaviour | rules, zones, dashboard, catalogue and UI tests, `engine_layouts.rs`, `memory_worst_case.rs`, the QEMU phase | Pass |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Demo seen
