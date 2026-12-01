# Spec 085: Save less what comes back by itself

## Context

Step 1 of the save plan approved by the user on 2026-12-01 (`inputs/note-sauvegardes.md`, from a
study of the save strategy and technique). On the box a save costs about 1 s and rewrites about 10
flash sectors, 9 of them the FAT's directory and allocation table, whatever the file's size
(specs 082 and 083). In steady running the box saves up to 288 times a day: `device-values.json`
every 10 minutes because any message marks the readings (`crates/core/src/devices/registry.rs:634`),
`recipe-state.json` every 10 minutes because any recipe log line marks it
(`crates/core/src/recipes/mod.rs:892`). Each save rewrites in place the sector that lists every
file: a power cut at that moment can lose the whole home (the study's main finding, read in the
code, not reproduced). Fewer saves of data that comes back by itself is the first, risk-free step.

## Goals

1. A device's **states** (a data whose type is `boolean`, `enum`, `text` or `json`: on/off, contact,
   presence, leak, smoke, an action, a colour; and the device's status) are saved at most 10 minutes
   after they change (10 minutes after the last readings write, or at the next tick if that write
   is older), as today.
2. Its **measures** (a data typed `number`: temperature, humidity, power, battery, brightness,
   colour temperature, position, setpoint) and its last seen are saved at most every 60 minutes,
   unless a states write carries them earlier.
3. The recipes' state and logs (`recipe-state.json`) are saved at most every 60 minutes when changed.
4. Definitions (2 s after a change), the stop, the flush, the update and the last rung: unchanged.
5. In steady running with nothing changing state, the box writes about 2 files an hour instead of 12.

## Out of scope

- The way files are written (steps 3 to 5 of the plan), the format of the files.
- Not formatting an unreadable partition (step 2, its own spec).

## Requirements

### R1: Two kinds of readings (core, `devices/registry.rs`)

The registry's single `values` flag becomes two: `states` (set when a data whose `type` is not
`number` changes value, or a device's status changes) and `measures` (set when a numeric data is
updated, or `lastSeen` moves). A value received equal to the stored one sets no `states` (its
`lastSeen` still moves: `measures`). The three `set_value` sites of `measures_with` set the flag of
the data's kind; `mark_seen` sets `measures`; `refresh_status` sets `states`.

The other paths that mark the readings today:

- the 1970 times dropped at load (`from_list`, `apply_values`) and the clock jump
  (`shift_before_clock`): `measures`;
- `mark_values_changed` becomes `mark_states_changed` and `mark_measures_changed`; its callers (the
  measuring image `firmware/src/simulated.rs`, the tests) take the one that fits.

### R2: When `device-values.json` is written (core, `engine/saver.rs`, `devices/persist.rs`)

Due when `states` is set and 10 minutes passed since the last readings write
(`STATE_WRITE_INTERVAL_MS`, 10 min, today's `VALUE_WRITE_INTERVAL_MS`), or when `measures` is set and
60 minutes passed (`MEASURE_WRITE_INTERVAL_MS`, 60 min). A write carries all readings and clears both
flags. A `devices.json` write (a definition) still counts as a readings write. Stop, flush, the last
rung and `devices_only`: as today (any flag set → written).

- A failed write puts back exactly the flags it cleared (`WritePolicy` keeps them beside `before`).
- The retry backoff's cap stays 10 minutes (`STATE_WRITE_INTERVAL_MS`).
- The single-file path (`WritePolicy::due` / `failed`) applies the same two-interval rule.
- The clock's gate opening restarts both intervals, as it restarts the readings' today.

### R3: When `recipe-state.json` is written

`RECIPE_STATE_INTERVAL_MS` 10 → 60 minutes; written only when changed, at a stop and at a flush, as
today (D93).

### R4: What a power cut loses (said in the living spec)

At most 10 minutes of state changes (as today), 60 minutes of measures and last-seen times (they
come back with the devices' next reports: a sensor reports at least hourly), 60 minutes of the recipes'
state and logs (no recipe reads its state back at start, D93).

## Living spec delta

### docs/living-spec/README.md

- Changed (the saves, ~lines 66-82 and the readings' file): states 10 minutes after a change,
  measures and last seen every 60 minutes, recipe state every 60 minutes; what a power cut loses.

### No longer true

- living-spec README :97-99 (the 10 minutes after the clock is set: both intervals), :411-419 (host:
  readings "every 10 minutes"; the backoff "up to 10 minutes" stays true), :1059-1063 (recipe state
  "at most every 10 minutes (6 writes an hour)").
- D110's and D93's cadences: replaced by D113 (a new decision).
- docs/architecture.md:123, :125; docs/memory-budget.md:21 ("1.2 s every 10 minutes").
- docs/roadmap.html: the K4 row's note (done rows are history, left as they are).
- Code comments: `persist.rs:1-4, 19, 48`, `saver.rs:27-31, 326`, `engine/storage.rs:19`.

## Acceptance criteria

- [x] With only numeric reports (temperatures), `device-values.json` is written once an hour.
- [x] A contact that opens 3 minutes after a readings write: `device-values.json` written 10 minutes
      after that write.
- [x] `recipe-state.json` at most once an hour in steady running.
- [ ] On the box, an hour with no state change, starting more than 60 minutes after the clock was
      set: at most 2 `flash:` lines (12 before).

## Edge cases

- A state change 50 minutes after the last readings write: the 10 minutes count from that write,
  so it is written at the next tick.
- A status that goes offline by silence: a state, 10 minutes.
- A clock jump: as today (the shifted times mark the readings, now `measures`).

## Sowel contract

None (stored files of the box).

## Decided in autonomy

Plan approved by the user; thresholds from the study (10 min states, 60 min measures and recipe
state). A data's kind is its Sowel `type` (`number` vs the rest).

## How the user will check it

The radio image of this branch flashed by USB with `--keep-storage` (the user's grant for this
run). The box at rest for an hour: its `flash:` lines (file and time) counted, before and after. Result, 2026-12-01, the Dongle Max, the radio image of this branch flashed by USB with
`--keep-storage`, the box's own home (a ZBMINIR2 relay, an SNZB-03PR2 motion sensor), one capture
from a power-on, cut at 36 minutes (the user unplugged the box): 5 `flash:` lines, the first at
boot, then `device-values.json` at 607 s, 1434 s and 2034 s, each after the motion sensor's
`occupancy` (a boolean: a state) changed; no write for its `illuminance` or `battery` (measures).
Before this spec, about 6 in 36 minutes. The window of the last criterion (an hour more than 60
minutes after the clock was set) was not reached: left unchecked. A room's occupancy changes often:
a state saved every 10 minutes when someone moves (inbox line).
