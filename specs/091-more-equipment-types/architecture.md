# Architecture: Spec 091

## Overview

```
device data/orders ──(rules.rs: tables, aliases, has_rules)───────────▶ equipment bindings
equipment bindings ──(view.rs: virtual gate_state / cover_state)──────▶ GET equipment
OrderRunner finished gate order ──(OrderQueue: bounded list)──▶ Home tick ──▶ pending mark + state event
any gate binding update ──(Home measures)──▶ mark cleared + equipment.data.changed alias state
status.rs counts_virtual(kind) ──▶ details, status_with (zones), status_tracker: one rule
equipment bindings ──(zones/aggregate.rs: doors)──────────────────────▶ zone doorsTotal/Open
UI form/rows/tiles ◀── type meta, bindingUtils mirror, binding-candidates, presentation, icons
```

## Data

No stored data. Rules are static tables. The virtual bindings are built on read, never stored,
counted in the 8 + 8 bound, or saved. Two in-memory structures: the gates with a press pending (a
set of equipment ids, at most `MAX_EQUIPMENTS` = 64, written next to it, not saved) and the
finished successful gate orders the runner hands to the home (a list of ids, at most `MAX_ORDERS`,
the oldest dropped past it, emptied at each home turn). `ValueType` and the stored `DataBinding`
do not change: the virtual binding has its own serialised struct with `type` `"enum"` and empty
`deviceId` and `deviceDataId` strings.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/equipments/rules.rs` | the nine types' tables, the gate aliases and type-category override, `has_rules` (20) |
| `crates/core/src/equipments/status.rs` | `counts_virtual(kind)` (gate, pool cover) in `derive` |
| `crates/core/src/equipments/view.rs` | `VirtualValue` struct, the two virtual bindings first in `dataBindings`; `details` takes the pending marks; `status_with` and `status_of` use the same rule |
| `crates/core/src/equipments/status_tracker.rs` | the same rule through `status_of` (a test pins the agreement) |
| `crates/core/src/equipments/door.rs` (new, small) | `door_state`, `is_open_for_count`, `is_end_state_word`: Sowel's `door-state.ts` |
| `crates/core/src/home/equipment_ops.rs` | 409 on create for a second main or production meter; the gate's `command` alias in `create_equipment`; the marks cleared on delete |
| `crates/core/src/home/mod.rs` | `measures`: the mark cleared and the derived `state` event after each gate binding update; `tick`: reads the finished gate orders, sets the marks, emits `unknown` |
| `crates/core/src/orders/queue.rs`, `runner.rs` | the bounded finished-gate-orders list, filled where `queue.report` is called on a success of an order on the alias `command` of a gate (the runner knows the equipment id and alias) |
| `crates/core/src/zones/aggregate.rs` | doors counted (`Sum` gains two counters) |
| `crates/core/tests/` (`rules.rs`, `aggregate.rs`, `equipments.rs`, `orders.rs`, `propose.rs`, `dashboard.rs` including the line-179 case, `sowel_contract.rs`, `sowel_json.rs`, new `gate.rs`) | the plan's scenarios |
| `crates/sim/` | a contact-sensor kind (IAS zone type `0x0015`) if the sim has none, for the gate's demo |
| `scenarios/annex-types.json` | the demo's devices and events |
| `docs/sowel-subset.md`, `contract/sowel-snapshot.json` | the nine rows, the virtual-binding section, the deviations; snapshot if needed |
| `ui/src/components/equipments/` (`equipment-type-meta.tsx`, `bindingUtils.ts`, `EquipmentDetailPage.tsx`, `ShutterControl.tsx`, `equipment-running.ts`, `useEquipmentState.ts`, `door-pill.ts` new, `GateControl.tsx` new, `AppliancePanel.tsx` new), `home/` (`CompactEquipmentCard.tsx`, `row-state-icon.tsx`, `ZoneAggregationPills.tsx`) | types, rows, controls, pills |
| `ui/src/lib/` (`binding-candidates.ts`, `door-state.ts`, `appliance.ts`, `energy-meter-display.ts` new) | candidates, Sowel's helpers in subset |
| `ui/src/components/dashboard/` (`EquipmentWidget.tsx`, `ZoneWidget.tsx`, `WidgetIcons.tsx`, `widget-icons.ts`, `widget-utils.ts`, `widget-zone.ts`, `mobile-click-action.ts`, `WidgetDetailSheet.tsx`, `MobileWidgetCard.tsx`, `AddWidgetModal.tsx`, `presentation/resolveWidgetPresentation.tsx`, `tile-fixtures.ts`) | tiles, icons back from Sowel's file |
| `ui/src/components/icons/AwningIcon.tsx` (new), `ui/src/i18n/messages.ts`, `ui/src/types.ts` | icon, EN/FR labels, the virtual categories |
| `docs/living-spec/README.md`, `docs/design-system.md`, `docs/architecture.md`, `docs/decisions.md` (D118), `docs/roadmap.html` | delta, sizes, decision, rows |

## Reused

- Spec 084's path end to end (rules tables, `has_rules` and the dashboard gate, the contract test's
  table, the presentation descriptor, the zone counts of `accumulate_water_valve`).
- The shutter's control and tile for the awning, door and pool cover; the relay's toggle and
  `light_onoff`'s candidate for the pool pump; `state_command` (a null value is On) for the gate's
  impulse; the zone orders `allAwnings*` already in `orders/zone.rs`; `pickLivePowerBinding` and
  `resolvePowerReading` for the meter's tile.
- The live hub's `equipment.data.changed` event as `measures` already emits it.

## Risks

- **Two turns for the gate's mark**: the runner reports a success, the home reads it at its next
  turn; a state update that arrives between them clears nothing (no mark yet) and the press then
  shows `unknown` until the next update, as Sowel's order of events. A test pins it.
- **Interface size**: the three blocks add about 11 KB gzip to the 131.7 KB last written; the gate,
  appliance and cover panels go in the lazy chunks; a block that crosses 150 KB moves its panels
  before merging.
- A failing step of the plan's order (A before B before D) must not leave the tree red; each
  block's tests run alone.
