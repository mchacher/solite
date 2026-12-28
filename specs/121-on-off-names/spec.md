# Spec 121: a home stored with Sowel's on/off names is read

## Context

Issue #237. Sowel has one on/off reading, `on_off_state` (was `light_state`), and one order,
`toggle_power` (was `light_toggle`), since its spec 264. The box stores the former names in
`devices.json` and in its backups. A box can go back to its previous firmware: before a release
writes the new names, the one before it must read them.

## Goals

1. A `devices.json` or a backup that holds Sowel's names gives the same home as one with the box's.

## Out of scope

- Writing Sowel's names, on the API or in the files: a later release (the second part of #237).

## Requirements

### R1: read both, write the box's

At the read of `devices.json`, a data of category `on_off_state` is `light_state`, and an order of
category `toggle_power` is `light_toggle`. Any other category is kept as it is. What the box writes
and serves keeps its own names.

## Living spec delta

### docs/living-spec/README.md

- New: the storage of the devices says that Sowel's two names are read as the box's.

### No longer true

- None.

## Acceptance criteria

- [x] With the new names in `devices.json`, the devices, equipments, proposals and rooms answer as with the former ones
- [x] The box still writes the former names

## Edge cases

- `valve_toggle`, `pool_pump_toggle`: never written by the box, kept as they are.
- A file with both kinds of names: each is read on its own.

## Sowel contract

`src/shared/types.ts` (`DataCategory`, `OrderCategory`) and its spec 264. The box's names stay
former names.

## How the user will check it

Nothing changes on screen. The tests of `crates/core/tests/on_off_names.rs`.
