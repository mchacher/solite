# Plan: Spec 096

Increment 086b of [spec 086](../086-energy/plan.md); its 086b test plan (lines 45-66 of 086's plan)
is taken over below, corrected to the user's 5 meters and 30-minute write, and completed. A
critical change (flash writes, memory, the firmware's storage): a Sonnet implementer with a precise
brief, an Opus review aimed at the slots' reuse, the credit's exactness and the bounds
(`docs/agents.md`, "Effort by risk").

## Steps

- [x] 1. Living spec, `docs/sowel-subset.md`, `docs/memory-budget.md`, `docs/architecture.md`,
      D121 applied (the delta of the spec); the roadmap's Energy row marked in progress on `main`
      by the session (D101)
- [x] 2. Core types: `ComputedDataEntry` (Sowel's names), `energy::Meter`, `Meters`, the bounds
- [x] 3. Core logic: `reconcile`, `credit`, the periods and their rollover, `tick` (clock set,
      pending and hourly events), the JSON content and its load
- [x] 4. Wiring in the home: the `measures` callback, `tick`, the equipment ops, the factory reset
- [x] 5. The saver: `energy.json` on its 30-minute interval, forced on stop and flush; the load
- [x] 6. API: `computedData` on `GET /equipments` and `/equipments/:id`; the contract test and the
      snapshot
- [x] 7. Adapters: the Mac host (nothing: a plain file, checked by the demo); the firmware's third
      `Kept` for `energy.slots`, the dispatch by name, `max_files` 7
- [x] 8. Interface: `EnergyDataPanel`, `ElectricalMeteringPanel`, `lib/metering.ts`, the pickers
      back in `lib/energy-meter-display.ts`, the Energy card, the texts; screenshot of a meter's page
- [x] 9. Scenarios `energy-meter.json` and `energy-meter-restart.json`; the Mac demo
- [x] 10. Memory: `memory_worst_case.rs` and `memory_ceiling.rs` count the meters; the bundle
      budget measured; `docs/memory-budget.md` figures
- [x] 11. Validate (`--changed` while building, `--pre-merge` before the PR); Opus review; demo

## Test plan

Times are local in the home's zone `Europe/Paris` (`CET-1CEST,M3.5.0,M10.5.0/3`) unless said.
"Counter" is the device's `energy_total` report in kWh.

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| energy (`tests/energy_counters.rs`) | Nominal: a meter tracked when its plug's counter is 12.340; reports 12.400, 12.520 within one hour | `energy_hour` = `energy_day` = `energy_month` = `energy_year` = 180 Wh; accounted 12,520 Wh |
| energy | Counter steps of 0.001 kWh | Credits of 1 Wh each, no fraction lost |
| energy | An `energy_meter` bound to a plug before its first counter report | Not tracked; at the plug's first `energy_total` it is tracked, accounted set, 0 credited, the content due at the next turn |
| energy | A meter's device deleted; a device whose `energy_total` data is gone | The place freed in the same call |
| energy | A counter that goes back (12.520 → 0.010) | 0 credited, a warning, accounted 10 Wh; the next report 0.030 credits 20 Wh |
| energy | A jump of 10,001 Wh; a jump of exactly 10,000 Wh | 0 and a warning, accounted set; 10,000 credited |
| energy | The same counter twice | The second credits 0, nothing unsaved |
| energy | Reports at 10:50 and 11:10 (an hour boundary) | At 11:00 (a tick) the hour counter is 0 with the 11:00 period; the 11:10 credit lands in the 11:00 hour; the day holds both |
| energy | 23:50 → 00:10 (midnight); 31 Jan → 1 Feb; 31 Dec → 1 Jan | The day (and month, and year) start again at 0; the longer periods keep their sums |
| energy | Daylight-saving nights: 29 Mar 2026 (23 h) and 25 Oct 2026 (25 h), a report every 30 min | The day sums every Wh of the day; the two 02:00 local hours of 25 Oct are two distinct hour periods |
| energy | The time zone changed from UTC to `Europe/Paris` at 10:30 UTC and at 23:30 UTC | First: hour, day, month, year kept; second: the day starts again (local date changed), the month and year kept unless they changed too |
| energy | The clock not set (now = 1970): reports 12.400, 12.520 | Nothing credited, no period changed, the loaded counters unchanged; `lastUpdated` null |
| energy | Then the clock set (2026-12-01 10:05), the file's periods from 2026-11-30 | At the first tick: the day closed (0), the month kept, then 180 Wh credited at once to the current periods (held aside) |
| energy | The clock going back from 11:10 to 10:40 on the same day | The hour starts again at 0 with the 10:00 period; the day keeps its sum; the next credit is a counter difference, nothing twice |
| energy | Places: 6 equipments qualify | The first 5 tracked in the equipments' order; the 6th not, one log line `not counted` |
| energy | A `main_energy_meter` made when 5 plain meters are tracked | It takes the place of the last tracked plain meter (one log line); that meter's counters dropped |
| energy | A `main_energy_meter` made when the 5 are 1 production meter and 4 plain ones | It takes the place of the last tracked plain one, never the production meter's |
| energy | All 5 places held by main or production meters (types changed by update), a new main meter | Not counted, logged |
| energy | The main meter that displaced a plain one is deleted | The plain one takes the place again, at 0 |
| energy | A clock-set credit of 10,001 Wh held aside during the wait | 0 credited, a warning, accounted set |
| energy | The zone changed from `Europe/Paris` to `Asia/Kolkata` (+5:30) mid-hour | The hour starts again at 0 (its start instant differs); the day kept if the local date is the same |
| energy | A meter removed: equipment deleted; `energy` binding removed; device unpaired | Its place freed in the same call, counters dropped, unsaved; a meter waiting takes the place starting at 0 |
| energy | A binding's device changed (another plug) | Accounted = the new plug's counter, 0 credited, the counters kept |
| energy | An equipment retyped (`energy_meter` → `switch`) keeping its binding | Keeps its place and counters |
| energy | A disabled equipment | Keeps counting |
| energy | Two equipments on one plug | Two places, the same credits in each |
| energy | An equipment bound to `energy` of a device without `energy_total` | Not tracked |
| energy (file) | Round trip: `to_json` then load, 5 meters at their largest | Same meters, same counters, periods and accounted; under `MAX_ENERGY_FILE_BYTES`, under 4,032 bytes |
| energy (file) | Missing; not JSON; `version` 2; over the cap | Every meter at 0 from the devices' counters; one log line; the start succeeds |
| energy (file) | An entry of an equipment that no longer exists, a 6th entry, the same equipment twice | Skipped, one line with the count; the others loaded |
| energy (restart) | Report 12.400 at 10:10, write at 10:20, report 12.460 at 10:40, stop (write), start, report 12.500 at 10:50 | The four counters = 12.500 − 12.340 = 160 Wh; nothing counted twice |
| energy (power cut) | Write at 10:20 (accounted 12,400), reports to 12,460, no write (a cut), start from the 10:20 content, report 12,500 at 10:50 | Counters = 160 Wh, to the Wh: the 100 Wh after 10:20 credited once |
| energy (power cut across midnight) | Write at 23:40, cut, start at 00:20, report | Yesterday's day kept in the month and year; today's day holds the lump since 23:40 |
| slots (`tests/power_cut_slots.rs`) | Two energy writes, the second cut after its payload sector and before its first sector (the in-memory medium) | The first is read (its sequence); then a report brings the counters to the device's difference |
| slots | `ENERGY_REGIONS`: file bytes, slot bytes | 16,384 and 8,192; a 2 KB payload writes 1 sector; an 8,129-byte payload refused, nothing written |
| saver (`tests/saves.rs`) | A meter credited at 10:00; ticks to 10:29 and 10:30 | No `energy.json` write before 30 minutes, one at 30 |
| saver | 30 minutes with no credit, no rollover, no place change | No write |
| saver | A stop; a flush (`SaveControl::ask_flush`); saves held | Written at once; written at once; nothing while held, a stop still writes |
| saver | A meter takes its place at 10:00 (clock set) | `energy.json` written at the next turn, then not before 10:30 unless forced |
| saver | A cut (no write) 10 min after a meter's first write, start, report | Counters = the device's difference since the place was taken |
| saver | The gate closed (clock not set) then opened | No write while closed but at a stop; the 30 minutes count from the opening |
| saver | A write that fails | Shown once through the sink, still unsaved, tried at the next interval |
| saver | A backup reading the files (`write_mark` none) | Left due, written at the next turn after it |
| saver | The other files' cadences (`device-values.json`, `recipe-state.json`, definitions) | Unchanged (the existing tests pass) |
| reset (`tests/users.rs` or `full_backup.rs`) | A factory reset with 2 meters | `energy.json` removed through the storage, the meters empty |
| restore (`tests/full_backup.rs`) | A restore of an archive whose home has 1 of the 2 metered equipments | `energy.json` neither promoted nor removed; at the start the other meter's entry is skipped, the first keeps its counters |
| restore | A restore onto a box with no `energy.json` | Every meter at 0 from the devices' counters |
| restore | An archive of this release | Holds no `energy.json` (the archive's file list unchanged) |
| api (`tests/api.rs`) | `GET /api/v1/equipments/:id` of a tracked meter | `computedData`: 4 entries `energy_hour`, `energy_day`, `energy_month`, `energy_year`, `unit` `Wh`, `category` `energy`, `value` whole Wh, `lastUpdated` ISO |
| api | `GET /api/v1/equipments` with a tracked meter and a light | The meter has `computedData`, the light has no `computedData` field |
| api | Before the clock is set | `lastUpdated` null, values as loaded |
| live (`tests/live.rs`) | A meter reporting every 10 s for 3 minutes | At most one group of 4 events a minute (the last credit of a minute sent at its end), each `previous: null`, in the order hour, day, month, year |
| live | The hour boundary with 2 meters, one idle | 4 events for each, the hour's at 0 |
| live | No client listening | No event built |
| live | A start at 11:05 from a content of 10:40 | At the first turn with the clock set: the hour closed, 4 events per meter (hour 0); the next hourly events at 12:00 |
| live | The clock not set across an hour boundary | No hourly event; at the clock's setting one group per meter; `lastUpdated` null then an ISO date in `GET /equipments/:id` |
| contract (`tests/sowel_contract.rs`) | `ComputedDataEntry` in `INTERFACES`, the snapshot regenerated at Sowel's `origin/main` | The meter's entries' keys are Sowel's; passes |
| memory (`tests/memory_worst_case.rs`) | 5 meters at their largest, the content at its cap in flight | Under 1 MiB, not raised; the test fails when `MAX_ENERGY_METERS` is not counted |
| memory (`tests/memory_ceiling.rs`) | The realistic home with 2 meters | Under 300 KB |
| firmware (no tests: built, then the box) | `cargo build` of the radio image; `qemu.sh --storage good` | Builds; boots; `energy.slots` absent until a meter writes (QEMU has no meter: no `slots: energy.slots` line) |
| UI (`EquipmentDetailPage.test.tsx`) | An `energy_meter` with `computedData` and power, voltage, current, power factor bindings | The Energy card with "Consumption" and its 4 tiles (180 Wh), and the 4 live measures |
| UI | An `energy_production_meter` | "Production" |
| UI | A meter without `computedData` and without bindings | No Energy card (hidden) |
| UI | A light | No Energy card |
| UI | A live `equipment.data.changed` `energy_day` 1500 | The tile shows 1.5 kWh (`useEquipments`' merge) |
| UI (`lib/metering.test.ts`) | `isSubmeterEquipment`: `energy_meter` without bindings; `switch` with a numeric `power`; `main_energy_meter`; a boolean `power` | true; true; false; false (Sowel's cases) |
| UI (`check:bundle`) | First load | About 147 KB gzip (143.9 + about 3), under the 150 KB line, the figure written in `docs/design-system.md` |
| sim (`scenarios/energy-meter.json`) | Run with `--sim --serve --speed 10`, an `energy_meter` on the plug | The counters grow at each report; `computedData` served |
| sim | Ctrl-C, then `energy-meter-restart.json` on the same data folder | The first report credits exactly the difference |
| sim | `kill -9`, then a start | The same, to the Wh |
| Existing behaviour | `energy` and `energy_total` of spec 090 (`tests/measures.rs`, `devices.rs`, `device_values.rs`), `state.slots`' tests, the equipments' JSON of the other types | Unchanged, pass |
| Box (the user's next session, no flash tonight) | A real metering plug as an energy meter for some hours; a cut during a write | `slots: energy.slots made` once; at most 2 `flash: ... (energy.json, ...)` an hour, each `sync 0, names 0`; after the cut the day's counter equals the plug's counter's difference |

## Validation

- [x] Validate command green (`sh scripts/validate.sh --changed` while building, `--pre-merge`
      before the PR)
- [x] Opus review done (the slots' reuse, the credit's exactness, the bounds, the firmware's
      dispatch), blocking findings fixed
- [ ] Demo on the Mac seen and approved by the user (ran on 2026-12-02 in the night run the user delegated, merge granted: restart and kill -9 keep the counters; screenshots in the session)
- [ ] Box run at the user's next box session, with their yes to flash
