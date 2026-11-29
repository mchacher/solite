# Spec 067: the last 24 hours of the numeric data

Written on 2026-11-29 in an autonomous run (the user asleep): each decision is written here with
its reason, for the user's review. Milestone H, the line "24 h history (bounded by constants)".
Sowel files read: `src/api/routes/history.ts` (the routes), `src/history/history-query.ts`
(`queryHistory`, `querySparkline`, `queryHistorizedAliases`, the automatic resolution),
`src/history/history-writer.ts` and `src/shared/history-defaults.ts` (what is historized),
`src/shared/types.ts` (`HistoryPoint`, `HistoryQueryResult`), `docs/technical/api-reference.md`
("History"), `ui/src/components/history/Sparkline.tsx`, `ui/src/api/history.ts`.

## Context
Sowel keeps its history in InfluxDB (every historized binding, years of it, three buckets: raw,
hourly, daily) and serves it on `/history`. The box has none. It has 2 MB of PSRAM, and its worst
case sits 4.5 KB under the 1 MiB ceiling of `memory_worst_case.rs`, which is never raised: the
history is therefore **small and bounded by constants**, in RAM.

## Goals
- A sensor's equipment page draws the last 24 hours of its temperature, humidity, power...
- The three read routes of Sowel's history that fit the box answer in Sowel's shapes, so Sowel's
  interface and a Sowel linked to the box read them unchanged.
- The worst case of the engine stays under the ceiling, with the history at its bounds.

## Out of scope
- InfluxDB, retention buckets, `status`, `retention`, `bindings` and the `PUT` of the `historize`
  flag, the zone sparkline (`/history/sparkline/zone/...`): not served (404). The box decides alone
  what it records (R1); a flag per binding would be a field to store for 8 series.
- Booleans, enums and texts (motion, contacts, states): not recorded (D94, memory).
- Anything older than 24 hours; a persisted history (R4).
- Sowel's chart page (recharts, 6 pages of options): only its `Sparkline`, pure SVG.

## Requirements
### R1: what is recorded
- A reading of a **numeric** device data, bound to an equipment, whose **alias is `setpoint` or
  `power`, or whose category is `temperature`, `humidity`, `pressure`, `luminosity`, `power` or
  `current`**. These are Sowel's categories "historized on by default"
  (`src/shared/history-defaults.ts`) that the box has, less `energy` (a cumulative counter: a mean
  of it is meaningless, Sowel treats it apart), and less `battery`, `voltage` and
  `shutter_position` (slow, they would take one of the 8 series for nothing).
- One **series** per (equipment, alias), at most `MAX_HISTORY_SERIES` = 8. A ninth is not
  recorded (a debug line says so); first come, first kept. When the 8 are taken and a new one
  wants a place, the series whose equipment or binding is gone are dropped first.
- Nothing is recorded while the clock is not set (before `CLOCK_SET_AFTER_MS`): the dates would be
  1970.

### R2: the resolution and the bound
- A series is a ring of **half-hour buckets** holding the **mean** of the readings of that half
  hour: at most `MAX_HISTORY_BUCKETS` = 48 closed buckets (24 hours) plus the one being filled.
  A series is packed: 48 `f32` means in a ring (the slot of bucket `n` is `n % 48`), the number of
  the last bucket and a count for its running mean: about 230 bytes, so about 1.9 KB for the 8
  series, counted in `memory_worst_case.rs`, which has 1.7 KB left under its ceiling.
- Why 30 minutes: it is Sowel's sparkline window (`aggregateWindow(every: 30m, fn: mean)`, 48
  points), so the sparkline route is exact; 48 buckets per series fit the budget. Why the mean
  only (no min and max kept): 4 bytes per bucket instead of 8; the minimum and maximum of an
  hour or a day are those of its half-hour means.
- A reading older than the bucket being filled is dropped when the clock went back by one
  bucket; when it went back by more (a wrong time corrected), the series starts again, so a
  clock that was ahead never freezes it. A bucket after `now` is not served.

### R3: the routes (Sowel's `src/api/routes/history.ts`, behind the home's password as all)
- `GET /history/:equipmentId` -> `{aliases: string[]}`: the aliases of the equipment that have
  data in the last 24 hours. 404 `Equipment not found` for an unknown equipment.
- `GET /history/sparkline/:equipmentId/:alias` -> `{values: number[]}`: the means of the last 24
  hours, the oldest first, at most 48. 404 for an unknown equipment; `{values: []}` for an alias
  with no series.
- `GET /history/:equipmentId/:alias?from=&to=&aggregation=` -> `{points, resolution, dataType,
  category?}`. `from` (default `-24h`) and `to` (default now) are ISO 8601 or relative (`-30m`,
  `-24h`, `-7d`), as Sowel's `parseFrom`; anything else is 400. `aggregation` is `raw`, `1h`,
  `1d` or `auto` (default); another value is 400 with Sowel's text. `auto` is Sowel's rule: up to
  6 hours `raw` (a `power` series: up to 24 hours), up to 7 days `1h`, else `1d`. A point is
  `{time, value}` in `raw` and `{time, value, min, max}` in `1h` and `1d` (Sowel's
  `HistoryPoint`); `time` is the start of the bucket, ISO 8601. `raw` is the half-hour bucket: the
  finest the box keeps (Sowel's raw is every reading), so **its `resolution` says `raw`** and the
  points are 30 minutes apart (D94). `1h` groups two buckets (their mean, the min and the max of
  the two), `1d` groups by UTC day. The default call (`-24h`, `auto`) is therefore `1h`, as
  Sowel's. `dataType` and `category` are those of the binding (a number, and no category, for an
  alias that is bound to nothing); an unknown equipment is 404; an alias with no series is
  `{points: [], ...}`.
- The other `/history` routes of Sowel are 404 (`Not found`) on the box; `PUT` is 405.

### R4: RAM only
The history is lost at a restart (an update, a power cut). **Why not kept** (the user may overrule):
a file of 4 KB written every half hour is 48 flash writes a day (D39: the flash wears, a box runs
for years) and a loader, a repair and a backup rule for a chart that fills again in 24 hours.
Spec 066's state, which cannot be rebuilt, is written every 10 minutes; a chart can be. If a
restart that empties the chart proves a nuisance, the file can follow with its own spec (D93's
pattern: a file of its own, `recipe-state.json` style).

### R5: the interface
The equipment's page, in its "Values" card, shows under the values a "Last 24 hours" line with a
sparkline for each recorded measure of the equipment (Sowel's `Sparkline`, pure SVG, ported
unchanged: its `getSparklineData` is the only function of `api/history.ts` ported). It fetches
when scrolled into view, once per page load, and draws nothing for fewer than two values. No
chart library: the bundle budget (170 KB gzip) is untouched.

## Living spec delta
`docs/living-spec/` (new section "Keeps the last 24 hours of the numeric data"; the memory
section's worst case), `docs/sowel-subset.md` (three routes), `docs/memory-budget.md`.

## Test plan
- [x] Temperature and humidity are recorded; a battery is not (`history.rs`).
- [x] Readings of one half hour make one bucket with their mean; the next half hour another.
- [x] An hour gives the mean, the min and the max of its buckets (`1h`).
- [x] The answer has Sowel's shape: keys, `resolution`, `dataType`, `category`, a raw point with
      two keys; the default call is `1h`.
- [x] The sparkline route gives the means of the last day.
- [x] Nothing older than a day is kept or served (60 half hours give 48).
- [x] A flood of reports (12 sensors, 24 series wanted, 40 hours, a report a minute) holds 8
      series and at most 48 buckets each.
- [x] A series whose equipment is gone frees its place for a new one.
- [x] A clock not set records nothing; a clock that was ahead then corrected restarts the series.
- [x] The routes refuse as Sowel's: 404, 400 on `aggregation` and on a bad date, an alias bound
      to nothing, `status` and `retention` 404, `PUT` 405; an ISO range (colons escaped) selects.
- [x] The worst case of the engine, with the 8 series full (16 wanted, 50 half hours of
      reports), stays under 1 MiB (`memory_worst_case.rs`); its header lists the two bounds.
- [x] The routes are in `docs/sowel-subset.md` and checked against Sowel's snapshot
      (`sowel_contract.rs`).
- [x] UI: the equipment page draws the sparklines of its recorded measures
      (`EquipmentDetailPage.test.tsx`); `npm run check:bundle` under 170 KB.
- [x] `sh scripts/validate.sh --changed` green.

## Edge cases
- Two equipments bound to one device data: two series (one per equipment and alias).
- A value that is not finite: not recorded.
- A reading in a bucket older than the open one: dropped.
- The bucket being filled is served with its mean so far.

## How the user will check it
On the Mac: `cargo run -p solite-host -- --sim scenarios/garage.json --serve --speed 10`, open the
equipment of the sensor: a "Last 24 hours" line with a curve, after a few simulated half hours.
`curl .../api/v1/history/<id>/temperature` shows the points.

Box (2026-11-29, release 0.10.0 over the air from 0.9.0, updated by the user from the Settings
page): `GET /history/:id` answers 200 with Sowel's shape for both equipments; their lists are empty,
as specified, since the garage's devices (a motion sensor and a relay) have no numeric data. The
curve itself is checked on the Mac. Memory: internal RAM lowest 90 KB, largest block 46 KB, the
shared runtime 568 KB of 896 KB, 7 recipes installed. Spec 067 is done.
