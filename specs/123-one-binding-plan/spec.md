# Spec 123: one binding plan, proved on both sides

## Context

Issue #240, first part (the reading side is the second, with Sowel's `ofMeter`). What an equipment
type may bind, and under which alias, is written twice: in the core (`equipments/rules.rs`,
`equipments/propose.rs`, for "Set up") and in the interface (`bindingUtils.ts`,
`lib/binding-candidates.ts`, for the form, "Change device" and the missing bindings). No test
compares them and they differ. Sowel settled the same defect with its spec 267 (commit 2285891f):
the plan of the form is the reference.

## Goals

1. For a device, a type and a channel, "Set up" and the form give the same bindings.
2. A rule changed on one side only makes a test fail.

## Out of scope

- One plan computed by the box and asked by the interface: the form needs the channels, the counts
  and the plan of several devices at each tick, one request each on the box. Two implementations
  held to one file of examples cost no request and no memory.
- One way to find a reading or an order (the second part of #240), `ofMeter`.
- "Change device" in one transaction (Sowel's `PUT .../devices`).
- `POST /equipments` with `deviceIds` (`home/equipment_ops.rs`), which binds by its own rule: no
  screen uses it. Sowel moved it to the plan in its spec 267; a line of the roadmap's inbox.
- A new equipment type; a change to a stored binding: none is renamed, moved or removed.

## Requirements

### R1: the file of examples

`crates/core/tests/fixtures/binding-plans.json`, read by a Rust test and by a Vitest test:

- `rules`: for each type with rules, each data category and order key it may bind, and the alias
  each category and key takes;
- `plans`: for each device of the examples and each type with rules, and each channel when there are
  several, the data and orders bound, in order, as `[key, alias]`. The devices: every device of
  `scenarios/`, once paired, and hand-made ones for the cases no scenario has (a two-output relay
  with metering, a two-channel dimmer, a door with its end-state word, a gate with a contact, a
  thermostat, a valve, more than 8 data, an alias past 32 characters).

Each side fails on any difference, names the device, the type and the key, and fails when a type
with rules has no example. The file is written by the Rust test only, on an explicit variable.

### R2: the same plan in the core

The core follows the interface's path: the channels (`computeBindingCandidates`) for the types that
have them, the key rules for the others, one output for a heater, a water heater and a valve (D148).
The differences found before the change, and the choice made for each, are in the table below.

### R3: what does not change

The type proposed for a device (spec 118), the names (`L1`, `L2`) and the answer's shape. An
equipment that exists. A device its type can take nothing from gets no proposal, never an empty one.

## Differences found

Measured on 24 devices (16 of the scenarios, 8 made) and 21 types before any rule changed. What a type
may bind is the same on both sides; one table of aliases and the way of planning differ. The form is
the reference, as in Sowel, except where Sowel says otherwise.

| # | Difference | Real for "Set up"? | Choice |
| - | ---------- | ------------------ | ------ |
| 1 | A colour light: the core also binds the readings of its colour and colour temperature | Yes | The form's, as Sowel: the orders only. No screen reads these two |
| 2 | A water heater on one output of a metering relay with two: the form also binds the power and energy | Yes | The core's, as Sowel: the output alone. The module counts both outputs, each heater would show the other's watts. Amends D148 for the water heater; a heater keeps its other readings, on both sides |
| 3 | Aliases of `pool_water_temperature`, `pool_temperature_setpoint`, `set_pool_temperature_setpoint`: missing in the interface | No device | The core's, as Sowel |
| 4 | A dimmer or a colour light with several outputs: one proposal, one channel per output in the form | Possible | The plan of a channel is the same on both sides; "Set up" still proposes the first |
| 5 | The types by channel (shutter, awning, door, covers, gate, ventilation, pump, lights, switch) planned by key in the core: too much on some devices, nothing on a gate or a ventilation | No: these types are not proposed for these devices | The form's channels, as Sowel |

Not taken from Sowel: a brightness per channel (`brightness_l1`), an order of a heater under any
name, a yes/no reading without category: no device of the box gives them.

## Living spec delta

### docs/living-spec/README.md

- Changed: "Set up" and the form follow the same rules, held by one file of examples.

### No longer true

- `docs/sowel-subset.md`, `docs/architecture.md`: where the binding rules live and what holds them
  together.

## Acceptance criteria

- [x] The two sides read the same file; one entry changed on either side makes a test fail (tried).
- [x] The interface's plans recorded before the change pass unchanged after it, except the
      differences of the table.
- [x] No growth of the interface's bundle past its budgets; the firmware within its budget.
