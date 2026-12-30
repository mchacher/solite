# Spec 126: the box writes Sowel's on/off names

Issue #237, second part (the first is spec 121, D153).

## Why

Sowel has one reading for on or off, `on_off_state` (was `light_state`), and one order that switches
it, `toggle_power` (was `light_toggle`), for every equipment (its spec 264). The box still stores and
serves the former names, which say "light" for a plug, a valve or a pump, and Sowel keeps a
translation for it (mchacher/sowel#1615).

## The way back

It goes in the same release as spec 121 (the user, 2026-12-29). A box can go back to its previous
firmware, 0.14, which reads the former names alone: `devices.json` keeps them (R2).

## What

- R1. The box declares, uses and serves `on_off_state` and `toggle_power`. No other name for on or
  off is left in the core, the interface, the scenarios or the simulator, but where R2 reads them.
- R2. At the read of `devices.json` (a restored backup goes through it), `light_state` is
  `on_off_state` and `light_toggle` is `toggle_power`: the translation of spec 121, turned round. A
  file already in the new names is read as it is. At its write, the reverse: the file holds the former names.
- R3. Nothing the user sees changes: the same equipments, bindings and aliases, proposals, room
  counts, "all lights", modes, recipes, history and dashboard.
- R4. Two rules meet now that a relay's order has the name a thermostat's order had. They follow
  Sowel's rules as they are on its main branch, and an equipment that exists keeps its bindings and
  its behaviour: a thermostat's alias for that order, the room's "heating on / off", the heating
  tile's buttons, and the room's "all lights" (lights only, never a plug or a valve).

## Out of scope

- `valve_toggle` and `pool_pump_toggle`: the box never writes them.

## Living spec delta

- The names of the on/off reading and order everywhere they are said; the storage of the devices
  keeps the former names and reads both; attached to a Sowel older than 1.109.0, that Sowel does not count the
  box's lamps and its "all lights" skips them (a known limit).

## Acceptance criteria

- [x] A home and a backup made with the former names keep their equipments, bindings, history,
      recipes, modes and dashboard.
- [x] `devices.json` as this version writes it is the same JSON as 0.14 wrote for the same home. By
      hand, on 2026-12-29: the 0.14.4 host starts on the folder of three simulated homes used by this
      version, with the same devices, equipments and bindings, and takes their orders.
- [x] A room with a light, a plug, a valve and a thermostat: "all lights" and "heating" reach the
      same equipments as before.
- [x] The Sowel contract check passes; the lists of what differs from Sowel lose these two names.
- [ ] The radio image fits its slot; the interface bundle stays within its budget.
