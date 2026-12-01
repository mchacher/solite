# Plan: Spec 091

## Steps

One pull request, three blocks built in this order, each green on its own: A (energy), B (awning,
door, gate), D (pool, which reuses B's shutter-family code). Ventilation (C) is out.

- [x] 0. Living spec updated (the delta of `spec.md`, all blocks; the line-871 sentence rewritten whole); D118 written at the end
- [x] 1. Read first: Sowel's `deriveEquipmentStatus` with a virtual binding, `ZoneAggregationPills` doors pill,
      `EquipmentDetailPage` panels per type, `WidgetDetailSheet`, `mobile-click-action` (the nine's
      branches), the snapshot's coverage; measure today's first load (`npm run check:bundle`) and write it
- **Block A: energy**
- [x] 2. Core: rules for the four types, `has_rules`, the 409s on create (none on update)
- [x] 3. UI: the four types in the form, candidates, tiles (power only), appliance panel, icon; size measured
- **Block B: awnings, doors, gates**
- [x] 4. Core: awning/door/gate rules and aliases; `door.rs`; zone doors; the gate's `createWithAutoBindings` alias
- [x] 5. Core: the gate's virtual binding (own serialised struct), `status::counts_virtual` read by `details`, `status_with` and the tracker, the finished-orders list from `OrderRunner` to the home, the pending marks, the derived `state` events
- [x] 7. UI: awning, door, gate (candidates, bindingUtils mirror, tiles, `GateControl`, pills, icons);  size measured
- **Block D: pool**
- [x] 8. Core: pool pump and pool cover rules; the cover's virtual binding
- [x] 9. UI: candidates, tiles (pump through the descriptor, cover tile), icons; size measured
- [x] 10. Contract: subset table and sections, D118 (the snapshot and `sowel_json.rs` did not need a change); the roadmap rows (Energy meters, Awnings, doors and gates, Pool: done, 091; Ventilation stays Planned) and the inbox line are one commit on main alone at the merge (D101), not in this branch
- [ ] 11. Demo: Mac (scenario `scenarios/annex-types.json`, screenshots in Hybrid and Dark: done), box once (user's yes: not done)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| rules | `energy_meter` data `power`, `energy`; `humidity`; any order key | first two relevant; `humidity` and every order not |
| rules | `main_energy_meter`, same table | as `energy_meter` |
| rules | `energy_production_meter`, same table | as `energy_meter` |
| rules | `appliance` data `generic`, `energy`, `power` | `generic` and `energy` relevant, `power` not; no order |
| rules | `awning` data `shutter_position`; orders `position`, `state`, `target_position`, `R1` | data and the three orders relevant, `R1` not |
| rules | `door` data `shutter_position`, `generic`; same orders | relevant; `light_state` not |
| rules | `gate` data `generic`, `contact_door`; orders `R1`..`R4`, `command`, `gate_trigger` | relevant; `light_state` data and `state` order not |
| rules | gate order aliases: key `R2`, key `gate_trigger`, category `gate_trigger`, category `light_toggle`, category `toggle_power` | all `command` (the type override wins over the global `state`) |
| rules | `light_toggle` on a `switch`, a `light_onoff` | still `state` (unchanged) |
| rules | `pool_pump` data `light_state`, `generic`; orders `state`, `on`, `R1`..`R4`, `power1`..`power4` | relevant; `shutter_position` not |
| rules | `pool_pump` aliases: key `R1`, category `light_toggle`, category `pool_pump_toggle` | `R1` (no alias), `state`, `state` |
| rules | `pool_cover` data `shutter_position`, `position`, `generic`; the nine order keys | relevant; `light_state` not |
| rules | `pool_cover` aliases: categories `pool_cover_move`, `shutter_move`, `pool_cover_position`, `set_shutter_position` | `state`, `state`, `position`, `position` |
| rules | `awning`/`door` aliases: `shutter_move`, `set_shutter_position`, data `shutter_position` | `state`, `position`, `position` |
| rules | `has_rules` over `EquipmentType::ALL` | true for the 20, false for the other 11 |
| propose | a plain relay, a metering plug, a contact sensor, a motion sensor, a shutter device | `light_onoff`, `light_onoff`, `sensor`, `sensor`, `shutter`; never one of the nine |
| status | a `gate` with a relay order and no data binding; a `pool_cover` with no position | `online` (the virtual binding counts) |
| status | a `light_onoff` with no data binding | `offline` (unchanged) |
| equipments | create a second `main_energy_meter` | 409 `A main energy meter already exists`, nothing stored |
| equipments | create a second `energy_production_meter` | 409 `A production energy meter already exists` |
| equipments | create two `energy_meter` and two `appliance` | allowed |
| equipments | delete the main meter, create another | allowed |
| equipments | `PUT` an equipment to `main_energy_meter` (and to `energy_production_meter`) while one exists | 200, allowed (no check on update, as Sowel) |
| gate | contact binding `true` | virtual `state` `closed`, `category` `gate_state`, `id` `virtual:gate_state:<id>`, first in `dataBindings` |
| gate | contact `false` | `open` |
| gate | contact never read (`null`) | `unknown` |
| gate | no contact binding | `unknown` |
| gate | two contacts, the first a boolean | the first decides |
| gate | a successful order on `command`, then the contact reports | `unknown` once the order succeeded (and `equipment.data.changed` state `unknown`), then the contact's state; the mark is cleared |
| gate | an order on `command` with no contact | `unknown`, the mark stays, a second order is accepted |
| gate | the gate is deleted with a mark pending | the mark is gone (the set holds no deleted id) |
| gate | a restart (`Home` rebuilt) | no mark, the derived state shows |
| gate | `POST .../orders/command` with no value on a boolean relay | a single On command (`null` is On) |
| gate | the virtual binding in the 8 + 8 bound | not counted: 8 real bindings plus the virtual one are served |
| pool cover | position 0, 5, 6, 94, 95, 100 | `CLOSED`, `CLOSED`, `PARTIAL`, `PARTIAL`, `OPEN`, `OPEN` |
| pool cover | no position binding; a position `null` | `cover_state` value `null` |
| pool cover | JSON of the virtual binding | `alias`, `key`, `category` `cover_state`, `type` `enum` |
| door | word `OPEN`, `closed` (lower case), ` OPENING `, `FAULT`, `AJAR` with a position 40 | open, closed, moving, fault, open (the unknown word is ignored, position decides) |
| door | no word, position 0; position 30; no position | closed; open; unknown |
| door | a numeric `state` is not a word | position decides |
| zones | two doors, one `OPEN`, one `CLOSED` | `doorsTotal` 2, `doorsOpen` 1 |
| zones | a door `OPENING`; a door `FAULT`; a door unknown | counted open; counted open; total only |
| zones | an offline door | not counted |
| zones | a door in a child zone | rolled up into the parent |
| zones | a door's `shutter_position` | `shuttersTotal` stays 0, `shutters` position unchanged |
| zones | an awning, a pool cover, a pool pump with `light_state` | no shutter or light count |
| zones | an offline awning and an offline pool cover | not in `unavailable` for `shutter_position` |
| zones | the water valve and shutter counts of spec 084 | unchanged |
| dashboard | pin each of the nine, one by one | 201 each (400 before); an unknown type still 400 |
| dashboard | pin a `weather`, `camera`, `pool_heat_pump` | 400 unchanged |
| contract | `check_subset`: the table's 20 rows vs `has_rules` | match |
| contract | the JSON of an equipment with `computedData` and a virtual binding vs Sowel's types | same fields and names |
| ui candidates | `pool_pump` on a plug and on a two-channel relay | one candidate per on/off channel, the data of the same key |
| ui candidates | `awning`, `door`, `pool_cover` on a device with `set_shutter_position` and `shutter_move` | one candidate with the orders and the `shutter_position` data |
| ui candidates | `door`, one channel, a data with an enum `OPEN`/`CLOSED`/`FAULT` | the word is attached to the candidate |
| ui candidates | `door`, two channels with a word data | the word is not attached |
| ui candidates | `door`, a data with an enum `ON`/`OFF` | not a word |
| ui candidates | `gate` on a relay (boolean `light_toggle`) with a contact data | one candidate: the order, the contact; the relay's `state` data not bound |
| ui candidates | `gate` on a device with `R1` and `R2` | two candidates |
| ui candidates | `gate` on a contact-only device; on a temperature sensor | one `contact` candidate; none |
| ui candidates | `energy_meter`, `appliance` on a metering plug; on a bulb with no data | one "all" candidate; the device is still listed for the meter (it has data) |
| ui bindings | `gate` plan with `R1`, a contact | order alias `command`, data alias of the contact |
| ui bindings | `door` plan with a word data | the word aliased `state` |
| ui bindings | `energy_meter` plan on a metering plug | binds `power` and `energy` only, no order |
| ui bindings | `pool_cover` plan | orders `state`, `position` |
| ui bindings | `pool_pump` plan on `R1` | alias `R1` kept |
| ui type meta | the form's list | 20 types, each with an icon and an English and a French label |
| ui type meta | a type left to Sowel (`weather`) | not offered; an existing one still shown as written |
| ui tile | `energy_meter` with a `power` of 1257 and an `energy` binding | shows "1.3 kW" (as `formatPower`), no energy figure |
| ui tile | the same with `energy` 12 and with `energy` 12000 | identical output (no surface reads `energy`) |
| ui tile | `energy_production_meter` | the figure in the success colour; `energy_meter` neutral |
| ui tile | a meter with no `power` binding | "–" |
| ui tile | a meter whose `power` is stale | "–" and its age |
| ui tile | a meter with a boolean `power` | not shown as watts |
| ui tile | `appliance` with `power` 1257, 0.4, true; with a `state` binding `running` | on, off, on; "running" label |
| ui tile | `appliance` with job phase, progress, remaining time bindings | the panel shows them; with none, none |
| ui tile | `awning` at position 0, 50, 100, null | "retracted", "50 %", "deployed", "–"; `AwningWidgetIcon` |
| ui tile | `awning` buttons | the up button sends OPEN (title "retract"), the down CLOSE ("extend"), stop STOP |
| ui tile | `awning` whose order has no `STOP` enum | no stop button |
| ui tile | `awning` with no `state` order | no buttons |
| ui tile | `door` with a word `CLOSING`, `FAULT`; with position 100 and no word | the "moving", "fault" pills; "open" |
| ui tile | `door` buttons | the shutter's three, titles "open", "close" |
| ui tile | `gate` state `closed`, `open`, `unknown` | pill words; the button says "open", "close", "operate" |
| ui tile | `gate` button | sends `command` with no value |
| ui tile | `gate` with an enum `OPEN`/`CLOSE`/`STOP` order | one button per value |
| ui tile | a disabled gate | no button, no tap action |
| ui tile | `gate` with no order | pill only |
| ui tile | `pool_pump` on, off | "On"/"Off", the toggle sends the order's on/off values |
| ui tile | `pool_pump` with no order | no toggle |
| ui tile | `pool_cover` at 0, 40, 100, null | "closed", "40 %", "open", "–"; the three buttons send OPEN, STOP, CLOSE |
| ui tile | pinned tile of each of the nine | the type's tile, not the generic one |
| ui row | `CompactEquipmentCard` of each of the nine | the type's control and icon |
| ui page | `EquipmentDetailPage` of a gate, an appliance, an awning, a pool cover | the type's panel; bindings list shows `energy` and the gate's virtual binding as given |
| ui zone | `ZoneAggregationPills` with `doorsTotal` 2, `doorsOpen` 1; with 0 total | "1/2"; no door pill |
| ui mobile | tap on a gate tile and on a pool pump tile on a phone | the gate acts as the tile; the pump toggles |
| ui icons | `WidgetIcons` exports | the seven icons render with `on`/`open` variants without error |
| Existing behaviour | rules, zones, status, orders, dashboard, catalogue, interface tests, `memory_worst_case.rs`, the QEMU phase | pass |
| gate | a failed order on `command` (device unreachable, or a 400) | no mark, no `unknown` event, the state is what it was |
| gate | a successful order on `command` while the runner and the home run on different turns | the id passes the bounded finished-orders list, the mark is set at the home's next turn |
| gate | more than `MAX_ORDERS` finished gate orders between two turns | the oldest dropped, the list never grows past its bound |
| gate | the update of a data binding that is not the contact (a relay state) after a press | the mark is cleared too (any binding), then the derived state is sent |
| gate | every data binding update of a gate | a raw `equipment.data.changed` and one more with alias `state`, the derived value, no `previous` |
| gate | an update of a binding of a `switch` | no derived `state` event |
| gate | `POST /equipments` of type `gate` with `deviceIds` of a relay | every order bound under `command`, the data under their keys |
| gate | the same with two devices whose orders collide | the second falls back to its key; a key already taken is skipped |
| gate | a `switch` created from `deviceIds` | unchanged (orders under their keys) |
| gate | a `contact_door` value that is the string `"unknown"` | skipped; `unknown` if no other |
| gate | the pending marks and the status | a gate with a pending mark is `online` as before |
| status | the same gate seen by `view::details`, `status_with` (zone aggregation) and the status tracker | the same status in the three |
| status | a gate with a relay order and no data binding, in the zone's `unavailable` rules | not offline, so not listed |
| status | a `pool_cover` whose only device is offline | `offline` (the virtual binding adds no device) |
| status | spec 084's and the electrical categories' status rules | unchanged (no staleness change) |
| contract | the virtual binding JSON | `id`, `deviceDataId` `""`, `deviceId` `""`, `deviceName` `""`, `type` `"enum"`, no `unit`, ISO `lastUpdated` and `lastChanged`, `stale` false, first in the list |
| contract | the subset doc's virtual-binding section | the contract test reads the two categories and allows the empty ids for them only |
| dashboard | a zone widget with family `awnings` | still 400 (Sowel's route refuses it; `tests/dashboard.rs:179` unchanged) |
| zone orders | `allAwningsRetract`, `allAwningsStop`, `allAwningsExtend` on a zone with an awning and a shutter | unchanged: OPEN, STOP, CLOSE to the awning only (existing test `zone_orders.rs`) |
| ui gate | a gate with an enum `command` order | no button (the multi-action gate is cut) |
| ui gate | a gate with a boolean order, enabled and disabled | the button; none |
| ui tile | `appliance` with a job phase binding | not shown (cut) |
| ui budget | `npm run check:bundle` after each block | first load under 170 KB gzip, the figure written in the design system; no `@dnd-kit` in the first load |

## Validation

- [ ] `sh scripts/validate.sh --pre-merge` green, per block
- [ ] `check-docs.sh` green (the delta applied, no future words)
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen on the Mac (Hybrid and Dark screenshots); the box run only with the user's yes
