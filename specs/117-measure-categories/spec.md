# Spec 117: `temperature` means the air of a room

## Context

Issue #239. A room averaged the readings of category `temperature` only when the binding was also
aliased `temperature`, and every humidity. Sowel (its spec 245) decides by the category alone, so
the same home could show two averages.

## Goals

1. The same devices give the same room average on the box and in Sowel.
2. A water heater never counts in the room, before or after the update, or after an old backup.
3. The owner can take a probe out of the average, and it stays out after a restart.

## Out of scope

- New equipment types, or behaviour for the types the box only stores.
- Renaming aliases; rewriting stored device categories; telling which sensors are averaged.

## Requirements

### R1: Categories

Added: `temperature_water`, `temperature_soil`, `temperature_other`, `humidity_soil`,
`humidity_other`. `temperature` and `humidity` are the room's air.

### R2: The effective category of a data binding

Computed on read, first that applies: the owner's choice, while it is of the default's family; the
default: the device data's category corrected by its key (`device_temperature`,
`soil_temperature`, `soil_moisture`), then `setpoint` for a `temperature` aliased `setpoint`,
`temperature_water` for a `temperature` on a `water_heater` or a `pool_heat_pump`,
`temperature_device` for one on an `ev_charger`. Every reader of a binding's category
uses it. The alias plays no part in the zone.

### R3: The owner's choice

`PATCH /api/v1/equipments/:id/data-bindings/:bindingId` `{category}`, administrators only; `null`
or the default is no choice. 204; 404 `DataBinding not found` (unknown equipment or binding); 400
`A "<default>" reading cannot be a "<category>"`; 400 for a body without `category`, with another
field or of the wrong shape; 503 in safe mode. Emits `equipment.updated`; the zone follows. The API
shows `category` (effective) and `defaultCategory` only when chosen.

### R4: Interface

Sowel's "What the sensor measures" row in the equipment page's Configuration card.

## Living spec delta

### docs/living-spec/README.md

- New: what a temperature or a humidity measures, the route, the row.
- Changed: zone averages by category alone; recorded categories; stale readings.

### No longer true

- living spec: the water heater's temperature stays out "because of its alias" → by its category.
- sowel-subset.md: the `water_heater` row → names the category.

## Acceptance criteria

- [ ] A second temperature (`temperature_2`) and a second thermometer count.
- [ ] A water heater never counts: live, from an old file, from an old backup.
- [ ] A probe taken out stays out after a restart, a type change, a backup and restore.

## Edge cases

- A sensor left out until now (another alias) starts to count at the update.
- A rollback to an older firmware loses the choices at its next write of `equipments.json`.
- A removed and added binding loses its choice. An unknown `userCategory` in a file is ignored.
- A temperature aliased `setpoint` is a setpoint, listed as such when unavailable.

## Sowel contract

`src/shared/measure-categories.ts`, `inferDataBindingCategory` (`binding-candidates.ts`),
`setDataBindingCategory`, the PATCH route, `DataBindingWithValue.defaultCategory`. Divergences:
D149.

## How the user will check it

On the Mac simulator: a room with a thermometer and a water heater, then a probe moved to
"Something else" and back.
