# Spec 122: a light on several modules is one light

## Context

Issue #235. A light bound to several modules has the orders `state`, `state_2`... The room counts it
on when any module is on and "all lights" drives them all, but its tile, its page, its buttons and
the recipes read and drive the first module only. Sowel settled the same defect with its spec 266
(`src/shared/light-modules.ts`, `markPlugOrders` in `src/shared/own-on-off.ts`, commit 300f7a16):
this spec takes the same rule.

## Goals

1. A light bound to several modules shows on when one module is on, and is driven whole, from the
   tile, the row, the page, the dashboard's sheet, the phone's tap and the recipes.
2. A light with one module sends and shows exactly what it does today.

## Out of scope

- A mode, a button action or an API client that names one alias: it drives that one, as in Sowel.
- The room's count of lights and the zone's orders on and off: unchanged (they already read and
  drive every module).
- One source for the binding rules (#240), waits for Sowel's #1624.

## Requirements

### R1: what a module is

For an equipment of type `light_onoff`, `light_dimmable` or `light_color`: an order of category
`light_toggle` or `toggle_power` (the button), or a numeric order of category `set_brightness` (the
slider), one per alias. Fewer than two: nothing of this spec applies, each surface keeps its rule.

### R2: the plug that meters the light is not a module

Sowel's `markPlugOrders`: the light's orders come from two devices or more; a device that takes a
brightness, colour or colour temperature order is never the plug; among the others, one that
measures (the device has a data of a metering category) is the plug, unless every device of the
light is such a relay that measures. Its on/off order carries `ofPlug: true` in the API (absent
otherwise), as Sowel's `OrderBindingWithDetails.ofPlug`. When the light's first on/off order is the
plug's, nothing of this spec applies.

### R3: the state

On when one module is on. A module's reading is the data binding of the same device and key as its
order, else the only `light_state` binding of that device. The reading of an offline module is left
out, unless all are offline. When none of those says on or off, the light is unknown: a dash,
`null` in a recipe. No reading bound: the surface keeps its rule.

### R4: on and off

The first module gets what it gets today; each other one gets the same target in its own word. The
first goes first on an ON and last on an OFF. Every module is tried; if one refuses, the others have
their order and the first failure is the answer: the page and the row show it, a recipe's call
returns it, the dashboard stays silent as for any order. The interface sends one order at a time:
the box takes two at once and refuses the next.

### R5: the brightness

The slider keeps the scale and the value of the first dimmer; each other dimmer gets the same share
of its own scale, never its minimum when the share is above 0. `allLightsBrightness` of a room
reaches every dimmer once, each at its share, as Sowel's.

## Living spec delta

### docs/living-spec/README.md

- Changed: how a light is read and driven, on the interface and in the recipes; the zone's
  brightness order reaches every dimmer; `ofPlug` on an order binding.

### No longer true

- Any sentence that says a light's state or button is its first binding's.
- The zone order `allLightsBrightness` reaches the first `set_brightness` binding only (living
  spec, "Zone orders": corrected).

## Acceptance criteria

- [x] Two modules: one press sends one order to each, from the page, row, tile, sheet and phone, and from a recipe
- [x] On when only the second module is on; off when the only module on is offline
- [x] A light with its metering plug, in either order, shows and sends what it does today
- [x] 64 of 254 sends 25 to a dimmer of 0 to 100
- [x] One module refuses: the other is driven and the failure is shown
- [x] A light with one module sends and shows what it does today
- [ ] The memory ceiling, the interface's and the firmware's budgets hold
