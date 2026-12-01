# Architecture: Spec 084

## Overview

```
device data/orders ──(rules.rs: has_rules, relevant_data/order, aliases)──▶ equipment bindings
equipment bindings ──(zones/aggregate.rs: water valves)──▶ zone waterValvesTotal/Open
UI form/rows/pill ◀── equipment type meta, bindingUtils mirror, switch-style control
recipes/scripts/presence-heater.js ──(script engine, catalogue)──▶ zone motion → heater relay
```

## Data

No new stored data: rules are static tables; the zone's water-valve fields exist (u32); the recipe
is a catalogue script (its state: the current mode).

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/equipments/rules.rs` | the three types' rules and aliases |
| `crates/core/src/zones/aggregate.rs` | water valve counts |
| `crates/core/tests/` (rules, zones, sowel_contract, a presence_heater.rs) | the plan's scenarios |
| `docs/sowel-subset.md`, `contract/sowel-snapshot.json` | the three rows; snapshot if needed |
| `recipes/scripts/presence-heater.js` | the port |
| `crates/core/src/equipments/propose.rs` | a test only (the three never proposed) |
| `ui/src/lib/heater-contract.ts`, `HeaterControl.tsx`, `HeaterModeBadge` | ported in subset (relay) |
| `ui/src/components/equipments/equipment-type-meta.tsx`, `bindingUtils.ts`, i18n, `EquipmentDetailPage.tsx`, `CompactEquipmentCard.tsx`, `equipment-running.ts`, `useEquipmentState.ts`, `widget-zone.ts`, `binding-candidates.ts`, `resolveWidgetPresentation.tsx`, `ui/src/components/home/ZoneAggregationPills.tsx` | the interface |
| `firmware/src/script_phase.rs`, `crates/core/tests/engine_layouts.rs`, `crates/core/tests/pinned/`, memory tests | the ninth catalogue script |
| `docs/living-spec/README.md`, `docs/decisions.md` (D112), `docs/roadmap.html` | delta, decision, row |

## Reused

- The switch's control and row for an on/off equipment; `presence-thermostat.js` as the recipe model
  (zone motion, timeout, night window); the port precedents of specs 052, 054, 055.
