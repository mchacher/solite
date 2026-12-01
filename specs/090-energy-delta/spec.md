# Spec 090: Energy, increment 086a: the metering data as Sowel's

## Context

First increment of the energy design, [spec 086](../086-energy/spec.md) (kept for a later build,
nothing of it built until this one). Its R1 and its 086a living spec delta are copied here and
**checked on 2026-12-01 against today's code** (`crates/core/src/radio/measures.rs`,
`devices/{catalog,registry,persist}.rs`, `equipments/status.rs`, `history/mod.rs`,
`crates/core/tests/sowel_contract.rs`, `crates/sim`) **and against Sowel's `origin/main`**
(`cb595679`: `src/shared/types.ts`, `src/shared/constants.ts`, `ui/src/lib/energy-meter-display.ts`,
`ElectricalMeteringPanel.tsx`) **and its Zigbee2MQTT plugin's `origin/main`** (`f2c78fa`:
`src/energy-counter.ts`, `src/z2m-parser.ts`). `types.ts` wins.

The problem. On the box `energy` is the meter's counter in kWh, rounded to 10 Wh. In Sowel
`energy` (category `energy`) is the **Wh used since the previous report**, an additive delta that
its history writer adds up; the counter is another data, `energy_total` (category `generic`).
A Sowel that read the box's `energy` today (the attachment, a recipe, a dashboard tile) would sum
counters. The user agreed on 2026-12-01 (spec 086, "Decided with the user") that 086a changes what
`energy` means on the box, before anything on Sowel's side reads the box. The mains voltage and
the power factor, which the same Electrical Measurement cluster carries, are not read; Sowel's
`ElectricalMeteringPanel` (086b) shows them.

## Goals

1. A device with a Metering counter has `energy` (Wh since its previous report) and `energy_total`
   (the counter, kWh), with the rules of Sowel's plugin (`energy-counter.ts`).
2. A device whose Electrical Measurement cluster reports them gets `voltage` (V) and
   `power_factor`.
3. The meters report at a pace that lets Sowel's stale windows judge them (086's table).
4. Nothing else changes: the 24 h history, the memory ceilings, the saves' cadence.

## Out of scope

The counters of a meter, the half-hour log, the energy routes and page, the tariff, power-only
meters, the timed action (086b to 086g). No interface change: Sowel's two panels come with 086b;
an equipment shows its `energy` as the last delta, as in Sowel. The frequency is not read.

## Corrections to spec 086's R1 (checked against the code)

1. **The contract test does not know data names.** `sowel_contract.rs` checks the *categories*
   of `catalog::all_data()` against `DataCategory`, and the first column of the tables of
   `docs/sowel-subset.md`. `energy_total` and `power_factor` are `generic`, already listed: the
   test cannot "know" them. What it gets: the subset rows reworded, and a new test of the data
   names and their categories against the plugin's (R6).
2. **The scale read holds 4 attributes** (`MAX_READ_ATTRIBUTES`, `commands.rs`); the Electrical
   Measurement scale already uses all 4 (power and current, multiplier and divisor). The voltage's
   `0x0600` and `0x0601` make 6: the bound rises to 6 and `Scale.electrical` gets a third ratio.
3. **Data are made per cluster, not per attribute.** `reporting_configured` adds every data of a
   cluster whether or not the device accepted each attribute (a plug without RMSCurrent already has
   an empty `current`). 086's "a device that has no RMSVoltage: no data" needs a per-attribute
   answer that is not plumbed. Instead `voltage` and `power_factor` are **added at the first valid
   reading**, the way `tamper` and `battery_low` are (spec 009, R4.5; `measures_with` and
   `add_data`). Their reporting is still set at pairing.
4. **The stored data is converted at the device's first counter report, not at load.** A new data
   needs a random id and `Devices::from_list` has no random source; `apply_values` also matches the
   readings file by key, so converting at load would put an old kWh `energy` value on the new Wh
   data. At the first counter report after the update `measures_with` has a random source, and the
   stored kWh `energy` is still the baseline. The converted `energy` keeps its id, so the bindings
   of equipments (alias `energy`) stay valid and get Sowel's meaning.
5. **The radio's measure kinds.** `decode_scaled` makes the counter `energy_total` (kWh, 3
   decimals); the Wh delta is made by the registry, which holds the baseline (it is the stored
   `energy_total`). The mains voltage is a new kind `mains_voltage`: the battery's `voltage` kind
   (V, `device_value` in mV) stays. Both map to the data key `voltage`, told apart by the data's
   unit (R4).
6. **`energy` has no sub-Wh precision.** 086 says 3 decimals of Wh; with `energy_total` kept at 3
   decimals of kWh (1 Wh) the delta between two stored counters is a whole number of Wh, and the
   sum of the deltas over any span equals the counter's difference to the Wh (no drift: the
   baseline is the rounded stored value).
7. **The simulated radio is `crates/sim`** (`devices.rs`, `ncp.rs`, `scenario.rs`), not
   `firmware/src/simulated.rs`, which does not know the plug.
8. **A power cut and the saves of spec 085.** `energy_total` is a number, so it is written at
   most hourly: after a power cut the baseline can be up to 60 minutes old, and the first report
   credits the Wh of those minutes again. Nothing on the box sums the deltas in 086a, so nothing
   is counted twice here; 086b's counters keep their own accounted value (R2 of 086). It is said in
   the living spec (R7).
9. Checked and **true as 086 says it**: the reporting settings today (power and current 10 s to
   300 s, counter 60 s to 600 s, change 1), the stale windows (`equipments/status.rs` already
   holds Sowel's: power 2 min, energy 10 min, voltage and current 5 min; the electrical categories
   are not judged yet), the 24 h history's selection (`history::recorded`: neither `energy`,
   `energy_total`, `voltage` nor `power_factor` is recorded), the plugin's rules and `MAX_DELTA_WH`,
   `generic` for `energy_total` and `power_factor`, the panel's reading of `power_factor` (a number
   of 0 to 1 under that alias).

## Requirements

### R1: The counter and its delta (core, `radio/measures.rs`, `devices/registry.rs`, `catalog.rs`)

- A device that has the Metering cluster has two data, in this order after `power`:
  `energy` (type `number`, category `energy`, unit `Wh`): the Wh since its previous report, never
  negative; `energy_total` (type `number`, category `generic`, unit `kWh`): the counter, scaled by
  the device's multiplier and divisor, rounded to 3 decimals (1 Wh; today 2 decimals).
- The rules are `energy-counter.ts`'s, in `Devices::measures_with`, when a `energy_total` measure
  arrives. The baseline is the data's stored value:
  - none yet (the first report ever): `energy` 0, the baseline is set;
  - counter below the baseline: `energy` 0, the baseline is set again, `log::warn!`;
  - difference above `MAX_DELTA_WH` = 10,000 Wh: the same, `log::warn!`; exactly 10,000 is credited;
  - otherwise `energy` = `round((counter − baseline) × 1000)` Wh.
- `energy_total` is set first, then `energy`: both go to the `updated` callback in that order (two
  `equipment.data.changed` events for a bound equipment). Both are numbers (measures of spec 085).
- The Wh used while the box was off are credited once, at the first report after the start (the
  stored `energy_total` is the baseline).

### R2: Stored devices are converted (core, `devices/registry.rs`)

At the first counter report of a device whose stored data has `energy` with the unit `kWh` (a
device paired before this spec):

- the data keeps its id and becomes `energy` (category `energy`, unit `Wh`, value 0); a data
  `energy_total` (kWh) is added with the old value as its value; then R1 runs. The Wh since that
  value are credited once. The old value was rounded to 10 Wh, so **at this conversion report only**
  a counter below the stored value by at most 10 Wh gives `energy` 0 with no warning (R1's "goes
  back" rule applies beyond that);
- `devices.json` is marked changed (written once);
- **a device already at `MAX_DATA` (8) data** has no room for a second data: its `energy` is
  converted in place into `energy_total` (same id, so a binding follows the counter; category
  `generic`, unit `kWh`) and it has no Wh `energy`; one `log::warn!`.

Until its first report after the update, an already-paired plug shows its kWh counter as `energy`
(the window is said in the living spec).

### R3: Voltage and power factor (core, `radio/measures.rs`, `devices/`)

- Electrical Measurement RMSVoltage `0x0505` (uint16) with the multiplier `0x0600` and the divisor
  `0x0601` (read with the power and current ones: 6 attributes, bound `MAX_READ_ATTRIBUTES` = 6;
  absent counts as 1, as the others): kind `mains_voltage`, volts to 1 decimal; `0xFFFF` or above
  500 V is no measure; 0 to 500.0 V inclusive is valid.
- PowerFactor `0x0510` (int8, a percentage): kind `power_factor`, `raw / 100`, 2 decimals, −1 to 1;
  `0x80` or beyond ±100 is no measure.
- The data are added at the first valid reading (correction 3; a device at 8 data: not added, one
  `log::warn!`, as `add_data` does): `voltage` (category
  `voltage`, unit `V`, 1 decimal) and `power_factor` (category `generic`, no unit). The 8-data
  bound holds: a metering relay has `state`, `power`, `current`, `energy`, `energy_total`,
  `voltage`, `power_factor` (7).
- **One `voltage` per device.** A device with a battery voltage (`mV`, Power Configuration) and a
  mains one has the mains' only, as it gets one `power`: the first mains reading changes the
  existing `voltage` data's unit to `V` and resets its value (a definitions change, `devices.json`
  written once); a battery reading (`voltage` kind) is
  ignored while the data's unit is `V`; `add_data` keeps its first-of-a-key rule, so the battery
  cluster's setup, run later, adds no second `voltage`.
- The catalog's constant texts (`WORDS`) gain `energy_total`, `power_factor`, `Wh`, `V`; the data
  rank table (23 keys today) gains two: `energy_total` after `energy` and before `current`,
  `power_factor` after `current`; 25 keys. `voltage` keeps its place.

### R4: Reporting (core, `radio/measures.rs`, `REPORTING`)

Set at pairing; a device already paired keeps its settings until it is paired again. Each longest
silence is half of Sowel's stale window of its category.

| Data | Shortest gap | Longest silence | Change that reports | Sowel's window |
| ---- | ------------ | --------------- | ------------------- | -------------- |
| `power` (0x0B04 ActivePower, and 0x0702 InstantaneousDemand) | 10 s | 60 s (300 s today) | 1 unit | 2 min |
| `current` | 10 s | 150 s (300 s today) | 1 unit | 5 min |
| `voltage` (new) | 60 s | 150 s | 1 unit | 5 min |
| `power_factor` (new) | 60 s | 600 s | 5 (0.05) | none (`generic`) |
| counter (0x0702 Summation) | 60 s | 300 s (600 s today) | 1 unit | 10 min |

A steady meter then sends 2 to 3 reports a minute (one every 2 minutes today). **Bounds on the radio's load**: per meter at most 6 power and 6 current reports a minute (10 s gap),
1 each for the voltage, power factor and counter: 15 a minute worst case, 2 to 3 realistically (the
power and current often share a frame); a 10-meter home: 150 a minute worst case, about 30
realistically. Each frame is already bounded (`MAX_MEASURES_PER_FRAME`).

A device that does
not have an attribute refuses its record: `cluster_done` already counts a cluster set up when it
accepts at least one attribute. The 1 unit of the voltage can be 0.1 V; the shortest gap of 60 s
bounds it to one report a minute.

### R5: What stays (said, tested)

The 24 h history still leaves `energy`, `energy_total`, `voltage` and `power_factor` out (it records
`power` and `current` by category). `memory_worst_case.rs` is unchanged (8 data a device are
already counted). The electrical categories are not yet judged stale (`is_electrical`).

### R6: The names against the plugin (test)

A new test lists, for every data a metering device gets, its key, type, category and unit. The
names are **literals** copied from Sowel's plugin (`energy-counter.ts`, `z2m-parser.ts` at
`f2c78fa`; the test's comment names the files): nothing reads the plugin at test time. The only
real check against Sowel is the category: each category must exist in the snapshot's
`DataCategory`.

### R7: What a power cut loses (said in the living spec)

`energy_total` is saved with the measures (hourly, spec 085): after a power cut the first report
credits the Wh since the saved value (up to 10,000 Wh), including up to 60 minutes of them already seen live.

## Living spec delta

### docs/living-spec/README.md

Section "Shows the measures":

- Changed: "`battery` (%), `voltage` (V), and `alarm`, `tamper`" becomes "`battery` (%), `voltage`
  (V, a battery's), `mains_voltage` (V, 1 decimal), `power_factor` (−1 to 1, 2 decimals),
  `energy_total` (kWh, 3 decimals), and `alarm`, `tamper`".
- Changed: after "a hue or saturation of 255", add "a mains voltage of 0xFFFF or above 500 V, a
  power factor of 0x80 or beyond ±100".

Section "Keeps devices, in Sowel's format":

- Changed: "`battery` (%), `voltage` (mV), and for a metering plug `power` (W, Electrical
  Measurement `0x0B04` ActivePower, else Metering `0x0702` InstantaneousDemand; one `power` when a
  device has both), `energy` (kWh, Metering CurrentSummationDelivered) and `current` (A, Electrical
  Measurement RMSCurrent)" becomes "`battery` (%), `voltage` (mV, a battery's; V, the mains', see
  below), and for a metering plug `power` (W, ... unchanged ...), `energy` (Wh used since the
  previous report, never negative), `energy_total` (kWh, the Metering `0x0702`
  CurrentSummationDelivered counter), `current` (A, Electrical Measurement RMSCurrent), and, when
  the device reports them, `voltage` (V, RMSVoltage `0x0505`) and `power_factor` (PowerFactor
  `0x0510`, no unit)". Sowel's names (its Zigbee2MQTT plugin): `energy` has the category `energy`,
  `energy_total` and `power_factor` `generic`.
- Changed: "Power is a whole number of W, energy and current have 2 decimals. The mains voltage is
  not a data." becomes "Power is a whole number of W, current has 2 decimals, `energy_total` 3
  (1 Wh), `voltage` 1, `power_factor` 2."
- New, after it: "The first counter report of a device sets its baseline and gives `energy` 0; a
  counter that goes back, or a jump above 10,000 Wh, gives 0 and sets the baseline again (a log
  line); otherwise `energy` is the Wh since the previous report. The baseline is the saved
  `energy_total`, so the Wh used while the box was off are credited at the first report after the
  start; after a power cut that can include up to 60 minutes of Wh already seen (the measures are
  saved every 60 minutes; up to 10,000 Wh are credited). A device paired before gets this at its first counter report: its
  `energy` (kWh) becomes `energy` (Wh) with the same id, and `energy_total` is added with the old
  value. `voltage` and `power_factor` are added at the first valid reading, so a device that does
  not report them has none; a device with a battery voltage and a mains voltage has the mains'
  only."
- New: "A plug paired before this version shows its kWh counter as `energy` until its first report
  after the update, and keeps its old reporting pace and no `voltage` until it is paired again; a
  device with 8 data has its `energy` turned into `energy_total` and no Wh `energy`."
- New: the reporting table of R4 (a sentence: "A meter's power is reported at least every 60 s, its
  current and voltage every 150 s, its power factor every 600 s and its counter every 300 s, on a
  change of 1 unit (5 for the power factor), at most every 10 s (60 s for the voltage, the power
  factor and the counter); a device paired earlier keeps its settings until paired again.").

Section "Keeps the last 24 hours of the numeric data":

- Changed: "Booleans, texts and the cumulative `energy`, `battery`, `voltage` and
  `shutter_position` are not recorded." becomes "Booleans, texts, `energy` (the Wh delta),
  `energy_total`, `power_factor`, `battery`, `voltage` and `shutter_position` are not recorded."

Section "Runs without the dongle" (the shipped simulated devices table):

- Changed, the `plug` row: "a report takes `light_state`, `power` (W), `current` (A) and `energy`
  (kWh)" becomes "a report takes `light_state`, `power` (W), `current` (A), `voltage` (V, 0 to
  500), `power_factor` (−1 to 1) and `energy` (kWh, the counter)"; "answers the reads of the scale
  (power divisor 10, current and energy divisor 1000, multipliers 1)" gains "voltage divisor 10".

Section "Organises the home in zones and equipments" (~line 783):

- Changed: "`power`, `energy` and its water temperature" (the `water_heater`'s bindings) gains
  "(`energy` is the Wh since the previous report, as in Sowel)".

### docs/roadmap.html

- The Energy row's note gains one sentence: a plug paired before 086a shows its kWh counter as
  `energy` until its first report after the update, and keeps its old reporting pace and no voltage
  until paired again.

### docs/sowel-subset.md (the data categories table)

- `voltage`: "Power configuration cluster (0x0001), battery voltage" becomes "Power configuration
  cluster (0x0001), a battery's voltage in mV; Electrical Measurement cluster (0x0B04) RMSVoltage,
  the mains' in V (one `voltage` per device, the mains' when it has both)".
- `energy`: "Metering cluster (0x0702) CurrentSummationDelivered, in kWh" becomes "The Wh used since
  the previous report, made from the Metering cluster (0x0702) CurrentSummationDelivered as Sowel's
  Zigbee2MQTT plugin does (`MAX_DELTA_WH` 10,000)".
- `generic`: "IAS zone flags (`tamper`, `battery_low`)" becomes "IAS zone flags (`tamper`,
  `battery_low`), `energy_total` (the Metering counter, kWh) and `power_factor` (PowerFactor
  `0x0510`, 0 to 1)".

### docs/decisions.md

- D117 (next free number for this spec; written when the code merges, not now): "Energy 086a: the
  box's `energy` is Sowel's Wh delta, the counter is `energy_total`; voltage and power factor added
  at the first reading". It cites 086's agreed point.

### No longer true

Searched in `docs/`, `README.md`, `inputs/`, the code's comments:

- living-spec README, "Keeps devices": the sentence on `voltage` (mV), `energy` (kWh), "energy and
  current have 2 decimals" and "The mains voltage is not a data" (above).
- living-spec README, "Shows the measures": `voltage` (V) as the only voltage; "energy 12.34 kWh"
  in the host's lines is now `energy_total 12.34 kWh` (the `--sim` plug scenario's test).
- living-spec README, "Keeps the last 24 hours": "the cumulative `energy`" (above).
- living-spec README, "Runs without the dongle", the `plug` row (above).
- `docs/sowel-subset.md`: the `voltage`, `energy` and `generic` rows (above).
- living-spec README ~783, the `water_heater`'s `energy` binding (above): now a Wh delta.
- `ui/src/lib/format.ts` (`formatEnergy`, the `Wh` and `kWh` cases of the unit switch, ~385-392):
  unchanged and still right, it formats by the data's unit; a bound energy tile now shows a Wh
  delta instead of the counter: the change the user agreed (086's "Decided with the user").
  `scenarios/dashboard.json:28` keeps its `energy` field (the counter, the scenario's input); the
  dashboard demo's plug tile shows the delta.
- Moved test expectations: `crates/core/tests/measures.rs:309` (`energy`, 123.46 kWh, becomes
  `energy_total`, 123.457), `crates/core/tests/devices.rs:144` (`("energy", "energy", Some("kWh"))`
  becomes Wh, with the `energy_total` row) and `:229` (the key list gains `energy_total`; the test's
  name at `:218`), `crates/sim/tests/devices.rs:305` (`energy 12.34 kWh` becomes
  `energy_total 12.34 kWh`).
- Code comments: `catalog.rs` ("A device with both clusters gets one `power`", the `ENERGY` spec),
  `history/mod.rs` ("less the cumulative `energy`"), `measures.rs` (the module's "Metering (energy,
  demand)" stays; `MAX_READ_ATTRIBUTES`'s "up to four"; `scale_attributes`'s "At most four"),
  `crates/sim/src/devices.rs` ("Kilowatt-hours, `plug` only", `PLUG_SCALE`).
- Left as they are: `docs/release-notes.md:147, 172` (history of released versions); the roadmap's
  note "Outside Solite's scope ... energy" (revised by the session with the roadmap row, not by a
  future-tense line here); decision D94's "without the cumulative `energy`" (stays true of the means).
- Nothing in `docs/architecture.md`, `docs/memory-budget.md`, `docs/design-system.md` (no new bound,
  no interface).

## Acceptance criteria

- [x] A counter that reads 1.000, 1.004, 1.010 kWh gives `energy` 0, 4, 6 Wh and `energy_total`
      1, 1.004, 1.01; over a simulated hour the deltas sum to the counter's difference.
- [x] The same across a restart (devices and readings saved, loaded): the Wh between the last
      saved report and the first after the start are credited once.
- [x] A device stored with `energy` 12.34 kWh: after its first report `energy` is in Wh with the
      same id, `energy_total` is within 10 Wh of 12.34 (or above), `devices.json` was marked changed once.
- [x] The simulated plug's page (`GET /api/v1/devices`) shows `voltage` 230.4 V and `power_factor`
      0.98.
- [x] `sowel_contract.rs` passes with the three subset rows reworded; the new names test passes.
- [x] The existing tests of `power`, `current`, the plug scenario and `memory_worst_case.rs` pass,
      the last unchanged.
- [x] Validate command green (`sh scripts/validate.sh --pre-merge`).

## Edge cases

- A counter that goes back or jumps above 10,000 Wh: `energy` 0, baseline set again, a warning
  (R1). A counter equal to the baseline: `energy` 0, `lastUpdated` moves.
- A device whose first report is the conversion's: the credit is at most the Wh since the old saved
  value, to the 10 Wh it was rounded to.
- The scale of the Metering or Electrical cluster not known yet: the value is dropped and the scale
  asked, as today (the counter is not published before).
- A device without RMSVoltage or PowerFactor (or one that refused the record): no data, nothing to
  retry. An invalid reading (`0xFFFF`, `0x80`) adds no data.
- A device at 8 data: `voltage` and `power_factor` are not added (a warning, as today); its
  `energy` is converted in place into `energy_total` (R2).
- A counter 5 Wh below the stored kWh value at the conversion report: 0 Wh, no warning; 15 Wh
  below: 0 Wh and a warning.
- A crash between the write of `devices.json` (converted) and that of `device-values.json`
  (still the old kWh `energy` value, matched by key onto the Wh `energy`): accepted. At the next
  start `energy` shows that kWh figure as Wh until the next report; `energy_total` is the converted
  baseline, so the next report gives a plain delta, or 0 Wh with a warning if the baseline is
  above the counter. Nothing sums the Wh in 086a.
- A device with a battery voltage and a mains one: one `voltage`, the mains' in V (R3).
- Two reports of the same counter (a duplicate frame): the second gives 0.
- The old readings file with `energy` in kWh and a device not yet converted: both are the old
  shape, nothing is mixed (R2 converts at the first report, after both are loaded).
- The window before the first report: a plug paired before shows its kWh counter as `energy`.
- A device paired before keeps its settings (the old reporting pace, no voltage): until paired again.

## Sowel contract

Mirrored, a subset: the data names of Sowel's Zigbee2MQTT plugin (`energy` in Wh, `energy_total`,
`voltage`, `power_factor`, `src/energy-counter.ts`, `src/z2m-parser.ts` at `f2c78fa`), their
categories (`src/shared/types.ts` `DataCategory`: `energy`, `voltage`, `generic`; `src/shared/constants.ts`
`PROPERTY_TO_CATEGORY`: `voltage` is `voltage`, `power_factor` has no entry, so `generic`), the
stale windows (`STREAMING_TIMEOUT_MS`, already in `equipments/status.rs`) and the panel's reading
of `power_factor` (`ui/src/lib/energy-meter-display.ts`, `pickPowerFactor`: a number under the alias
`power_factor` or `pf`, no unit). No new category, route or field: the snapshot `contract/sowel-snapshot.json`
is unchanged.

Differences, each in the subset doc: `energy_total` has 3 decimals of kWh where the plugin passes the
counter through (the box's baseline is the rounded value, no drift); `voltage` and `power_factor`
exist only after a first valid reading; the data are made from the standard clusters, not from
Zigbee2MQTT's exposes. A power factor from Sowel's PJ-1203A handler is in `%` there; the box's is a
number of 0 to 1, which is what the panel formats.

## Decided in autonomy

- The corrections above (the user delegated the checks to the session; each follows from the code).
- Add `voltage` and `power_factor` at the first valid reading rather than plumbing per-attribute
  refusals through the setup (smaller, and a pattern the code already has).
- Convert a stored device at its first counter report (needs a random id; avoids the readings
  file's key match), keep the `energy` data's id for the bindings.
- Plausible mains voltage 0 to 500 V; a power factor outside ±1 is dropped.
- A device already at 8 data: its `energy` becomes `energy_total` in place (same id), no Wh
  `energy`, one warning (the review's Q1).
- Accepted (the review's Q2): an already-paired plug shows kWh `energy` until its first report after
  the update and keeps the old pace and no voltage until paired again; said in the living spec and
  the roadmap Energy row.
- At the conversion report only, a counter at most 10 Wh below the stored value is 0 Wh without a
  warning (the old value was rounded to 10 Wh).
- The crash between the two files is an accepted edge (0 Wh at worst, with a warning).
- D117 for the decision, written at merge.

## How the user will check it

On the Mac, no box. The shipped `scenarios/plug.json` gains `voltage` and `power_factor` in its
reports and keeps the counter's reports (12.34, 12.36, 12.37 kWh).

1. `cargo run -p solite-host -- --sim scenarios/plug.json --serve --speed 10`, then `curl` the
   devices (with the home's password) after the reports: the plug has `energy` (Wh, the delta
   between two counter reports: 20 then 10 Wh), `energy_total` (kWh), `voltage` 230.4 V,
   `power_factor` 0.98; the console shows `energy_total ...`, `mains_voltage 230.4 V`,
   `power_factor 0.98`.
2. Stop the host with Ctrl-C: a stop writes every unsaved reading (the saver writes at a stop,
   `engine/saver.rs`, living spec "Keeps devices"; the host saves before it exits,
   `crates/host/src/main.rs`), so `energy_total` 12.37 is on disk.
3. Start it again on the same data directory with the second file `scenarios/plug-restart.json`
   (same plug, first counter report 12.50 kWh): the first report after the start gives `energy`
   130 Wh, credited once. A second run of the first file would not show a credit (its counters
   restart below the saved one: 0 Wh and a warning); that is why the second file exists.

Not on the box: a real plug's figures against its own display come with 086b's box session.
