# Spec 086: Energy on the box, alone and attached to Sowel

A **design kept for a later build**, written on 2026-12-01 at the user's request. Nothing here is
built. It is cut into seven increments (086a to 086g), each of which goes through
`/solite-feature` with its own approval, branch and demo. Each choice is written with the options
weighed and one recommendation; the questions left to the user are at the end.

Sowel files read, at `origin/main` (`e706a146`, v1.92.0): `docs/technical/api-reference.md`
(Energy, History, the submeter role, `localProduction`), `src/shared/types.ts` (`EnergyPoint`,
`EnergyHistoryResponse`, `EnergyByUsageResponse`, `EnergyStatus`, `TariffConfig`, `RecipeTariff`,
`ComputedDataEntry`, `EnergyLoadProfile`, `sourceTimestamp` on the data events),
`src/energy/energy-aggregator.ts`, `tariff-classifier.ts`, `power-submeter-integrator.ts`,
`metering-nesting.ts`, `self-consumption-writer.ts`, `capacity-arbiter.ts` (its header),
`src/equipments/metering.ts`, `src/history/history-writer.ts`, `history-query.ts`,
`src/shared/history-defaults.ts`, `src/core/influx-client.ts`, `src/devices/device-manager.ts`,
`src/api/routes/energy.ts`, `src/shared/constants.ts` (`PROPERTY_TO_CATEGORY`,
`METERING_CATEGORIES`, `STREAMING_TIMEOUT_MS`), `src/shared/binding-candidates.ts`,
`ui/src/components/equipments/bindingUtils.ts` (`RELEVANT_DATA`), `ElectricalMeteringPanel.tsx`,
`ui/src/lib/energy-meter-display.ts`; and Sowel's Zigbee2MQTT plugin, `src/energy-counter.ts` and
`src/z2m-parser.ts`.

## Context

**The box today.** A metering plug gives `power` (W), `current` (A) and `energy` (the meter's
counter in kWh, Metering cluster `0x0702` CurrentSummationDelivered, rounded to 10 Wh). The mains
voltage, the power factor and the frequency, which the same Electrical Measurement cluster
(`0x0B04`) carries, are not read; the box's only `voltage` is a battery's, in mV. The 24 h
history keeps half-hour means of `power` and `current` and leaves `energy` and `voltage` out
(D94). The three meter types
(`energy_meter`, `main_energy_meter`, `energy_production_meter`) and the optional equipment fields
(`energyProfile`, `meteringParentId`, `separateSupply`, `localProduction`) are accepted and stored
untouched. Nothing sums, splits or prices energy; a script that calls `energy` gets `Not
available in Solite`. The roadmap's note of 2026-11-28 put energy outside Solite, "reached through
Sowel". This spec revisits that, on the user's request.

**Sowel.** Energy is one of its largest parts: counters per equipment (hour, day, month, year),
history per period with peak and off-peak hours (HP and HC), the split by usage with nested
submeters, production and self-consumption, dated prices, the price file, the costs page (bilan),
the capacity arbiter that shares a solar surplus between loads, electric-vehicle sessions and the
solar forecast. All of it rests on InfluxDB (every point kept 7 days, hourly sums 2 years, daily
sums 10 years) and SQLite.

**Two findings that shape the design.**

1. **The box's `energy` is not Sowel's.** In Sowel `energy` (category `energy`) is the **Wh used
   since the previous report**, an additive delta: the history writer adds them up, the hourly and
   daily tasks sum on the category. The meter's counter is another data, `energy_total` (category
   `generic`, kWh). Sowel's Zigbee2MQTT plugin makes the delta from the counter
   (`energy-counter.ts`). A Sowel that read the box's `energy` today would sum counters.
2. **Sowel already takes energy in dated half-hour windows.** A data event with `sourceTimestamp`
   is written at that time, not at arrival, and replaces a point already there (same tags, same
   time): this is how its main meter's 30-minute windows come in (`ALIGNED_WINDOW_S` = 1800, HP and
   HC prorated inside the window). A gap can therefore be filled after the fact with no new idea
   on Sowel's side.

**The box's limits.** The engine's worst case sits about 3 KB under its 1 MiB ceiling, which is
not raised (D23); the PSRAM worst case is 54 KB over on paper (`docs/memory-budget.md`). A save
costs about 1 s and rewrites about 10 flash sectors (a *sector* is the 4 KB block the flash erases
as a whole), 9 of them the file system's own tables, and a power cut during those 9 can lose every
file (the save plan of 2026-12-01, `inputs/note-sauvegardes.md`, which comes with spec 085, its
step 1). So: almost nothing in RAM, and no new save of the ordinary kind.

## Goals

1. **Alone**: the box shows what a meter used this hour, today, this month and this year, the
   last 8 days hour by hour, 26 months day by day, by usage, with peak and off-peak hours and
   their cost; a recipe knows whether the hour is off-peak. All of it in Sowel's names, routes
   and JSON.
2. **Attached**: a meter or a load of the annex gives Sowel's energy pages, by-usage split and
   arbiter the same quality as a local one: no Wh lost or counted twice when the link or either
   side stops, a gap placed in time to the half hour, live readings at the device's own pace.
3. Within the limits above: about 1.3 KB of RAM, 68 KB of flash, 50 sector writes a day, none of
   them touching the file system's tables.

## Out of scope

What Sowel has and the box does not get, with the reason. "Through Sowel" means: the annex's
meters and loads take part in it once the box is attached.

| Sowel's function | On the box | Why |
| ---------------- | ---------- | --- |
| Capacity arbiter, its journal, metrics and timeline; `energy.claim` in recipes | No; through Sowel | 2,600 lines, a journal, a learner and daily metrics; it arbitrates a solar surplus, which an annex alone seldom has |
| Production and self-consumption (`prod`, `autoconso`, `injection`) | Zero-filled, `hasProduction` false; through Sowel | Needs the grid meter's exported energy and a per-minute pairing of two meters; a production meter still has its own counters |
| Dated prices (`tariff/versions`), the contract, the price file, the fixed fee | No | The price file is a daily download; one price pair, changed by hand, is enough for a rough cost |
| Costs page (`/energy/bilan`) | 404; through Sowel | Comparisons over a year, avoided cost, the arbiter's gain |
| Electric-vehicle sessions, solar forecast and health | 404; through Sowel | Outside an annex's needs |
| Every point for 7 days, hourly sums for 2 years, daily for 10 | Half hours for 8 days, days for 26 months | Flash space and its writes |
| Sowel's energy charts (recharts) | Light SVG bars | The interface's first-load budget (170 KB) |
| `GET /equipments?role=submeter` and `powerReadingCurrent` | Not served | Needs Sowel's per-binding cadence (spec 175); to add if an energy display is pointed at a box |
| `localProduction` (a panel behind a submeter) | Stored, not applied | Splitting negative power is the production track |

## Options weighed

**Q1. Who makes the kWh: the device's counter, or an integration of power?**
(a) Integrate `power` everywhere: one code path, but it drifts (a report every 10 to 300 s), and
any stop loses energy. (b) The device's counter where there is one, an integration only for a
device that reports power alone. **Recommendation: (b), Sowel's own rule**
(`derivesEnergyFromPower`). The counter runs in the device: it survives the box's restarts, the
link's drops and lost radio frames, and makes every later question a subtraction.

**Q2. Where is the integration done when the box is attached?**
(a) Sowel sums the box's `energy` deltas as they come: a delta lost in a link drop is lost, one
replayed is counted twice. (b) The box is the only integrator and Sowel copies its half-hour
windows: nothing lost, but every energy figure in Sowel is up to 30 minutes late and coarser than
a local meter's per-minute points. (c) Sowel keeps, for each annex meter, the counter value it
has accounted for, takes the live reports as a local meter's, and after any gap credits exactly
`counter now − counter accounted`, placed in time with the box's half-hour log.
**Recommendation: (c).** The counter is the cursor: no acknowledgement, no queue on the box,
nothing to replay; a duplicate or a loss is impossible by construction.

**Q3. What does the box keep for a link loss?**
(a) Nothing: the gap's energy lands in one lump at the reconnection (what Sowel does for a local
Zigbee meter after its own restart): the day's curve and the HP/HC split are wrong, and Sowel's
plausibility cap (`MAX_DELTA_WH`, 10 kWh) drops a longer gap. (b) Every report: megabytes.
(c) The Wh of each half hour, 8 days. **Recommendation: (c)**: the half hour is Sowel's aligned
window, 8 days is Sowel's own retention of its finest points plus today, and the same log gives
the box's day view.

**Q4. Push or poll?** **Recommendation: push for the live readings, on the existing `/ws`
stream** (200 ms batches, each reading with the box's `timestamp`); **poll only for the gap**
(the history route, after a reconnection) and once an hour to compare counters. A queue of
unsent events on the box is rejected: the counter makes it useless.

**Q5. Where do the counters and the log live?**
(a) RAM only, as the 24 h history: a restart or an update empties the month. (b) JSON files
through the ordinary save: one more save every 30 minutes, each rewriting the file system's tables.
(c) One pre-allocated binary file written in place, a sector at a time, never renamed.
**Recommendation: (c)**, the technique of the save plan (its steps 3 and 4). In RAM: the open
half hour and the counters only.

**Q6. How often is it written?** Energy is a measure in spec 085's sense. **Recommendation: at
most once every 30 minutes (the user, 2026-12-01), and at a stop, a flush and before an update's restart**, when a meter moved.
A power cut then loses up to 30 minutes of *placement in time*, never energy, for a device with a
counter; up to 30 minutes of energy for a power-only device.

**Q7. Which price?** **Recommendation: Sowel's tariff route in its form before dated prices**:
the schedule and one price pair, costs computed when read at today's prices.

**Q8. The arbiter and a load in the annex.** **Recommendation: nothing of the arbiter on the
box.** A recipe that claims capacity runs on Sowel (the link's design already sends there a
recipe the box cannot run) and orders the box's equipment through its API: one request on the
local network against the arbiter's 10 s tick. What the box adds: `power` reported at least once
a minute (R1), and Sowel's timed action as a dead-man's switch (086g).

**Q9. Which electrical measures, beside the counter?** Sowel has four categories for them:
`power`, `energy`, `voltage`, `current` (`METERING_CATEGORIES`). It has **none for the power
factor and none for the frequency**: its metering panel reads the power factor from a `generic`
data whose alias is `power_factor` (or `pf`), and shows the frequency nowhere for a meter. Its
meter types bind `energy` and `power` by themselves (`RELEVANT_DATA`); a metering relay binds the
four categories (`binding-candidates.ts`); the rest is bound by hand. (a) Keep today's three.
(b) Add all that the cluster has. (c) Add what Sowel shows. **Recommendation: (c): `voltage` and
`power_factor`, not the frequency.** A device holds 8 data at most (`MAX_DATA`): a relay that
meters has `state`, `power`, `current`, `energy`, `energy_total`, `voltage` and `power_factor`,
7 of 8; the frequency would take the last place for a figure Sowel never shows.

**Q10. One `voltage` or two?** Sowel does not tell a battery's voltage from the mains' by name:
both are the key `voltage` and the category `voltage`; they differ by their unit (`mV`, `V`) and
by the device that carries them (a battery sensor, a meter). **Recommendation: the same on the
box**: `voltage` in `mV` from Power Configuration (`0x0001`), as today; `voltage` in `V` from
Electrical Measurement; a device that has both gets the mains' only, as it gets one `power`
today. No new name. Anything that must treat them apart reads the unit.

**Q11. The energy page.** (a) Sowel's page with recharts: over the first-load budget. (b) No page:
counters on the equipment pages only. (c) A page with Sowel's period selector, headline and unit
toggle, and bars drawn in SVG. **Recommendation: (c)**, in a lazy chunk.

## Requirements

### R1 (086a): the metering data as Sowel's

- A device with a Metering counter has two data, named as Sowel's Zigbee2MQTT plugin names them:
  `energy` (category `energy`, unit `Wh`, 3 decimals): the Wh since its previous report, never
  negative; and `energy_total` (category `generic`, unit `kWh`, 3 decimals): the counter, no
  longer rounded to 10 Wh.
- The rules are `energy-counter.ts`'s: the first report ever gives 0 and sets the baseline; a
  counter that goes back sets the baseline again and gives 0, with a warning; a jump above
  `MAX_DELTA_WH` (10,000 Wh) the same. The baseline is the stored `energy_total`, so the Wh used
  while the box was off are credited once, at the first report after the start.
- Stored devices are converted at load: an `energy` in `kWh` becomes `energy_total`, and `energy`
  starts at 0 Wh. `devices.json` is rewritten once.
- The 24 h history still leaves both out.
- **Voltage and power factor.** A device whose Electrical Measurement cluster has them gets
  `voltage` (category `voltage`, unit `V`, 1 decimal; RMSVoltage `0x0505` with its multiplier
  `0x0600` and divisor `0x0601`, read as the others' are) and `power_factor` (category
  `generic`, no unit, 2 decimals, −1 to 1; PowerFactor `0x0510`, a percentage). An invalid
  reading (`0xFFFF`, `0x80`) is not published. The frequency is not read. A device with a
  battery voltage and a mains voltage has the mains' (Q10).
- **Reporting**, set at pairing, each longest silence at half of Sowel's stale window for its
  category (`STREAMING_TIMEOUT_MS`), so one lost report never marks a meter stale once the meter
  types are judged:

  | Data | Shortest gap | Longest silence | Change that reports | Sowel's window |
  | ---- | ------------ | --------------- | ------------------- | -------------- |
  | `power` | 10 s | 60 s (300 s today) | 1 unit of the device | 2 min |
  | `current` | 10 s | 150 s (300 s today) | 1 unit | 5 min |
  | `voltage` | 60 s | 150 s | 1 unit | 5 min |
  | `power_factor` | 60 s | 600 s | 5 (0.05) | none (`generic`) |
  | counter (`energy_total`) | 60 s | 300 s (600 s today) | 1 unit | 10 min |

  A steady meter then sends 2 to 3 reports a minute (one every 2 minutes today): 3,000 to 4,000
  a day, to measure on a real plug. A device already paired keeps its settings until it is
  paired again.
- **History**: `voltage` (either one) and `power_factor` are not in the 24 h history: the box has
  8 series in all, and `power` and `current` of four meters already fill them.
- **Binding**: Sowel's rules, when the meter types have theirs: `energy` and `power` by
  themselves on the three meter types, the four categories on a metering relay; `power_factor`
  by hand, under that alias. Sowel's `ElectricalMeteringPanel` (086b) shows the four figures.

### R2 (086b): the counters of a meter

- **Tracked meters**: the equipments with a data binding of alias and category `energy`, at most
  `MAX_ENERGY_METERS` = 5 (one main meter and four others, submeters or production; the user, 2026-12-01), the first to exist keep their place; a `main_energy_meter` made when
  the 8 are taken replaces the last one in Sowel's submeter order (clamps, metering relays, other
  loads, by name). A ninth is not tracked: one log line, no counters.
- **Counters**, Sowel's `ComputedDataEntry` in `computedData` of `GET /equipments` and
  `/equipments/:id`: `energy_hour`, `energy_day`, `energy_month`, `energy_year`, in `Wh`, category
  `energy`: the sum of the deltas since the start of the local hour, day, month and year (the
  home's time zone, UTC when unset).
- **Events**: `equipment.data.changed` for each of the four (`previous: null`, as Sowel), at most
  once a minute per meter and at each change of hour (Sowel's rollover).
- **Kept across a restart** in `energy.bin` (R8), with the counter value accounted for. For a
  tracked meter this value is R1's baseline: the delta and the credit are one subtraction,
  `counter − accounted`, with R1's cap. At the first report after a start the box's own figures
  are therefore exact against the device, whatever was written last. A period that ended while
  the box was off is closed first.
- **Before the clock is set** the Wh are held aside and credited when it is.
- **Interface**: Sowel's `EnergyDataPanel` and `ElectricalMeteringPanel` on the equipment's page.

### R3 (086c): the half-hour log and Sowel's history route for energy

- For each tracked meter the box keeps the Wh of each half hour (aligned on the UTC half hour,
  Sowel's aligned window), today and the 7 days before, and the Wh of each local day for 816
  days. Whole Wh; the fraction is carried to the next half hour, so the sum over any span equals
  the counter's difference.
- `GET /api/v1/history/<equipmentId>/energy` (Sowel's route, already served for the means)
  answers sums: `raw` the half hours, `1h` the hours, `1d` the local days, in Sowel's
  `HistoryQueryResult`; `auto` as Sowel's. `GET /history/<equipmentId>` lists `energy`. The
  sparkline of `energy` is the last 48 half hours.
- Past its 8 days (816 days for `1d`) the answer is empty, as Sowel's past its retention.

### R4 (086d): the energy views

- `GET /api/v1/energy/status`: `{available, hasProduction: false, sources, lastDataAt,
  tariffConfigured}`; `available` when a `main_energy_meter` is tracked.
- `GET /api/v1/energy/history?period=day|week|month|year&date=YYYY-MM-DD`: Sowel's
  `EnergyHistoryResponse` for the main meter: 24 hourly, 7 daily, 28 to 31 daily or 12 monthly
  points, zero-filled, local time; `prod`, `autoconso` and `injection` are 0. 400 on another
  period, 404 `No energy equipment configured` without a main meter (Sowel's texts). A `day`
  older than the half-hour log is zero-filled.
- `GET /api/v1/energy/by-usage`: Sowel's `EnergyByUsageResponse`: a series for each tracked
  submeter (Sowel's `isSubmeterEquipment`), `other` = the main meter less the submeters, never
  negative, `meteringParentId` and `separateSupply` applied as `metering-nesting.ts` does, `color`
  and `colorIndex` from Sowel's palette, costs point by point at the main meter's blended price.
- The other `/energy` routes answer 404.
- **Interface**: an Energy page in the menu when a meter is tracked: the period selector, the
  headline and the kWh or € toggle (Sowel's components), consumption bars (HP and HC) and the
  by-usage bars in SVG.

### R5 (086e): peak and off-peak hours

- `GET` and `PUT /api/v1/settings/energy/tariff` (Sowel's, administrator): `{schedules, summer?,
  prices}` with Sowel's validation and texts; at most 4 day schedules of 8 slots per season (a
  bound of the box, 400 beyond). Kept in `settings.json`.
- Each half hour of the main meter is split into HP and HC **when it is recorded**, with Sowel's
  `classify` (prorata inside the window, the season of the window's day, everything HP without a
  schedule); a day's HP and HC are stored with the day.
- Costs (`cost_hp`, `cost_hc`, `cost_total`, the by-usage costs) are computed when read, at the
  prices set today; all 0 and `tariffConfigured` false while no price is set.
- A script recipe gets Sowel's `RecipeTariff` (`configured`, `offPeakToday`, `isOffPeakNow`; no
  price), so Sowel's `pool-pump-schedule` can run on the box.
- **Interface**: the schedule and the two prices in Settings (the schedule part of Sowel's
  `TariffSettings`).

### R6 (086f): a meter that reports power only

- An equipment that is a submeter with a `power` binding and no `energy` binding (Sowel's
  `derivesEnergyFromPower`) is tracked too: the box integrates its power as
  `power-submeter-integrator.ts` does (trapezoid between two reports, nothing credited across a
  silence of more than 600 s, the absolute value of a negative reading), emits
  `equipment.data.changed` for `energy` with the Wh of each minute, and serves `energy` in
  `computedData` as the Wh integrated since the start, Sowel's names.
- The integrated total is kept in `energy.bin`; a power cut loses what was integrated since the
  last write (at most 30 minutes).

### R7 (086c, 086f, 086g): what an attached box gives Sowel

No new route and no new event: what Sowel reads is what R1 to R6 serve.

- **Live**: on `/ws`, `device.data.updated` for `power`, `current`, `voltage`, `power_factor`,
  `energy` and `energy_total` with the box's `timestamp`, as they come from the radio, at R1's
  pace (the counter at least every 300 s, `power` every 60 s).
- **Kept for a gap**: the energy only (below), and the half-hour means of `power` and `current`
  for 24 hours (the existing history). `voltage` and `power_factor` are states of the moment:
  nothing is kept, Sowel's own history of them has a hole for the gap and the value is right at
  the reconnection.
- **The counter** of a device: `energy_total`, at any time. Of a power-only meter:
  `computedData.energy`.
- **A gap**: `GET /history/<equipmentId>/energy?from=&to=&aggregation=raw`, half-hour Wh, 8 days.
- **The invariant Sowel can rely on**: for a meter with a counter, the half hours between two
  instants sum to the counter's difference; the box's times are UTC from its network clock, and
  nothing is recorded before the clock is set.
- **What Sowel must not rely on**: the sum of the `energy` events. After a power cut of the box
  its first delta starts from the last written baseline, so it can repeat up to 30 minutes
  already sent; and an event is dropped when a live client's queue is full. The counter is right
  in both cases (Sowel issue 1).
- **Not duplicated**: the box runs no arbiter, no price history and no self-consumption split.
  Its counters and energy page stay, read-only, for the annex's own use; Sowel reads neither them
  nor `/energy/*`: it computes its own from the readings. The tariff is Sowel's to push (`PUT`).
  Sowel never integrates the power of an annex meter: the box gives it an `energy` (R6).
- **086g**: with R1's pace a steady load's `power` is fresh for the arbiter
  (`LIVE_DRAW_FRESH_MS`, 120 s). Sowel's timed action (`POST
  /equipments/:id/timed-action`, spec 174) is served: an order with its revert at a deadline, run
  by the box, so a load granted by Sowel turns off by itself when the link is lost.

### R8 (086b, 086c): the file

- `energy.bin`, 68 KB, created whole when the first meter is tracked; never renamed, never
  resized. Seventeen 4 KB sectors, each with a version, a sequence number and a checksum: two for
  the head, written in turn (the meters, their counters and today's half hours), seven for the 7
  days before, eight for the days.
- Written in place through the pre-allocated write of the save plan. A sector that fails its
  checksum reads as empty; the older head is used when the newer fails.
- In the `/backup` archive (68 KB, decided 2026-12-01: a restore brings the energy history back with the rest of the home); removed by a factory reset; a restore keeps the meters whose
  equipment still exists.
- Read on demand in chunks of 1 KiB at most, never held (the storage handle of D98).

## Budget

M measured, E estimated. Every figure is checked when its increment is built.

| Piece | RAM kept | Flash kept | Flash writes | Image |
| ----- | -------- | ---------- | ------------ | ----- |
| 086a counter and delta, voltage, power factor | Three more data on a metering device, inside `MAX_DATA` 8: worst case unchanged (it counts 64 devices of 8 data); realistic home E 0.4 KB a meter | About 120 bytes a meter in `device-values.json` | None added: the readings' hourly write (spec 085) carries them | E 3 KB |
| 086b counters | 5 meters of 96 bytes: 0.5 KB | Head: 2 sectors, 8 KB | 1 sector every 30 minutes when a meter moved: at most 48 a day | E 10 KB |
| 086c half hours and days | In the 96 bytes (the open half hour, two not yet written) | 7 + 8 sectors, 60 KB | 2 sectors a day (the day's half hours, the day's total) | E 8 KB |
| 086d views and page | None; 1 KiB while a request reads | None | None | E 10 KB, interface E 10 KB gzip in a lazy chunk |
| 086e tariff | 2 seasons of 4 schedules of 8 slots: 0.4 KB | At most 2 KB in `settings.json` | On a change only | E 6 KB, interface E 4 KB gzip |
| 086f power-only | In the 96 bytes | In the head | None added | E 3 KB |
| 086g timed action | 8 pending reverts of 48 bytes: 0.4 KB | None; what a restart does to a pending revert is Sowel's rule (spec 174), read when 086g is specified | None | E 4 KB |
| **Total** | **1.3 KB** of the 3 KB left under the ceiling | **68 KB** of the 7.9 MB partition (0.9 %) | **50 sectors a day**, about 4.8 s of writing, no file-system table | E 44 KB of the 0.8 MB free, interface E 14 KB gzip |

Wear: 50 sector writes a day are 182,500 in 10 years, spread by the wear levelling over 2,016
sectors: about 91 erases a sector, of about 100,000. Through the ordinary save the same write
every 30 minutes would be 480 sector writes a day and 48 more daily exposures of the file system's tables.
Internal RAM: no new thread; the writes run on the `saver` thread, the reads on the job thread.
If the worst case does not fit when measured, `MAX_ENERGY_METERS` drops to 4.

## Increments

Ordered by value. Each ships alone.

| Increment | What | Needs | Done when |
| --------- | ---- | ----- | --------- |
| 086a | The metering data as Sowel's: counter and delta, voltage, power factor, the reporting pace (R1) | Nothing | A simulated plug's deltas sum to its counter's difference over an hour and across a restart; its page shows 230.4 V and 0.98; the contract test knows `energy_total` and `power_factor` |
| 086b | The counters of a meter (R2, R8's head) | 086a; the binding rules of the meter types (the roadmap's row on them); the spike on the in-place write (the save plan's step 3) | The equipment page shows the four counters; they survive a restart and a power cut to the Wh; the box's `flash:` lines show one in-place write an hour and no table write |
| 086c | The half-hour log and `/history/.../energy` (R3, R7) | 086b | `curl` of a day's half hours sums to the counter's difference; after 9 simulated days the first is gone |
| 086d | The energy views and page (R4) | 086c | The Energy page shows a day, a week, a month and a year for the simulated home; the routes pass Sowel's shapes in the contract test |
| 086e | Peak and off-peak hours (R5) | 086c for the split; nothing for the recipe part | A day shows HP and HC and their cost; `pool-pump-schedule` runs in its off-peak slot |
| 086f | Power-only meters (R6) | 086b | A simulated clamp's counters grow by its power × time, to 1 % |
| 086g | An arbitrated load in the annex (R7) | Sowel's side of the link | A timed order reverts by itself with the link cut |

## Living spec delta

Applied increment by increment, each in its own change.

### docs/living-spec/README.md

- Changed (086a), "Keeps devices, in Sowel's format": `energy` (kWh, the counter) → `energy` (Wh
  since the previous report) and `energy_total` (kWh, the counter), why: Sowel's meaning.
  "The mains voltage is not a data" → `voltage` (V) and `power_factor` for a device that
  measures them; the reporting table of R1.
- New (086b to 086f): a section "Counts energy": the tracked meters, the counters, the half-hour
  log, the routes, the tariff, the power-only meters, the file and what a power cut loses.
- Changed (086c), "Keeps the last 24 hours of the numeric data": `energy` has a series of sums,
  8 days.
- Changed (086d, 086e), "Shows the home in the browser": the Energy page, the tariff in Settings.
- Changed (086e), "Runs script recipes": the tariff snapshot.
- Changed (086g), "Attaches to Sowel": what Sowel reads for energy; the timed action.
- Changed, "Stays within a memory budget": the bounds and the file.

### No longer true

- `docs/roadmap.html`, work notes: "Outside Solite's scope, reached through Sowel with G when at
  all: energy and the solar arbiter" → the arbiter only.
- `docs/living-spec/README.md`, "Keeps the last 24 hours": "`battery`, `voltage`" stays true and
  now names both voltages.
- `docs/sowel-subset.md`: `voltage` "battery voltage" → a battery's (mV) or the mains' (V);
  `energy` "in kWh" → Wh delta, plus `energy_total`; the script shim's
  left-out list loses the tariff; new routes and their bounds.
- `docs/decisions.md` D94: "without the cumulative `energy`" stays true of the means; a new
  decision records the energy log.
- `docs/memory-budget.md`: a row for the energy store and the file.
- `crates/core/src/live/events.rs`: nothing (`sourceTimestamp` stays unsent).

## Acceptance criteria

The "done when" of each increment, and across them:

- [ ] A meter's four counters, the sum of its half hours and the sum of its days agree to the Wh
      with the device's counter over a simulated month with three restarts and two power cuts.
- [ ] `sowel_contract.rs` checks every new route, field and data name against Sowel's snapshot.
- [ ] `memory_worst_case.rs` counts 5 meters at their bounds and stays under 1 MiB, not raised.
- [ ] On the box, a day with a meter: at most 26 in-place sector writes for energy, no table
      write caused by it.

## Edge cases

- A counter that goes back or jumps: 0 Wh credited, baseline set again (R1).
- The clock goes back by an hour or more (a wrong time corrected): the Wh already logged stay
  where they are; new Wh go to the corrected half hour. Nothing is erased.
- The time zone changes: closed days keep their totals; the open day follows the new zone.
- A daylight-saving day has 23 or 25 local hours: as many hourly points as Sowel gives.
- A meter's equipment is deleted: its place is freed, its past is not shown under a new meter
  (each place carries the day it was taken).
- Two equipments on one device: two places, the same Wh in each.
- The file is missing, of another version or fails its checksums: counting starts again from the
  devices' counters; the start never fails.
- An equipment retyped out of the meter types keeps its place while it has an `energy` binding.
- 086a alone: an equipment's `energy` value is the last delta, as Sowel's; the counter is on the
  device's page.
- A device that has no RMSVoltage or PowerFactor attribute (its answer to the reporting set-up
  says so): no data, no retry.
- A device data list already at 8: the new data past the eighth is not added, as today.
- The 24 h history's 8 series: `current` takes one per meter beside `power` (D94). With several
  meters the temperatures can find no place; a line for the roadmap's inbox, not changed here.

## Sowel contract

Mirrored, a subset: `EnergyStatus`, `EnergyPoint`, `EnergyTotals`, `EnergyHistoryResponse`,
`EnergyByUsageResponse`, `SubmeterSeries`, `TariffConfig`, `TariffSlot`, `DaySchedule`,
`TariffSeason`, `TariffPrices`, `RecipeTariff`, `ComputedDataEntry`, `HistoryQueryResult`
(`src/shared/types.ts`); the routes of `src/api/routes/energy.ts` and `history.ts` named above;
the data names of the Zigbee2MQTT plugin (`energy`, `energy_total`, `voltage`, `power_factor`)
and Sowel's categories for them (`PROPERTY_TO_CATEGORY`: `voltage` → `voltage`; `power_factor`
has no entry, so `generic`). Sowel has no category for the frequency: not read.

Differences of bound or value, each to be written in `docs/sowel-subset.md` with its decision:
5 meters; half hours for 8 days and days for 816; `raw` is the half hour (as D94); one price pair
(no versions: `prices` is the pair set today); 4 schedules of 8 slots per season; `prod`,
`autoconso`, `injection` always 0; HP and HC of a day older than 8 days come from the day's
stored split.

**Sowel issues to open** (never a change made from here):

1. **Annex meters by their counter**: for each meter of an attached box, keep the counter value
   accounted for; credit `counter − accounted` and nothing else, live and after a gap; do not
   apply `MAX_DELTA_WH` to a gap the box's log explains.
2. **Fill a gap from the box's half hours**: after a reconnection read `GET
   /history/<id>/energy?aggregation=raw` and emit each half hour as `equipment.data.changed` with
   `sourceTimestamp` (the aligned-window path); the first, partial window takes what the counter
   says is left.
3. **Late windows miss the sums**: `sowel-energy-sum-hourly` reads the last 7 hours and the daily
   task the last 2 days; a window older than that must be written to the energy-hourly and
   energy-daily buckets directly (as `writeLateRainHour` does for rain), and one older than the
   7-day retention skips the raw write.
4. **A live minute and an aligned window at the same second replace each other**: the filler
   must not write a window over minutes already counted live.
5. **The box's clock**: compare it at attach and at each reconnection; refuse dated windows from
   a box more than a minute off.
6. **Power history in a gap**: the box has half-hour means for 24 hours; decide whether Sowel
   fills its raw `power` with them.
7. **The tariff pushed to the box** (`PUT /settings/energy/tariff`) when it changes in Sowel.
8. **An arbitrated load on a box**: order through the box's API, arm a timed action as the
   dead-man's switch and renew it, treat a lost link as an unresponsive load.
9. **`localProduction` on a meter the box integrates** is refused today
   (`LocalProductionNotPowerOnly`): to decide with the production track.

## Open questions for the user

Decided with the user on 2026-12-01:

- Energy on the box: **yes**, standalone, with the kept and dropped lists above.
- The meters' write: **every 30 minutes** (48 head writes a day, 50 sectors in all; the budget
  above counts it).
- The save plan's step 3 (does a write inside a pre-allocated file touch the file system's
  tables?) is answered by a **spike** before 086b is specified for building: a throwaway image that
  writes one 4 KB sector in place in a pre-allocated file and counts the flash erases and writes
  around it (QEMU first, then one pass on the box with the user's yes to flash). Until it has run,
  086b is blocked.

- Meters: **one main meter and four others** (`MAX_ENERGY_METERS` 5); 8 days of half hours and
  26 months of days kept.
- If the spike finds that a write inside a pre-allocated file still touches the file system's
  tables: **wait** (086b stays blocked; no extra ordinary saves).
- `energy.bin` **in the backup** (left to the session by the user).
- Voltage and power factor **in**, frequency out; `power` keeps its place: reported every 60 s at
  the longest (300 s today) and at once on a change of 1 unit, in the 24 h history, sent live to
  an attached Sowel.

Still open:

1. 086a changes what `energy` means on the box's API (a delta of Wh, the counter moving to
   `energy_total`, as Sowel). Agreed, and before anything on Sowel's side reads the box?
2. The Energy page with SVG bars instead of Sowel's charts (decided later).
3. 086g (the timed action as a dead-man's switch): wanted, and when? (kept open)

## How the user will check it

Each increment's demo on the Mac first (`--sim` with a scenario holding a metering plug, a main
meter and a clamp, synthetic), then on the box with a real metering plug when the user says so:
the equipment page's counters against the plug's own display after a day; the box unplugged for
an hour and plugged back, the day's total still equal to the counter's difference.
