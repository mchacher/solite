# Architecture of spec 122

## Core

- `crates/core/src/equipments/light_modules.rs` (new): the pure rule, Sowel's
  `src/shared/light-modules.ts`: `switch_sends`, `dimmer_sends`, `light_is_on`, on borrowed slices.
- `crates/core/src/equipments/view.rs`: `ofPlug` computed on read from the devices, never stored.
- `crates/core/src/recipes/script/runtime.rs`: `read` and `order_one` on the alias `state` and
  `brightness` of a light go through the rule. The scripts do not change.
- `crates/core/src/orders/zone.rs`: `allLightsBrightness` reaches every dimmer.

## Interface

- `ui/src/lib/light-modules.ts`: Sowel's rule ported, with `sendAll`.
- Each surface that reads or drives a light uses it: `useEquipmentState`, `equipment-running`,
  `LightControl`, the dashboard's tile, phone card and sheet.

## Decisions

D154, in `docs/decisions.md`: Sowel's rule, with its reasons.
