# Architecture: spec 124

- `ui/src/lib/binding-lookup.ts` (new): `pointsOf`, `findOrderByCategory`, `findDataByCategory`
  (Sowel's), then the named roles: `relayStateBinding`, `relayOrder`, `brightnessBinding`,
  `brightnessOrder`, `positionBinding`, `positionOrder`, `moveOrder`, and by category only
  `zoneBrightnessBinding` and `zonePositionBinding`.
- `components/equipments/bindingUtils.ts` loses `findOrderByCategory`; `findMainOnOffOrder`,
  `relayStateOn` and `allSupportStop` stay and call the roles. `findToggleBinding`
  (`presentation/resolve-helpers.ts`) is `findMainOnOffOrder` with a check of the type.
- `crates/core/src/recipes/script/runtime.rs`: `named`, called by `read` and `order_one`. The same
  answers as before.
- No route, no stored data, no dependency.
