# Spec 127: one contract per equipment type

## Context

Sowel's spec 271 writes once, in one table, what each equipment type binds and under which name
(`src/shared/equipment-contracts.ts`), then merges categories that said the same thing under two
names. The maintainer asked for the same in Solite.

In Solite the answer is spread over tables in two languages: four functions of
`equipments/rules.rs`, a list in `propose.rs`, two in `candidates.rs`, and as many in the
interface (`bindingUtils.ts`, `binding-candidates.ts`, `equipment-type-meta.tsx`). Spec 123 holds the
two sides together with one file of examples; the tables themselves stay double, and nothing compares
them with Sowel's.

## Goals

1. One table of contracts, in the core. The interface loads it, it does not copy it.
2. The contract test compares it with Sowel's.
3. A new equipment gets the readings that are useful on its type and that a device of the box gives.
4. The box understands the name `opening_state` before anything sends it.

## Out of scope

- A new equipment type (the maintainer's rule). The Sowel types left out are in
  `docs/sowel-subset.md`.
- Writing the new names. The on/off names (`on_off_state`, `toggle_power`) are written by the second
  part of issue #237 (draft pull request #256). `opening_state` is written by a branch stacked on
  this one, to merge one release after it.
- Any change to an existing equipment: no binding is added, renamed or removed, no stored file changes.
- Asking the owner which reading to bind (Sowel's `by-hand` roles that the box has no device for).

## Compatibility

This is the first concern of the change. A box and its Sowel are updated on different days, and a box
can go back one firmware version.

| Case | What happens |
| ---- | ------------ |
| Aliases | Unchanged, on every type. They are in the recipes, the modes and the history |
| Files of the box (`equipments.json`, `devices.json`, backups) | Same shape, same values, byte for byte for an existing home |
| Back to the previous firmware | It reads the files as they are. The bindings a new equipment gained are ordinary ones: it shows them |
| JSON of the API and of `/ws` | Unchanged. No new category is sent |
| An older Sowel, this box | The new bindings use the categories `power`, `energy`, `battery`, `humidity` and `light_color_temp`, which every Sowel that attaches a box knows |
| A Sowel with the merged categories, this box | It receives the names of before and translates them |
| `opening_state` | Read by the interface as the state of a gate or a cover; never sent, never stored |

The virtual `state` of a gate and `cover_state` of a pool cover have no device behind them. Sowel's
mirror skips a binding without a `deviceId` and derives its own, so these two categories never
reach a Sowel, whatever they are called. The other names Sowel merges (`pool_*`, `*_battery_level`,
`*_session_energy`, `*_wake`) are given by no device of the box and stored nowhere: there is nothing to
translate. The on/off names have been read since spec 121.

## Requirements

### R1: the table

`crates/core/src/equipments/contracts.rs` holds the twenty-one types with rules. Each has its roles
(alias, categories of the readings and of the orders, the keys that say the role when the category
does not), what it takes besides them, and which part of a device it takes: the whole, one output of a
relay, one channel. The binding plan, the recognition and the form all read it.

A test writes it as `ui/src/lib/equipment-contracts.json` and fails when the two differ.

### R2: nothing moves when the table arrives

The plans of spec 123 (every example device, type and channel) are taken before the change and
compared after it. The keys that no device of the box has ever given leave with the old tables (`R1` to
`R4` elsewhere than on a gate, `on`, `power1` to `power4`, `shutter1_*`, `target_position`,
`valve_toggle`, the `pool_*` categories): an example made by hand with such keys on a thermostat, a heater
and a water heater is the only one that changes.

### R3: what a new equipment gains

| Types | Added |
| ----- | ----- |
| The three lights, `switch`, `heater`, `water_valve`, `pool_pump`, `vmc` | `power`, `energy` (a heater: from a meter, see 3) |
| `thermostat` | `energy`, `humidity`, `battery` |
| `shutter`, `awning` | `battery` |
| `appliance` | `power` |
| `light_color` | the readings of the colour temperature and of the colour, whose orders were already bound |
| `main_energy_meter`, `energy_production_meter` | `voltage`, `current` |

1. A reading keeps its device's key as alias, as Sowel.
2. On a relay with several outputs, the power and energy count all of them. No equipment on one output
   takes them; a ventilation that holds both outputs does.
3. A heater does not take what its own relay measures: the relay drives the pilot wire, the radiator draws
   elsewhere. It takes the readings of a meter added to it.
4. On a type whose job is not to measure (the lights, `heater`, `water_valve`, `pool_pump`, `vmc`, and the
   `energy` of a `thermostat`), the form and the missing bindings leave out the power and energy of a
   device when another equipment reads either of them: the same consumption would count twice.
   The "Set up" proposal of a paired device does not look at the other equipments: it is offered for a
   device that none uses.
5. An existing equipment changes only when its owner accepts the missing bindings on its page.

An order that has a category is told by it, no longer by its key, unless it is an on/off: the `state` of a
shutter's module was bound as the command of a heater, a water heater or a water valve made on it.

Points 3 to 5 and this rule are Sowel's (its lot 3).

`voltage` and `current` stay by hand on the other types. The box records 32 series in all (D145): two
more on each plug would push out a temperature. Sowel has no such bound.

### R4: a counter is never erased to make room

The box counts the energy of 5 equipments (D121), and their totals are kept nowhere else: `energy` is not in
the history.

1. An equipment that is counted stays counted, whatever is made, changed or started after it. A main
   meter no longer takes the place of another meter (it did since D121).
2. The types that gain an `energy` beside their job (the lights, `switch`, `heater`, `water_valve`,
   `pool_pump`, `vmc`, `thermostat`) leave two places free, for the main meter and the production meter: a home has one of
   each at most. A place taken by one of them is no longer kept. A `water_heater`, an `appliance` and an
   `energy_meter` take any free place, as before. A plug that an older release counts keeps its place and its
   totals, even when four or five of them hold the places.
3. An equipment without a place keeps its bindings and its live values. Its page shows no total (hour, day,
   month, year), without saying why; the box's log says it. It takes the next place that is free
   for it, at 0.

The first start after the update changes no counter and writes nothing.

### R5: `opening_state` is understood

The interface reads the state of a gate under the category of today or under `opening_state`, and
compares its words without case. A door's end-state word may carry the category too, on both sides. The
state of a pool cover is read by no screen: they draw it from the position.

### R6: held to Sowel

`tests/sowel_contract.rs` compares each role with Sowel's role of the same type and name: the categories
it reads and accepts must be Sowel's, once the former names are translated. A role of Sowel's that the
box does not have, and one that differs, is a row of `docs/sowel-subset.md` with its reason.

## Living spec delta

### docs/living-spec/README.md

- Changed: what each type binds, in the equipments paragraph; the 5 energy places; the form's rules
  come from the core's table.

### No longer true

- `docs/architecture.md`, `docs/design-system.md`, `docs/sowel-subset.md`: where the binding rules live.

## Acceptance criteria

- [x] AC1: the table is the only one; the interface's file is equal to it, by a test.
- [x] AC2: the plans of before and after the table are equal, the three lines of R2 excepted.
- [x] AC3: every binding planned before R3 is still planned after it, under the same alias, but the motor's
  order of a shutter module on a heater, a water heater or a water valve.
- [x] AC4: a relay with two outputs gives its power to no single-output equipment, on both sides.
- [x] AC5: with five equipments counted, whatever their types, a sixth meter waits: at the first start on an
  older file, when it is made and at a later change. The five totals and the file do not change.
  The same for four or five plugs and no meter of the house, then at a change and at the next restart.
- [x] AC6: a gate reads the same with `opening_state` as with `gate_state`, and a door binds its word under both.
- [x] AC7: a category changed in a contract makes the contract test fail.
- [x] AC8: the firmware and the interface stay within their budgets; the figures are in the plan.
- [x] AC9: a heater on a relay has no power; a light on a relay that a meter reads has none either.
- [x] AC10: a fourth plug or light waits while there is no main and no production meter; both find a place.
