# Plan: Spec 086

A design kept for a later build: no step is started. Each increment is built by `/solite-feature`
from its own spec folder, which cites 086, copies its part of this plan and
checks it against the code and Sowel's `origin/main` of that day.

## Steps

- [ ] 086a. The metering data as Sowel's: living spec; `measures.rs` (counter and delta, voltage,
      power factor, reporting); the load-time conversion; the simulated plug; contract and tests
- [ ] 086b. The counters: living spec; the spike on the in-place write (the save plan's step 3) run and read first; `energy::Meters`; the
      head of `energy.bin`; `computedData` and events; Sowel's two panels; memory tests; box run
- [ ] 086c. The half-hour log: the day sectors and daily records; `/history/:id/energy`; tests
- [ ] 086d. The views: the three `/energy` routes; the by-usage arithmetic; the Energy page
- [ ] 086e. The tariff: the route; `classify` when recorded; costs when read; the recipes'
      snapshot; the Settings card; `pool-pump-schedule` signed for the box
- [ ] 086f. Power-only meters: the integrator; its total in the head
- [ ] 086g. An arbitrated load: Sowel's timed action; measured with Sowel's side of the link
- [ ] Each increment: its decision, `docs/memory-budget.md`, `docs/sowel-subset.md`, the roadmap
- [ ] The Sowel issues of the spec opened by the user, before 086c is built

## Test plan

### 086a

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| measures | A counter that goes 1.000, 1.004, 1.010 kWh | `energy` 0, 4, 6 Wh; `energy_total` as received, 3 decimals |
| measures | The first report ever | `energy` 0, baseline set |
| measures | A counter that goes back | 0 Wh, a warning, baseline set again |
| measures | A jump of 10.001 kWh | 0 Wh, a warning; a jump of 10.000 kWh credited |
| measures | A divisor of 100 (10 Wh steps) and one of 1000 | Deltas exact in both |
| persist | A restart between two reports | The Wh between them credited once, at the first report |
| persist | A stored `energy` of 12.34 kWh | `energy_total` 12.34 kWh, `energy` 0 Wh, `devices.json` written once |
| measures | RMSVoltage 2304 with divisor 10; PowerFactor 98 | `voltage` 230.4 V; `power_factor` 0.98 |
| measures | RMSVoltage `0xFFFF`; PowerFactor `0x80` | Not published |
| catalog | A device with Power Configuration and RMSVoltage | One `voltage`, in V |
| catalog | A battery sensor | `voltage` in mV, unchanged |
| reporting | The records sent at pairing | The five rows of R1's table |
| history | A plug reporting everything for a day | Series for `power` and `current` only |
| contract | `sowel_contract.rs` | `energy_total`, `power_factor` listed; categories Sowel's |
| memory | `memory_worst_case.rs` | Unchanged figure (8 data a device already counted) |
| Existing behaviour | `power`, `current`, the plug scenario's tests | Pass |

### 086b

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| energy | Deltas over two hours, a midnight, a month's end, a year's end (the home's zone) | Each counter resets at its boundary and holds the sum since |
| energy | A daylight-saving night | The day has 23 or 25 hours, no Wh lost |
| energy | Nine equipments with an `energy` binding | Eight tracked, one log line |
| energy | A `main_energy_meter` made when the 8 are taken | It replaces the last in Sowel's submeter order |
| energy | Deltas before the clock is set | Credited to the period current when it is set |
| energy | A restart: head written at 10:00, cut at 10:40, counter read at 10:50 | Counters equal the device's difference; nothing twice |
| energy | Off across midnight | Yesterday's day closed, the lump in today |
| file | The newer head fails its checksum | The older one is used |
| file | Both fail, another version, no file | Counting starts again; the start succeeds |
| saver | A half hour with deltas; a half hour without | One sector write; none |
| saver | A stop, a flush, an update's restart | Written |
| api | `GET /equipments/:id` of a meter | `computedData` with the four aliases, Sowel's shape |
| live | A meter that reports every 10 s | At most one event a minute for each counter, one at the hour |
| restore, reset | A restore without the meter's equipment; a factory reset | The place freed; the file removed |
| memory | 5 meters at their bounds | Under 1 MiB, the header lists the bound |
| UI | The equipment page of a meter | The two panels with their figures (`EquipmentDetailPage.test.tsx`) |
| Box | A real metering plug for a day, one power cut | The day's counter equals the plug's own; `flash:` shows in-place writes only |

### 086c

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| energy | 1.4 Wh then 1.4 Wh in two half hours | 1 and 2 Wh: the fraction is carried |
| energy | A simulated month | Half hours, days and the counter's difference agree to the Wh |
| file | Nine days | The first day's half hours gone, its daily total kept |
| file | A day sector that fails its checksum | That day reads empty, the others answer |
| history api | `raw`, `1h`, `1d`, `auto`, a range across midnight | Sums, Sowel's shape and resolution names |
| history api | A range older than the log | Empty points |
| energy | The clock corrected back by two hours | Logged Wh stay, new Wh in the corrected half hour |
| memory | A read of the whole log | Never more than 1 KiB held |

### 086d

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| energy api | `period=day`, `week`, `month`, `year` | 24, 7, 28 to 31 and 12 points, zero-filled, totals equal the sums |
| energy api | No main meter; a wrong period | 404 and 400 with Sowel's texts |
| usage | Two submeters and a main meter | `other` = main − Σ, never negative |
| usage | A submeter inside another (`meteringParentId`); a `separateSupply` | As `metering-nesting.ts`'s tests, ported |
| energy api | A year's by-usage with 5 meters | Streamed in chunks; the largest answer in flight not raised |
| contract | The three routes' JSON | Sowel's interfaces, field by field |
| UI | The Energy page | Bars for each period, the unit toggle off without a price; bundle under 170 KB |

### 086e

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| tariff | Sowel's `tariff-classifier.test.ts` cases, ported | Same splits |
| tariff | A summer schedule on 1 April and 31 October | Summer's slots |
| settings api | A body Sowel refuses (a slot without `end`, `04-31`, a price of 6) | 400, Sowel's texts |
| settings api | A fifth schedule, a ninth slot | 400, the box's bound |
| energy | A half hour across 22:30 with HC from 22:30 | Prorated when recorded |
| energy api | Prices set; prices 0 | Costs; all 0 and `tariffConfigured` false |
| script | `now()` in an off-peak slot, with no schedule | `isOffPeakNow` true; `configured` false |
| recipes | `pool-pump-schedule` over a simulated day | Runs in the off-peak slot |

### 086f

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| integrate | Sowel's `power-submeter-integrator.test.ts` cases, ported | Same Wh |
| integrate | A silence of 601 s | Nothing credited across it |
| integrate | A negative reading | Its absolute value |
| energy | A clamp at 1 kW for an hour, reports every 60 s | 1,000 Wh to 1 % |
| energy | A power cut 50 minutes after the last write | At most 50 minutes lost, nothing twice |

### 086g

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| orders | Sowel's timed-action cases (spec 174), ported | Same answers |
| orders | A timed ON, the link cut | The revert runs at its deadline |
| Box, with Sowel | An order from Sowel to a relay | Round trip measured, written in the spec |

## Validation

- [ ] Validate command green (each increment)
- [ ] Agent review done, blocking findings fixed (each increment; an Opus review for 086b and
      086c, which touch the memory and the flash)
- [ ] Demo seen and approved by the user (each increment)
