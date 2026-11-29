# Architecture: Spec 069

## Overview

```
useLive (equipments, zones, values) ─> ZonePage (Sowel's HomePage layout)
                                         ├─ header: h1, ZoneHeroLead, ZoneAggregationPills (+ shutter pill)
                                         ├─ left: Panel "Équipements" (+) ─ ZoneEquipmentsView ─ CompactEquipmentCard per row
                                         │      rows: LightControl | ShutterControl | ThermostatCard | SensorValues | generic
                                         └─ right: ZoneRecipesSection (Solite's, moved)
Sidebar ─ SidebarZoneTree (chevrons, the active branch open)
ResourcesCard ─ internal RAM coloured by free vs 64 KB
```

Interface only: no core, host, firmware or API change. Orders go through the existing
`POST /equipments/:id/orders/:alias` path (specs 011, 050, 051).

## Data

None stored. The zone tree's opened state lives in the component (Sowel's).

## Files changed

| File | Change |
| ---- | ------ |
| `ui/src/components/home/ZonePage.tsx` | Sowel's layout and header; the "+" in the panel; empty states |
| `ui/src/components/home/ZoneEquipmentsView.tsx` | port of Sowel's |
| `ui/src/components/home/CompactEquipmentCard.tsx` | port of Sowel's, cut to the box's types (replaces `EquipmentRow.tsx`) |
| `ui/src/components/home/equipment-row-layout.tsx`, `row-state-icon.tsx` | ports (door and gate parts cut; `Link` → hash link) |
| `ui/src/components/ui/MarqueeName.tsx` | port |
| `ui/src/components/equipments/ShutterControl.tsx`, `ThermostatCard.tsx`, `SetpointStepper`, `ThermostatExtras` | ports (no power button) |
| `ui/src/lib/thermostat-state.ts`, `setpoint.ts`, `power-reading.ts`, `ui/src/hooks/useSetpointCommit.ts`, `useEquipmentState.ts` | ports (useWebSocket → useLive) |
| `ui/src/components/icons/ShutterIcons.tsx` | port |
| `ui/src/components/home/ZoneAggregationPills.tsx` | the shutter pill; commas for dots |
| `ui/src/components/layout/ZoneTree.tsx` | Sowel's `SidebarZoneTree` with hash links |
| `ui/src/components/settings/ResourcesCard.tsx` | internal RAM's colour rule |
| the equipment and device lists and pages, `lib/zone-path.ts`, `lib/format.ts` | middle dots and em dashes replaced (R5) |
| `ui/src/i18n/messages.ts` | Sowel's strings for the new pieces, fr and en |
| `docs/living-spec/README.md`, `docs/decisions.md` (D96), `docs/design-system.md` | as the spec says; the budget |

## Reused

- Sowel's files named in the spec, through `preact/compat`, as Solite already does (`Panel`,
  `ZoneHeroLead`, `LightControl`, `SensorValues`, `EquipmentStatusBadge`, `equipment-family`).
- `hooks/useSliderOverride.ts` and `bindingUtils` (`findMainOnOffOrder`, `THERMOSTAT_STATE_ALIAS`):
  already in Solite.
- The orders' API helpers of the equipment page.

## Budget

The rows' controls and their helpers add an estimated 10 to 15 KB gzip to the first load (about
90 KB today, 170 KB budget). Measured at build; above 110 KB the shutter and thermostat controls
load lazily.
