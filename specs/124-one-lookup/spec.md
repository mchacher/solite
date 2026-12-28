# Spec 124: one way to find a reading or an order

Issue #240, second part (the first is spec 123). Sowel's design: its spec 266 (`binding-lookup.ts`).

## Why

To show or drive an equipment, a screen looks among its bindings for the one that plays a role: "is
it on", "its position", "the order that switches it". Each tile, page and sheet had its own rule,
about 35 of them for the lights and the covers: by category, by alias, by one or the other, or "the
first yes/no order". Two screens could then answer differently for the same equipment.

One did: **the tile of a light drove the first yes/no order of the list**. On a device that also has
a yes/no setting listed first (a child lock), a press of the tile changed the setting, not the
light. The page and the sheet were right. No device of the catalogue lists one first today.

## What

- R1. One function holds the rule "by category, then by alias, then by pattern": Sowel's `pointsOf`,
  ported unchanged with `findOrderByCategory` and `findDataByCategory`.
- R2. The roles the screens look for (on or off, its order, the level, its order, the position, its
  order, the order that moves a cover) are each said once, beside it.
- R3. Every tile, row, page, sheet and phone tap calls them. A test fails when a file of the
  interface names one of these categories, or takes the first yes/no order for a switch; the files
  that may are listed there with their reason.
- R4. In the recipe engine, `get` and `order` find their binding by one function.
- R5. A light's tile finds its switch as the page does, and so does the phone's tap, which also sends
  the tile's value.

**What protects an existing home**: a point found today stays the same one. The former rules and the
new ones were compared once, by a script, on every plan of the shared examples (spec 123), 969
answers: no difference. Three cases change, and no device of the catalogue is in one: a cover whose
position has no category now shows it (Sowel's B5); a cover with no category on its orders and both
`shutter2_state` and `state` is moved by `state`; a heater or a valve bound to another device's
`state` word listed before its relay reads the relay.

## Out of scope

- The mean brightness and position on a zone's tiles, its count of lights and the zone's orders stay
  by category only, as in Sowel (its D3): an alias step would
  make "all off" reach relays it never touched.
- The rules that name one alias on purpose (a thermostat's core, a door's word, the ventilation, the
  history, a mode's order) and Sowel's contracts (`door-state.ts`, `thermostat-state.ts`).

## Living spec delta

- Added: how a screen and a recipe find the reading or the order that plays a role.

## Acceptance criteria

- [x] A light with a yes/no setting listed before its switch: the tile sends the switch's order (a
      test that failed before).
- [x] On every example device, each role gives the point it gave before (compared once); a test holds
      the category and the alias of each role.
- [x] A screen that names a category of a light or a cover makes a test fail.
- [x] The interface bundle stays within its budget.
