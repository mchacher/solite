# Spec 096: The counters of a meter (increment 086b)

## Context

Increment 086b of the energy design ([spec 086](../086-energy/spec.md): R2, R8's head, the budget's
086b row, the increment table, the spike). 086a is built ([spec 090](../090-energy-delta/spec.md),
D117): a metering device has `energy` (Wh since its previous report) and `energy_total` (its
counter, kWh, 3 decimals). Nothing on the box sums energy yet: an energy meter's page and tile show
its power, never what it used.

Sowel shows, for each equipment that has energy, four figures: what it used this hour, today, this
month and this year (`EnergyAggregator`, `src/energy/energy-aggregator.ts`, served as
`computedData` of the equipment and shown by the equipment page's Energy card,
`EnergyDataPanel` beside `ElectricalMeteringPanel`). This spec gives the box the same four figures,
in Sowel's names and JSON, kept across a restart and a power cut.

**What unblocked it.** Spec 086 blocked 086b on a spike: does a write inside a file reserved once
touch the file system's tables? Spec 089 answered it by building it: `state.slots`, a file made
once and kept open, written in two slots A/B in turn, each with a sequence number and a CRC-32;
its power-cut check on the box passed on 2026-12-01 (unplugged during the probe, the last write read
back, the torn slot invalid, every other file intact; roadmap row "Saves that survive a power cut:
the test"). This spec **reuses 089's mechanism unchanged** (`crates/core/src/engine/slots.rs`,
`firmware/src/slot_files.rs`): the counters are one more slotted name, `energy.json`, kept in a
slot file of its own, `energy.slots`. It does not build 086's binary `energy.bin` (see "Decided in
autonomy", item 1).

## Goals

1. An equipment that binds an `energy` data shows, on its page, Sowel's four counters: this hour,
   today, this month, this year, in Wh (shown in Wh or kWh as Sowel's panel formats them), beside
   its live power, voltage, current and power factor.
2. The counters agree with the device's own counter to the Wh across a restart and a power cut:
   what was used while the box was off or before its clock was set is credited once, at the first
   report after (within spec 090's cap of 10,000 Wh per credit, R2.2).
3. `GET /api/v1/equipments` and `/equipments/:id` serve them as Sowel's `computedData`, and
   `/ws` sends Sowel's `equipment.data.changed` for them.
4. On the box, the counters cost at most one 4 KB sector write every 30 minutes when a meter moved
   (48 a day), plus one per stop, flush, update's restart and meter placed (events of a person or a
   restart, a few a day at most), in place in a file kept open: no write of the file system's
   directory or allocation table. Wear: about 50 sector writes a day are 182,500 in 10 years, spread
   by ESP-IDF's wear levelling over the partition's 2,016 sectors: about 91 erases a sector, of
   about 100,000 (086's budget figure, unchanged).

## Out of scope

- 086c to 086g (the half-hour log and `/history/<id>/energy`, the Energy page and `/energy/*`
  routes, peak and off-peak hours and prices, meters that report power only, the timed action):
  their own specs, in the roadmap's Energy row.
- The dashboard tile of an energy meter showing today's energy (Sowel's `EnergyMeterEquipmentWidget`
  reads `energy_day`): the tile keeps its live power; a line for the roadmap's inbox.
- Events of the counters to running recipes (Sowel's recipes can hear `energy_day` on its event
  bus): no recipe of the catalogue reads them; the recipes' events stay the bindings'.
- The counters in the `/backup` archive: decided in autonomy (item 6); the box's own counters
  survive a restore for the equipments that still exist.
- Anything on Sowel's side (086 R7, its issues): with "Link with Sowel".

## Requirements

### R1: Tracked meters (core, `crates/core/src/energy/`)

1. A **tracked meter** is an equipment with a data binding whose alias is `energy` and whose
   category is `energy` (Sowel's `discoverEnergyEquipments` test, the power-only part left to
   086f), **bound to a device that has an `energy_total` data** (spec 090 makes them together).
   At most `MAX_ENERGY_METERS` = 5 are tracked (one main meter and four others, the user,
   2026-12-01).
2. **Places.** The meters tracked keep their place. When a place is free, the untracked equipments
   that qualify take one in the order of the equipments' list (creation order). When the five are
   taken, an equipment that qualifies is not tracked and the box logs
   `energy: <name>: not counted, <MAX> meters already counted`, once per change of the equipments
   that leaves it out; except a `main_energy_meter`, which takes the place of the meter that took
   its place last among those that are neither a main nor a production meter (logged `energy:
   <name> counted in place of <other>`; the other's counters are dropped). When every place is held
   by a main or a production meter (possible only through type changes: Sowel refuses a second one
   on create only), the main meter is not counted, logged as above. A meter displaced this way is
   an untracked equipment like any other: when a place frees (the main meter deleted), it takes it
   at 0, its past gone.
3. **Places are checked** at the load, after every change of the equipments (created, updated,
   deleted, a binding added or removed, `deviceId` of a binding changed), after a device is deleted,
   and when a device gets its first `energy_total` (a meter bound before its plug's first counter
   report is tracked from that report, which sets its accounted value and credits 0), in the same
   call. A
   meter whose equipment is gone, or no longer qualifies (its `energy` binding removed, its device
   without `energy_total`), loses its place and its counters: a later meter starts at 0, never with
   another's past. A change of type keeps the place while the binding qualifies. A disabled
   equipment keeps counting (a reading, as Sowel).
4. Two equipments bound to one device are two meters, each crediting the same Wh.

### R2: The counters (core)

1. Each meter keeps `energy_hour`, `energy_day`, `energy_month` and `energy_year`: the Wh used
   since the start of the current local hour, day, month and year, in the home's time zone
   (`home.timezone`, UTC when unset; `settings/tz.rs`), whole Wh (`u64`).
2. **The credit is the device's counter difference**, never a sum of events: each meter keeps the
   counter value it has **accounted** for (`energy_total` in Wh, `round(kWh × 1000)`) and the id of
   the device it read it from. When that device's `energy_total` gets a value (a report, the
   callback of `Devices::measures_with`), the credit is `counter − accounted`, with spec 090's rules
   (`MAX_DELTA_WH` of `devices/registry.rs`): no accounted value yet (a new meter, a changed
   device) → 0 and the counter becomes the accounted value; a counter that went back, or a credit
   above 10,000 Wh → 0, the accounted value set again, a warning `energy: <name>: counter <went
   back|jumped by <n> Wh>, nothing credited`; otherwise the credit is added to the four counters
   and the accounted value moves to the counter. A credit of 0 changes nothing.
3. A meter that takes a place starts with the four counters at 0 and, as accounted value, its
   device's current `energy_total` when it has one (so its next report credits only what follows).
4. **Periods** (each counter carries the period it counts): the hour is the UTC instant of the
   current local hour's start; the day the local date (`YYYY-MM-DD`); the month `YYYY-MM`; the year
   `YYYY`. Before a credit, and at each turn of the engine (`Home::tick`), a counter whose period is
   not the current one is set to 0 with the current period. So a period that ended while the box was
   off is closed at the first turn after the start, and the credit of the first report after the
   start lands in the current periods (the 086 design: "Off across midnight: yesterday's day
   closed, the lump in today").
5. **Daylight saving and zone changes** follow from R2.4: a day of 23 or 25 local hours counts its
   Wh in one day (no Wh lost); a change of the time zone keeps the day, month and year counters when
   the local date is the same in the new zone, and starts them again otherwise (the open day follows
   the new zone); the hour counter is kept when the new zone's hour starts at the same instant.
6. **The clock not set** (a boot without network: the wall clock before `CLOCK_SET_AFTER_MS`,
   2020): nothing is credited and no period is changed; the counters loaded are served as they
   are. The Wh used meanwhile stay in the device's counter (the accounted value does not move). At
   the first turn with the clock set, the ended periods are closed (R2.4), then each meter whose
   device's `energy_total` is above its accounted value is credited at once (the Wh held aside
   during the wait), with R2.2's cap: a wait during which a meter used more than 10,000 Wh credits
   nothing and is logged (Sowel's rule per report, applied to the wait too).
7. **The clock going back** (a wrong time corrected): R2.4 applies as it does forward: a counter
   whose period changed starts again at 0. The Wh already counted in a longer period that stays the
   same (the month, the year) stay there. Nothing is credited twice: the credit is a counter
   difference.

### R3: What the API and the live events serve (core)

1. `GET /api/v1/equipments` and `GET /api/v1/equipments/:id` add, for a tracked meter, Sowel's
   `computedData` (`ComputedDataEntry[]`, `src/shared/types.ts`): four entries in Sowel's order,
   `{alias: "energy_hour" | "energy_day" | "energy_month" | "energy_year", value: <Wh, a whole
   number>, unit: "Wh", category: "energy", lastUpdated: <now, ISO 8601>}` (Sowel's provider stamps
   `now` too); `lastUpdated` is `null` while the clock is not set. An equipment that is not tracked
   has no `computedData` field (Sowel omits it when empty). The equipment events (`equipment.created`,
   `equipment.updated`) carry the `Equipment`, which has no `computedData`, as today.
2. `/ws`: `equipment.data.changed` with `previous: null` (Sowel's aggregator emits `previous:
   null`), one event for each of the four aliases of a meter, in that order:
   - after a credit, at most once a minute per meter (a credit within a minute of the meter's last
     emission is sent when the minute is over, at a turn of the engine);
   - at each change of local hour, for every tracked meter, credited or not (Sowel's rollover
     timer, issue 618), so an idle meter's counters reset on the screen;
   - when a meter takes a place (its zeros);
   - at the first turn with the clock set after a start or the clock's wait, for every meter (its
     counters after the ended periods are closed, R2.4), which also sets the hour the next hourly
     events are counted from. While the clock is not set, no hourly event is sent.
   The hour's reset and its events come at the first turn of the engine in the new hour
   (`Home::tick`, each turn of the radio loop, under a second apart).
   Built only when a client listens to the equipments (the live hub's rule).

### R4: Kept across a restart and a power cut (core, firmware)

1. **The content** `energy.json`: `{"version": 1, "meters": [<meter>...]}`, a meter being
   `{"equipmentId", "deviceId", "accountedWh": <number|null>, "hour": "<ISO instant>|null",
   "hourWh", "day": "YYYY-MM-DD|null", "dayWh", "month": "YYYY-MM|null", "monthWh",
   "year": <number|null>, "yearWh"}` (camelCase, ids as Sowel's UUID strings). About 330 bytes a
   meter, at most `MAX_ENERGY_FILE_BYTES` = 8,128 bytes (5 meters fit in under 2 KB).
2. **Written** by the saver (`engine/saver.rs`, on the box its `saver` thread), on its own interval
   `ENERGY_WRITE_INTERVAL_MS` = 30 minutes (the user, 2026-12-01), when something changed since the
   last write (a credit, a period closed, an accounted value set, a place taken or freed); and at a
   stop, a flush (`saves flush`) and before an update's restart, as the readings. Never before the
   clock is set but at a stop (the saver's clock gate); when the clock is set the 30 minutes start
   from then. **Except**: a meter that takes a place, or whose accounted value is set for the first
   time (R1.3), makes the content due at the next turn, not 30 minutes later, so a cut in its
   first 30 minutes never loses its starting point (one extra write per meter placed). A write that fails is shown as any save's and tried again at the next interval.
3. **On the box**, `energy.json` is a slotted name of spec 089 (D116), in a slot file of its own,
   `energy.slots`: one region of two slots of 2 sectors (8 KiB each, a payload of at most 8,128
   bytes), 16 KiB in all, made at the first write (the saver's thread) and kept open for the
   whole run, never synced or closed. A save of under 4,032 bytes writes one sector: the slot's
   first sector, with its header and CRC, written last (089 R1.5). A power cut during it tears that
   slot only; the other slot, the previous write, is read at the next start. Every rule of 089
   applies (the newest valid slot, the CRCs, `slots: energy.json: seq <n> in slot A|B, the other
   ...` at the first read, `flash: <n> writes since boot (energy.json, <ms> ms: write <a>, sync 0,
   names 0)` after each save, `slots: <reason>, saving as files` and the plain file when the slot
   file cannot be made). The Mac host keeps `energy.json` as a plain file, as the other names.
4. **Loaded** at the start, after the devices and the equipments: never an error. A missing content
   starts every meter at 0; one that cannot be read, is not JSON, has another `version` or is over
   its cap is logged once (`energy: file ignored: <reason>`) and treated as missing. An entry whose
   equipment does not exist or no longer qualifies (R1.3), past the fifth, or a second entry of one
   equipment, is skipped (one line with the count). Then the places are checked (R1.3).
5. **What a power cut or a restart costs**: nothing in Wh, once the meter's first write is done
   (R4.2's exception: at the next turn after it takes its place; a cut before that turn, under a
   second, starts it again from the counter then). The counters and the accounted value are
   written together; at the first report after the start the credit `counter − accounted` brings
   the counters back to the device's figures, whatever was written last. What a power cut can move
   is **where** up to 30 minutes of Wh are counted: in the period current at that first report (an
   hour, or a day across midnight), not in the one they were used in. A gap above 10,000 Wh
   (spec 090's cap, Sowel's) credits nothing and is logged.

### R5: Reset and restore (core, firmware)

1. A **factory reset** removes `energy.json` (on the box: its region emptied, 089 R2.3, as
   `device-values.json`) and empties the meters in RAM.
2. A **restore** neither brings nor removes `energy.json` (it is not in the archive): at the start
   after it, the entries of equipments that are not in the restored home are skipped (R4.4); a home
   restored onto its own box keeps its counters, and the next report credits from the box's own
   accounted value.

### R6: The equipment page (interface)

1. Sowel's Energy card (spec 196 of Sowel, `ui/src/pages/EquipmentDetailPage.tsx` at its line
   ~596): on the page of a `main_energy_meter`, an `energy_production_meter`, or a submeter
   (Sowel's `isSubmeterEquipment` of `ui/src/lib/metering.ts`: an `energy_meter`, or any other type
   but the main and production meters with a numeric `power` or `energy` binding), a card titled
   "Energy" ("Énergie") with two sections, hidden when neither has anything to show:
   - Sowel's `EnergyDataPanel`, ported unchanged, as a section: "Consumption" ("Production" on a
     production meter) and four tiles, current hour, today, this month, this year, each in Wh or
     kWh as Sowel's `formatEnergyParts` gives it; shown when `computedData` has them;
   - Sowel's `ElectricalMeteringPanel`, ported unchanged, as a section: power, voltage, current and
     power factor, each when bound, power and its group shown as a dash with "outdated" and its age
     when the reading is stale (the freshness rule of `lib/power-reading.ts`, already ported).
2. The counters follow the live events (`useEquipments` already merges an `equipment.data.changed`
   whose alias is not a binding into `computedData`).
3. The ported helpers: `lib/metering.ts` (`isSubmeterEquipment` and what it needs), and in
   `lib/energy-meter-display.ts` the pickers and `formatWatts` that spec 091 cut; Sowel's texts in
   English and French for the card and the panels.
4. The Values card, the 24 h sparklines and the bindings list stay as they are.

## Living spec delta

All in `docs/living-spec/README.md`, section by section.

### "Keeps devices, in Sowel's format" (the saves, ~line 85-135)

- Changed: "In steady running with nothing changing state the box makes about 2 saves an hour (the
  readings and `recipe-state.json`)" → "... about 2 saves an hour (the readings and
  `recipe-state.json`), and 2 more when an energy meter moved (`energy.json`, see "Counts
  energy")".
- Changed: the slots paragraph: "the readings (`device-values.json`) and the recipes' state
  (`recipe-state.json`) are not files of their own: each is kept in two slots of `state.slots`" →
  adds "and the energy counters (`energy.json`) in two slots of `energy.slots`, a file of 16 KB of
  its own, made at its first save and kept open the same way"; the line `slots: <reason>, saving as
  files` and the first-read line name any of the three.
- Changed: "A power cut loses at most ..." → adds "and moves at most the last 30 minutes of a
  meter's Wh into the hour or day current at its next report (never a Wh lost, see "Counts
  energy")".
- New (~line 436, after the reporting pace of the counter's paragraph, which stays true of the
  device's own `energy`): "An equipment that binds a meter's `energy` counts its hour, day, month
  and year from the counter: see "Counts energy"."

### New section "Counts energy" (after "Organises the home in zones and equipments")

- New: the tracked meters (R1: an `energy` binding on a device with `energy_total`, 5 at most,
  the places, the main meter's precedence, the log lines); the four counters and their periods in
  the home's time zone (R2, with daylight saving, a zone change, the clock not set, the clock going
  back); the credit as the counter's difference with spec 090's cap; `computedData` on the
  equipment answers and the `equipment.data.changed` events and their pace (R3); `energy.json`,
  its content, its 30-minute write, `energy.slots` on the box and what a restart or a power cut
  costs (R4); the factory reset and the restore (R5).

### "Organises the home in zones and equipments"

- New: "A tracked energy meter's answer has Sowel's `computedData` (see "Counts energy"); no other
  equipment has the field."

### "Backs up and restores the whole box"

- New: "The energy counters (`energy.json`) are not in the archive; a restore keeps the box's
  counters of the equipments the restored home still has (same ids) and drops the others. A factory
  reset removes them."

### "Shows the home in the browser" (Equipment page, ~line 1943)

- New: "An energy meter (main, production, or a submeter: an `energy_meter`, or any other type with
  a numeric `power` or `energy` binding) has Sowel's Energy card: its counters (current hour,
  today, this month, this year; "Production" on a production meter), shown when it is tracked, and
  its live power, voltage, current and power factor (each when bound; a dash, "outdated" and the
  age when the power is stale). The card is hidden when neither has anything to show."
- Changed (~line 1774, dashboard tile; ~line 1824, the room's row): "never an energy figure: no
  surface reads `energy`" → "never an energy figure (the counters are on the equipment's page)".

### "Checks the Sowel contract"

- Changed: the interfaces checked gain `ComputedDataEntry`.

### "Stays within a memory budget"

- Changed: the worst case counts `MAX_ENERGY_METERS` meters and the content at its cap.

### docs/sowel-subset.md

- Changed (~line 309, "Not ported for these types"): "the energy computed data (day, hour, month)"
  → removed; a paragraph "Energy counters" added: `computedData` with `energy_hour`,
  `energy_day`, `energy_month`, `energy_year` (Wh) for the tracked meters, and the differences of
  value (D121): 5 meters; only equipments with an `energy` binding on a device with a counter
  (Sowel also enrols a power-only submeter and an `energy_meter` with no binding, at 0); the credit
  from the device's counter, not a sum of stored points; events at most once a minute per meter
  (Sowel: 5 s after each `energy` event) and at each hour; `lastUpdated` `null` before the clock
  is set.
- Changed: the interfaces list gains `ComputedDataEntry`.

### docs/decisions.md

- New: D121 (this spec's choices: the counters as a slotted JSON name in `energy.slots`, the credit
  as the counter difference, the 30-minute write, not in the archive).

### No longer true

Searched: `computedData`, `energy computed`, `never an energy`, `no surface reads`, `state.slots`,
`max_files`, `2 saves an hour`, `Nothing sums`, `energy.bin`, `EnergyDataPanel`,
`ElectricalMeteringPanel`, in `docs/`, `README.md`, `CLAUDE.md`, `.claude/`, `ui/src`, `crates/`,
`firmware/src`.

- `docs/living-spec/README.md` ~1774 and ~1824: "never an energy figure: no surface reads `energy`"
  → as above.
- `docs/sowel-subset.md` ~309: "the energy computed data (day, hour, month)" in "Not ported" →
  removed, and the "Energy counters" paragraph.
- `docs/memory-budget.md` row "The slots of `state.slots`": "the mount's 6 file slots (`max_files`,
  2 more than before)" → 7 file slots, the kept `energy.slots` added; a new row for the meters
  (0.6 KB), the content's write (2 KB transient), the file slot (4.6 KB held) and the flash writes
  (at most 48 a day plus stops, flushes and meters placed; about 91 erases a sector in 10 years).
- `docs/architecture.md` "Data" (~line 123): `energy.json` added to the host's files and, on the
  box, `energy.slots`; the core's blocks table gains `energy/`.
- `firmware/src/storage.rs:83-85` comment "6: the kept `state.slots`, the probe's ..." → 7, with
  `energy.slots`.
- `ui/src/components/equipments/EquipmentDetailPage.tsx` header comment: "Cut: ... the panels of the
  other types (shutter, thermostat, gate, energy, ..." and "the energy meters show their readings in
  the bindings list as stored" → the Energy card ported (spec 096).
- `ui/src/lib/energy-meter-display.ts` header: "Cut: the voltage, current and power-factor pickers
  and `formatWatts` (no surface ..." → ported back.
- `docs/living-spec/README.md` ~1943, Equipment page: no sentence says the energy meters' readings
  are only in the bindings list (that wording is the page component's header comment, below); the
  Energy card is added as written above.
- `docs/specs-index.md`: the row of 096 added (in progress).
- `specs/086-energy/spec.md` is a design kept as written; this spec records where it departs
  (item 1 of "Decided in autonomy"), the roadmap's Energy row points here.
- `docs/roadmap.html` (on `main`, D101, by the session): the Energy row's "First of Next: 086b ..."
  → 086b in progress, spec 096.

## Acceptance criteria

- [ ] A simulated plug bound to an `energy_meter`: after reports of 12.340, 12.400 and 12.520 kWh
      the page shows this hour 180 Wh, today 180 Wh, this month 180 Wh, this year 180 Wh, and
      `GET /api/v1/equipments/<id>` has the four `computedData` entries in Sowel's shape.
- [ ] Across an hour boundary the hour counter starts again at 0 (an event for every meter at the
      boundary) while the day keeps its sum.
- [ ] A stop and a start (the Mac host, Ctrl-C), then a report: the four counters equal the device's
      counter difference since the first report, to the Wh; nothing counted twice.
- [ ] A power cut (the Mac host killed with `kill -9`, nothing written since the last 30-minute
      write), then a start and a report: the same, to the Wh.
- [ ] In the core tests, a power cut during the write of the slot (the in-memory medium that cuts a
      write, `tests/power_cut_slots.rs`'s): the previous slot is read and the next report brings the
      counters back to the device's difference.
- [ ] A sixth equipment with an `energy` binding is not counted (one log line); a main meter made
      then takes the place of the last plain meter.
- [ ] `sowel_contract.rs` checks `ComputedDataEntry` against Sowel's snapshot and passes.
- [ ] `memory_worst_case.rs` counts 5 meters and the content at its cap and stays under the
      engine's worst-case ceiling of 1 MiB (living spec "Stays within a memory budget"), not
      raised; `memory_ceiling.rs`'s realistic home stays under 300 KB.
- [ ] The interface's first load (143.9 KB gzip after spec 094) grows by about 3 KB (the two panels,
      `metering.ts`, the pickers, the texts) and stays under the 150 KB line of `docs/design-system.md`
      that moves the detail panels to a lazy chunk (the budget is 170 KB); the figure is written
      there; the Energy card's test passes.
- [ ] Validate command green (`sh scripts/validate.sh --pre-merge`).
- [ ] At the user's next box session (no flash tonight): with a real metering plug as a meter, the
      `flash:` lines show at most two `energy.json` saves an hour, each `sync 0, names 0`, the slot
      file made once (`slots: energy.slots made in <ms> ms`); after the plug is unplugged and
      plugged back and the box cut and restarted, the day's counter equals the plug's own counter's
      difference.

## Edge cases

- **A counter that goes back** (a plug reset) or **jumps** above 10,000 Wh: 0 credited, accounted
  set again, a warning (R2.2). A counter equal to the accounted value: nothing.
- **A restart mid-hour**: the hour's Wh before the last write are in the file; those after are
  credited at the first report after the start, in the current hour if it is the same one.
- **A power cut during the write**: 089's slots; the previous write is read; the credit at the next
  report brings back what the lost write had (R4.5).
- **Clock not set** (1970 after a boot without network): no credit, no period change; counters
  served as loaded with `lastUpdated: null`; at the clock's setting the ended periods close and the
  Wh held in the device's counter are credited at once (R2.6).
- **Day, month and year rollover** in the home's time zone, including 31 December to 1 January and a
  daylight-saving night of 23 or 25 hours (R2.4, R2.5).
- **Off across midnight or a month's end**: the ended periods are closed at the first turn after
  the start; the lump of the off time is in the new period.
- **The bound + 1**: a sixth qualifying equipment is not counted, logged; a main meter takes the
  place of the last plain one (R1.2).
- **A meter removed** (equipment deleted, its `energy` binding removed, its device unpaired or
  without `energy_total`): its place freed at once, its counters dropped; the file follows at the
  next write; a new meter starts at 0 (R1.3).
- **A binding moved to another device**: the accounted value is the new device's counter (0
  credited).
- **Two equipments on one device**: two places, the same Wh in each.
- **The file missing, of another version, unreadable, or over its cap**: counting starts again at
  0 from the devices' counters; the start never fails (R4.4).
- **The time zone changed**: R2.5.
- **The slot file cannot be made** (a full partition): the saves of `energy.json` fall back to a
  plain file (089 R3.3), logged.
- **An update rolled back** to an older release: it never opens `energy.slots` (an unknown file);
  the counters come back when this release starts again.

## Sowel contract

Mirrored, a subset (Sowel at `origin/main` `cb595679`):

- `ComputedDataEntry` (`src/shared/types.ts:632`: `alias`, `value`, `unit?`, `category?`,
  `lastUpdated: string | null`) in `computedData?` of `EquipmentWithDetails` (`types.ts:672`),
  omitted when empty (`src/equipments/equipment-manager.ts:590`).
- The aliases, units and category of `src/energy/energy-aggregator.ts:357-395`
  (`getComputedDataForEquipment`): `energy_hour`, `energy_day`, `energy_month`, `energy_year`, `Wh`,
  `energy`; the events of its `emitCumuls` (`equipment.data.changed`, `previous: null`); its
  hourly rollover (`scheduleRollover`, issue 618); its enrolment test (`alias === "energy" &&
  category === "energy"`).
- The interface: `ui/src/components/equipments/EnergyDataPanel.tsx`,
  `ElectricalMeteringPanel.tsx`, `ui/src/lib/metering.ts` (`isSubmeterEquipment`),
  `ui/src/lib/energy-meter-display.ts`, and the Energy card of `ui/src/pages/EquipmentDetailPage.tsx`
  (~596-620).

Differences of value, each in `docs/sowel-subset.md` with D121: at most 5 meters; enrolled only
with an `energy` binding on a device with a counter (Sowel also enrols a power-only submeter, 086f,
and an `energy_meter` with no binding, at 0); the counters from the device's counter difference
(Sowel sums its stored points in InfluxDB: the same figure in steady running, and the box's is
right after a gap); events at most once a minute per meter (Sowel: 5 s after each `energy` event);
`lastUpdated` `null` before the clock is set. No new route, event or name.

## Decided in autonomy

1. **The counters as a JSON payload in 089's slots, not 086's binary `energy.bin`.** 086 R8 planned
   a 68 KB binary file of 17 sectors each with its own version, sequence and checksum; 089 has since
   built exactly that guarantee (A/B slots, a sequence, two CRCs, written in place in a file kept
   open, checked on the box by a power cut). The head of 086b is under 2 KB, so it is one slotted
   name, `energy.json`, written by the saver like the readings: no new format, no new writer, the
   same `flash:` lines, the Mac host a plain file. 086c (the half-hour and daily log, a ring of
   sectors, not A/B slots) decides its own layout; the slot region's cap (8,128 bytes) leaves room
   for it to add today's half hours to this payload without changing the file.
2. **A slot file of its own (`energy.slots`), not a third region of `state.slots`.** A third region
   changes `state.slots`'s size, which 089's rule remakes: the readings and the recipes' memory lost
   at the update, and again after a rollback to an older release (D54), which remakes it at its
   size. A file of its own is ignored by an older release and needs no migration. Cost: the mount's
   `max_files` 6 → 7 (the file is kept open), about 4.6 KB more held (089's figure per file slot),
   written in `docs/memory-budget.md`.
3. **The credit is the device's counter difference** (`counter − accounted`), not a sum of the
   `energy` deltas: the same figure in steady running, and exact after a restart, a power cut or
   the clock's wait whatever the readings file (`device-values.json`, written hourly) holds. The
   meter's accounted value lives in `energy.json`, independent of spec 090's baseline.
4. **Write every 30 minutes when changed.** 086's increment table says "one in-place write an hour";
   the user decided 30 minutes on 2026-12-01 (086's "Open questions", and its budget row). The box
   check therefore expects at most two `energy.json` saves an hour.
5. **Places**: 086 R2's "when the 8 are taken ... replaces the last one in Sowel's submeter order"
   predates the user's 5. Simplified: the first five keep their place; only a main meter can take
   one, from the meter tracked last that is neither main nor production. Sowel caps neither; the
   box's 5 is a bound (D121).
6. **Not in the backup archive.** 086 R8 put `energy.bin` in it ("left to the session"). For the
   counters alone it costs more than it gives: the archive's file list changes (an older release
   refuses an archive with an unknown file), the box's export cannot read a slotted name today
   (`backup_files.rs` `open` reads the plain file), and a restored month would be credited from an
   old accounted value. Instead the box keeps its own counters across a restore for the equipments
   that still exist (R5.2). 086c, which brings 26 months of history worth restoring, decides again.
7. **Events at most once a minute per meter** (086 R2), and at each hour; Sowel's 5-second
   debounce would send up to 4 events per counter report (a report every 60 to 300 s per data):
   the minute is the box's live-queue budget.
8. **The equipment page's Energy card with both of Sowel's panels**, ported unchanged (086 R1's
   "Sowel's `ElectricalMeteringPanel` (086b) shows the four figures"); the dashboard tile's energy
   figure is left to the inbox (Out of scope).
9. **A disabled equipment keeps counting** (Sowel's aggregator ignores `enabled`).
10. **`lastUpdated` is `now`**, as Sowel's provider, and `null` before the clock is set.
11. **The first write of a new meter at once** (the spec review): otherwise a cut in its first 30
    minutes loses its starting point and the Wh since. One write per meter placed.
12. **The cap applies to the clock's wait and to a restart**, as to any report (spec 090, Sowel).
13. **Departures from 086 named**: 086b's "needs the binding rules of the meter types" is met
    (spec 091, done); 086 R2's "when the 8 are taken" predates the user's 5 (item 5); 086's head of
    "2 sectors, 8 KB" is here a 16 KiB file: two slots of 2 sectors, of which a write touches one
    sector, the second sector of each slot kept for 086c (item 1).
14. **D121** records these choices (written now on this branch; D119 is spec 093's, D120 spec 094's).

## How the user will check it

**On the Mac, now** (no box): a new synthetic scenario `scenarios/energy-meter.json` (one plug
whose counter grows by a known step every 5 simulated minutes for 2 hours) and
`scenarios/energy-meter-restart.json` (the same plug, its first report above the first run's last).

1. Start a few minutes before the hour: `cargo run -p solite-host -- --sim scenarios/energy-meter.json
   --serve --speed 10`, then in the interface create an equipment "Energy meter" on the plug (or
   `POST /api/v1/equipments` with `type` `energy_meter`). Its page shows the Energy card: power,
   voltage, current, power factor, and the four counters growing at each report; `curl` of
   `/api/v1/equipments/<id>` shows `computedData`.
2. At the hour, the hour counter goes back to 0 and the day keeps its sum.
3. Ctrl-C (a stop writes `energy.json`), then start with `scenarios/energy-meter-restart.json` on
   the same data folder: at its first report the counters grow by exactly the counter's difference.
4. Kill the host with `kill -9` (a power cut: nothing written since the meter's first write or the
   last 30-minute one), start it again: the same, to the Wh.

**On the box, at the user's next box session** (no flash tonight, the user's yes to flash): a real
metering plug as an energy meter for a few hours, `box.sh log` read for `slots: energy.slots made`,
the `flash: ... (energy.json, ...)` lines (at most two an hour, `sync 0, names 0`); the box
unplugged during a write and plugged back; the page's day counter against the plug's own counter's
difference.
