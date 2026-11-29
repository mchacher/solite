# Spec 072: A zone's commands (Sowel's zone orders)

## Context

Fifth part of "the interface exactly as Sowel's" (roadmap, Next; added by the user, 2026-11-29).
Sowel's zone page shows, under its pills, a "Commandes globales" toolbar: switch every light of the
zone on or off, open, stop or close every shutter. It calls Sowel's zone orders
(`POST /api/v1/zones/:id/orders/:orderKey`, `src/api/routes/zones.ts`, run by
`EquipmentManager.executeZoneOrder`, `src/equipments/equipment-manager.ts`). The box serves no
zone order (D38: "no ... zone orders"; spec 050).

## Goals

1. Sowel's zone-order route on the box, Sowel's order keys and answer.
2. Sowel's `ZoneCommands` toolbar on the zone page.

## Out of scope

- `allHeatersMode` and the heater menu (no heater type on the box), `allAwnings*` (no awning),
  `allThermostatsPowerOn|Off` (no `toggle_power` on the box): the keys are accepted, as Sowel's,
  and reach no equipment (`executed: 0`).
- A zone order as a mode impact's action or a button's effect.

## Requirements

### R1: The route (Sowel's)

`POST /api/v1/zones/:id/orders/:orderKey`, body `{value?}`:
- Checks in Sowel's order: 404 `Zone not found` for an unknown zone; 400 `Invalid zone order key:
  <key>` for a key not in Sowel's `ZONE_ORDERS`; 400 `Zone order '<key>' requires a value in the
  request body` when the key takes its value from the body and none is given; for
  `allHeatersMode`, 400 `Zone order 'allHeatersMode' requires a heater mode` for a value that is
  not one of Sowel's pilot-wire modes (`comfort`, `comfort_minus_1`, `comfort_minus_2`, `eco`,
  `frost_protection`, `off`), checked before any equipment, as Sowel's `isPilotWireMode`.
- The zone and every zone under it (Sowel's `getDescendantIds`); for each enabled equipment of the
  key's types, its order bindings of the key's category: every one for `everyChannel` keys
  (`allLightsOn`, `allLightsOff`), the first otherwise; each sent as `POST
  /equipments/:id/orders/:alias` sends it (the same value rules and radio path).
- 200 `{executed, errors}`: an order sent counts in `executed`, a refused one in `errors` (logged,
  the others go on), as Sowel's.
- Sowel's keys and mappings: `allLightsOn` / `allLightsOff` (`light_onoff`, `light_dimmable`,
  `light_color`; `light_toggle`; `ON` / `OFF`), `allLightsBrightness` (dimmable and colour;
  `set_brightness`; from the body), `allShuttersOpen` / `Stop` / `Close` (`shutter`; `shutter_move`;
  `OPEN`, `STOP`, `CLOSE`), `allThermostatsSetpoint` (`thermostat`; `set_setpoint`; from the body),
  and the keys of out of scope, accepted.
- **How the orders are sent.** The box's order route (`api/orders.rs`) validates an order under
  the home's lock (`prepare`), queues it (`push_waited`) and waits for the radio's answer outside
  the lock (`WAIT_MS`, 12.5 s); its queue holds `MAX_ORDERS` = 2. A zone order therefore runs one
  order at a time, outside the home's lock: it lists its targets (alias, value) under the lock,
  then for each, takes the lock to prepare and queue it, releases it, and waits for its answer, as
  the equipment route does (a new reply of the streaming layer, beside `Reply::Order`). An order
  whose radio answer is a success counts in `executed`; a refused one (validation, `Busy`, the
  radio's failure or no answer) in `errors`; the next one goes on.
- **Bounds.** At most `MAX_ZONE_ORDER_TARGETS` = 32 orders per zone order (the extra targets are
  not sent and count in `errors`, logged), and a deadline of 30 s for the whole request: an order
  not sent before it counts in `errors`. A radio answers in a fraction of a second, so a room of a
  few lights takes about one second; a dead device costs its 12.5 s wait at most.

### R2: The toolbar (Sowel's `ZoneCommands`)

Under the pills of spec 069's header: Sowel's toolbar "Commandes globales" / "Global commands"
(`inline-flex border border-border-light bg-surface rounded-sm px-1.5 py-1`), its buttons icons
with a title and an `aria-label` ("Allumer les lumières", "Éteindre les lumières", "Ouvrir les
volets", "Stop", "Fermer les volets", Sowel's strings): the lights' pair when the zone's
aggregation counts lights (Sowel's `lightsTotal > 0`); the shutters' buttons when it counts
shutters, Stop only when every shutter of the zone and its sub-zones can stop (Sowel's
`hasStoppableShutters` from `allSupportStop`, ported by spec 069). A click posts its key; while it
runs, the pressed button shows Sowel's spinner and every button is disabled. A failure is silent,
as Sowel's (`handleZoneCommand`'s empty catch): the devices' states show what happened. No toolbar
when the zone has neither lights nor shutters (Sowel's condition also counts heaters, which the
box does not have). No middle dot or em dash.

## Living spec delta

### docs/living-spec/README.md

- New: the zone orders route and its answer (R1), in the API table and the section on orders.
- Changed: "The room": the Global commands toolbar under the pills (R2).

### No longer true

- `docs/decisions.md` D38 stays as history; a new decision D99 says zone orders are served.
- `docs/sowel-subset.md`: the zone orders leave the "left out" list.
- The living spec and design system where they say the box has no zone orders (searched for "zone
  order" at build time; D96's and D97's "no zone orders" are history).

## Acceptance criteria

- [ ] A room with two lights: "Éteindre" switches both off; the answer counts 2.
- [ ] A room with shutters: Open, Stop (when they can) and Close move them all.
- [ ] A sub-room's lights follow its parent's command.
- [ ] On the box: the garage's "Allumer" switches the ZBMINIR2 on.

## Edge cases

- A disabled equipment: skipped. An equipment with no binding of the category: skipped (not an
  error).
- A key from the body with no value: 400, nothing sent. A wrong value type: counted in `errors`.
- A zone with nothing of the key's types: 200 `{executed: 0, errors: 0}`.
- Three or more lights: sent one after the other, all counted in `executed`.
- More than 32 targets: the extra ones in `errors`, logged. The 30 s deadline passed: the rest in
  `errors`.
- A device that does not answer: its 12.5 s wait, counted in `errors`, the others still sent.
- Two clients' commands at once: a full queue is tried again for up to 1.5 s, both complete.

## Sowel contract

`src/api/routes/zones.ts` (the route), `src/equipments/equipment-manager.ts` (`ZONE_ORDERS`,
`executeZoneOrder`), `docs/technical/api-reference.md` line 317, Sowel's UI
`ui/src/components/home/ZoneCommands.tsx` and `lib/binding-utils.ts`. Divergences, decision D99:
the orders sent one at a time with a 32-order cap and a 30 s deadline (the box's radio queue holds
two); the keys of types the box lacks are accepted and reach nothing.

## How the user will check it

On the box after the batch's release: the garage's toolbar, "Allumer" and "Éteindre" on the
ZBMINIR2; on the Mac, `scenarios/shutter.json` for the shutters' buttons.

## Decisions taken for the user (2026-11-29, overrulable)

- A failed global command is silent, as Sowel's (the devices' states show what happened).
- Orders go one at a time (the box's radio queue holds two), at most 32, within 30 s.
