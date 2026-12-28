# Spec 118: a plain relay is proposed as a switch

## Context

Issue #233. Any paired device with an on/off order was proposed as a `light_onoff` (D90, D112): a
plain relay, a metering plug, a watering valve. Accepted as it is, "all lights on" opens the valve
or starts the pump. Sowel's `suggestedTypes` (`ui/src/components/equipments/device-types.ts`)
proposes the neutral `switch` first for a relay and lets the person pick.

## Goals

1. Only a device that says it is a light (brightness or colour) is proposed as one.
2. A relay is proposed as a `switch`, and the person can choose its type in "Set up".

## Out of scope

- The Zigbee simple descriptor's device id (rejected for now, D150).
- The binding rules and the equipment form (issue #234).
- Existing equipments.

## Requirements

### R1: the proposed type

The first that fits, in Sowel's order for what the box knows:

1. `thermostat`: a `setpoint` data or a `set_setpoint` order.
2. `water_valve`: a data or order key `flow`, `irrigation_capacity`, `irrigation_duration` or
   `irrigation_interval`.
3. `shutter`: a `shutter_position` data or a `set_shutter_position` order.
4. `light_color`, `light_dimmable`: as before (an on/off order with colour, or brightness).
5. `switch`: an on/off order with neither.
6. `button`, `sensor`, or nothing: as before.

Changes of precedence, taken from Sowel: thermostat and shutter come before the on/off rules (a
thermostat or a shutter with an on/off order was proposed as a light). One difference with Sowel:
Sowel reads the irrigation and flow keys among the data only; the box reads the orders too, as the
issue asks for a device with irrigation orders.

### R2: relays with several outputs

One proposal per on/off output, each a `switch`, bound and named as in spec 093.

### R3: the choice of the type

`GET /devices/:id/equipment-proposal` adds to each proposal of type `switch` a field `otherTypes`:
`light_onoff`, `heater`, `water_heater`, in that order, each `{type, dataBindings, orderBindings}`
as the box would bind the device (or the output) for that type. Absent for any other type.

"Set up" shows, for such a proposal, a "Type" list with `switch` selected and the three others, and
creates the equipment with the chosen type and its bindings.

## Living spec delta

### docs/living-spec/README.md

- Changed: a relay, a plug, is proposed as a `switch` (was `light_onoff`), with the choice of
  `light_onoff`, `heater` or `water_heater`; a device with irrigation or flow keys as a
  `water_valve` (was never proposed).

### No longer true

- living spec, table of known models: `light_onoff` for relays and plugs → `switch`.
- living spec, "Proposals" and the equipment types: "a plain relay is still proposed as a
  `light_onoff`", "Recognition never proposes these three" → rewritten.
- living spec, the door sensor kept as a light: "stays proposed as a light" → "proposed as a switch".
- docs/sowel-subset.md: the proposal route → `otherTypes` named.

## Acceptance criteria

- [x] A plug with metering and a valve are never proposed as a light.
- [x] A bulb, a dimmer and a colour light are proposed as before.
- [x] A relay is not put among the lights without the person choosing it.
- [x] Equipments that already exist do not change.
- [x] The tests, the decisions and the living spec are updated.

## Edge cases

- A flow reading with no order: `water_valve`, as Sowel.
- A relay left as `switch`: no light recipe is proposed for its room; chosen as `light_onoff`, the
  light recipes are.

## Sowel contract

`suggestedTypes`, `RELAY` and `WATER_VALVE_MARKERS` of
`ui/src/components/equipments/device-types.ts`. `otherTypes` is a field of Solite's own route (D90),
listed in `docs/sowel-subset.md`.

## How the user will check it

On the simulated radio (`scenarios/relay.json` or the garage): "Set up" on the relay shows "Switch"
with the Type list; choosing the light, the room's light recipes are proposed. Not tried on the box.
