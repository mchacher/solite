# Spec 116: history-store

## Context

Roadmap row 3, "A year of history on the box" (the user, 2026-12-10 and 2026-12-11). The box keeps
24 hours of half-hour means in RAM for at most 8 series (spec 067, D94), lost at every restart.
For the month alone in an annex, the person must be able to read back what happened: the
temperature of the last week, the coldest days of the winter, after a power cut too. The store's
ring is also what the Energy row (086c to 086g) builds its 5 years of energy on.

The engine's worst case has 1,447 bytes left under its ceiling, which is not raised (D23, D129):
the history cannot be held in RAM. It lives in a file of the data partition (5.9 MB, about
0.6 MB used), written once an hour, and is read from the flash when a page asks for it.

## Goals

1. The numeric measures of the equipments kept on the box: every 5 minutes for 7 days, and one
   minimum, mean and maximum per day for one year, across restarts.
2. On the equipment page, the curve of each measure over 6 hours, 24 hours, 7 days, 30 days or a
   year, as Sowel's history panel.
3. Sowel's history routes answer from the store, so Sowel can read the box's history as its own.
4. A power cut loses at most the hour in progress, never a closed day.

## Out of scope

- Energy (the Wh delta, `energy_total`): its store, its routes and the Energy page are the Energy
  row (086c to 086g, rewritten on this store's ring); this spec builds the generic ring it uses.
- Booleans and enums (motion, contact, light state, pilot wire), which Sowel records for its room
  bands: roadmap inbox.
- The health series of spec 112: they keep their own ring and `health.slots`.
- The history in the backup file (decided in autonomy, below).
- Zone history (`/history/zone/...`), Sowel's `status`, `retention`, `bindings` and the `PUT`
  flag: still 404. Choosing per binding what is recorded (Sowel's `historize` override): the
  default rule only.

## Decided in autonomy (2026-12-13, the user: "prends les meilleures décisions et avance en autonomie")

- Energy only reserved (the ring module is generic), filled by the Energy row.
- What is recorded: **Sowel's default rule** (`src/shared/history-defaults.ts`, `resolveHistorize`
  with no override), numeric data only, less `energy`: lights' brightness and colour are not
  recorded, as in Sowel. Up to 32 series.
- Measures not in the backup; **a restore leaves `history.ring` as it is**: restored onto its own
  box, a home's curves continue (its equipment ids are kept, as the energy counters are, D121);
  on another box they start empty.
- A cut never loses a closed day: each day sector has two copies A and B (spec review, question 1).
- If the engine's worst case does not fit with 32 series: `MAX_SERIES` goes to 24 and D145 says
  so; the ceiling is never raised (spec review, question 4).
- 5-minute means kept 7 days (Sowel's raw bucket keeps 7 days too), days kept 371.
- Days are UTC days, as D94 and Sowel's InfluxDB `1d` windows.
- The interface's ranges are Sowel's four (6 h, 24 h, 7 d, 30 d) plus "1 year".
- A new decision, D145, records the store (format, cadence, bounds, divergences); D94 is replaced.

## Requirements

### R1: What is recorded

1. A reading of a **numeric** device data bound to an equipment is recorded under its (equipment,
   alias) when Sowel's default rule says so: its category is one of `CATEGORY_DEFAULTS_ON`, or its
   alias one of `ALIAS_DEFAULTS_ON` (`setpoint`, `power`), and its alias is not one of
   `ALIAS_DEFAULTS_OFF`; less the category `energy` and the alias `energy_total` (the Energy
   row's). The box's categories in that set today: `temperature`, `humidity`, `pressure`,
   `luminosity`, `power`, `voltage`, `current`, `shutter_position`, `battery` (and the outdoor,
   device, rain, wind, CO2, VOC and noise ones if a device brings them). Booleans and texts are
   not recorded. The rule is one function in the core (`history::recorded`), its sets copied
   from Sowel's file and named in `docs/sowel-subset.md`.
2. Nothing is recorded before the history is **ready** (R2.6): the clock set, the directory read,
   the hour in progress loaded back. A reading that is not finite is ignored, nor one that is not finite as an `f32` (1e39 would be stored as infinity).
3. At most **32 series** (`MAX_SERIES`). A new series takes a free place; when none is free, the
   series whose binding no longer exists (equipment deleted, binding removed) are freed first; if
   none is, the new series is not recorded: a `debug` line each time, and one `warn` line per run
   the first time the store is full (`history: 32 series taken, <equipment>/<alias> not
   recorded`). A flag "full, nothing to free" spares the check at each reading; it is cleared when
   an equipment or a binding is removed.
4. An alias longer than 64 bytes is not recorded (the directory's field; aliases are at most 32
   characters, so this only guards a non-ASCII alias).
5. A place carries `since`, the hour its series started. A place freed and reused never shows the
   old series' data: every read and every day close ignores the cells of hours before `since`.
6. Two series whose 64-bit hashes (FNV-1a over the equipment id's 16 bytes and the alias) collide
   cannot both be recorded: the second is not recorded and logged (a 1 in 2^64 chance).
7. A series follows its (equipment, alias), as Sowel's InfluxDB tags: an equipment renamed, or a
   binding's device changed, keeps its series; a binding removed then bound again with the same
   alias keeps its place while it was not freed.

### R2: How it is stored (the ring file `history.ring`)

1. **One file** of the data partition, `history.ring`, of a fixed size, kept open on the box and
   never synced nor closed while in use, as the slot files (D116): every write is **whole 4 KiB
   sectors at sector-aligned offsets**, so FatFS writes each straight to the partition and never
   the directory or the allocation table (D116's argument and its accepted risk, the
   wear-levelling layer moving sectors, hold unchanged). Layout, little-endian:
   - **directory**: sectors 0 and 1, copies A and B used in turn: a header (magic `HRD1`, version
     1, the **file id**, a `sequence`, a CRC-32 of the header and entries) and 32 entries
     (equipment id 16 bytes, alias length and up to 64 bytes, `since` u32). The valid copy with
     the higher sequence is the directory; neither valid: no directory (no series).
   - **hour records**: 168 sectors (7 days), the hour `h` (whole hours since 1970-01-01 UTC) in
     sector `2 + h % 168`: a header (magic `HRH1`, version, file id, `h`, header CRC) then 32
     **cells**, one per place: the 12 five-minute means of that hour as `f32` (NaN: no reading)
     and a CRC-32 of the cell's 48 bytes with `h` and the place's index. 1,696 bytes used.
   - **day sectors**: 53 pairs of sectors (A and B), the UTC day `d` (whole days since 1970-01-01)
     in group `g = d / 7`, pair `g % 53`, record `d % 7` of the sector: a sector header (magic
     `HRY1`, version, file id, `g`, a `sequence`, header CRC), then 7 records of 32 cells (min,
     mean, max as `f32` and a CRC-32 of the 12 bytes with `d` and the place's index). The valid
     copy (header CRC, file id, `g`) with the higher sequence holds the group. 371 days.
   (2 + 168 + 106) × 4096 = **1,130,496 bytes**.
2. **The file id**: a random `u32` drawn when the file is made, written in the directory and in
   every header. A header whose file id is not the directory's, whose magic or CRC is wrong, or
   whose number is not the one its place holds now (an older week, an older year) is no data; a
   cell whose CRC is wrong is no data (a sector torn while programmed, partly old and partly new,
   never reads as values). A file made again (factory reset, a lost file) never shows the old
   one's data.
3. **In RAM** (inside the home), one allocation: for each place, its hash, its `since`, the 12
   five-minute means of the hour in progress (the current one a running mean with its count);
   the number of that hour; the bits of places added or freed since the directory was written;
   the "full" flag. About 2.1 KB for 32 places, in place of spec 067's 1.9 KB. The names live in
   the directory on the flash; when the directory is written, the names of places added are found
   by hash among the equipments' bindings (a place whose binding is gone by then is freed).
4. **The hour boundary**: the first reading of hour `h+1` while hour `h` has not been taken by
   the saver moves `h`'s cells into a **closed hour** buffer (32 cells, 1.7 KB) and starts `h+1`.
   The closed hour waits there until the saver writes it, or until `h+1` ends unwritten: then it
   is lost (logged `history: hour <h> lost: <reason>`) and `h+1` takes its place. The worst case
   counts the buffer full.
5. **Once an hour**, at its first tick after the hour ends (the saver's thread), the saver takes
   the closed hour (or the hour just ended when no reading of the next came) with the home's lock,
   lets the home go, then writes, in this order: the directory (when places were added or
   freed: the current copy read, the changed entries put, the other copy written); then the hour
   sector. If the directory write fails, the hour is not written (both tried again at the next
   tick). The generation is compared before the writes: a taken hour of a generation the home has
   left is dropped, not written. **The days are closed apart**, on a tick where no hour is waiting
   and no write failed: every day before today, back to 7 days (`CLOSE_DAYS_BACK`), that is not
   closed yet is **closed**, whether or not a reading came in its last hour. The saver keeps the
   last closed day in RAM (started by the first pass after the file is known, R2.7); for a day it
   reads the 24 hour headers (no hour record of that day: no record needed, nothing written; an
   hour sector taken by a later week, the day 7 back: left alone, its record would be partial; a
   day record already there: nothing written), then reads the day's 24 hour cells place by place
   (one hour record at a time, 1.7 KB), accumulates 32 × (min, max, sum, count) of the 5-minute
   means at or after each place's `since` (the home's now), and writes the day's group sector to
   the other copy (both copies read, the record put, the sequence raised). **A day close that
   fails has its own retry time** (`RETRY_MS`, apart from the hour writes') and never holds an
   hour write nor a making; its state is dropped when the file id or the generation changes. The
   saver's transient buffers: a write's sectors (directory, hour that ended, hour in progress, up
   to 12 KiB) are dropped before a day closes; a day close holds the two copies of its sector
   (8 KiB), the sector built (4 KiB) and one hour record (1.7 KB); the figures measured with every
   client alive are in R5.1. Never held with the slot files' 8 KiB (the saver writes one file at a
   time).
6. **Ready at start**: the saver, at its first tick with the storage, reads the directory (the
   hashes and `since` into RAM; `history: <n> series, ring <file id>` or `history: no ring yet`);
   then, at its first tick with the clock set, reads the current hour's record if it exists and
   loads its cells back into RAM, then sets the history ready. Readings before ready are not
   recorded (a few hundred milliseconds after the clock is set). After a clock jump forward or
   back over one hour while running, the hour in progress restarts at the new time, as spec 067.
7. **Catch-up**: the first pass of R2.5's day closing after the file is known (the history ready,
   the ring present) is the catch-up of a box that was off at midnight: the same rule, from 7 days
   back, closes the days whose hours are in the file and whose record is not. A day with no hour
   record in the file, or whose hours a later week took, is not closed.
8. **A stop that saves** (software restart, update, `saves flush`) writes the closed hour and the
   hour in progress as they are; a failure at a stop is logged, never the stop's error.
9. **A power cut** loses the hour in progress (RAM), the closed hour not yet written, and at worst
   the record being written: its cells read as no data. A cut during a day sector's write leaves
   the other copy, which holds every day of the group closed before.
10. A write that fails is logged and tried again at the next tick. On a read or write error the
    box reopens the file's handle and retries; it **never remakes** the file for an error. The
    file is made when the core finds it missing (none at start, or removed by the factory reset),
    or removed and made again when its size is not `FILE_BYTES`; a making that fails (partition
    full: the free space read with `usage()` first) is tried again at most once a day; meanwhile
    the RAM keeps recording and the routes answer the hours in RAM. **The making never outlasts the
    stop's 15 s wait for the saver**: it extends the file to its size without writing its data (on
    the Mac `set_len`; on the box a seek past the end of the new file, which ESP-IDF's `lseek`
    turns into a stretched cluster chain with no sector written, where `ftruncate` writes zeros: D145
    has the reading of the sources), then the first write puts the directory and the hour in. The
    sectors the making does not write hold whatever the partition held: the file id and the CRCs
    make them no data (R2.2), and the first write puts the new directory in both copies, so an
    older ring's directory copy, valid and of a higher sequence, never wins. The size is checked after the extension; one that is wrong fails the
    making (tried again after a day).
11. `saves hold` holds the hourly write; a hold longer than an hour loses the hours after the
    first closed one (R2.4), and the box says so in its log. Each write counts in `flash:`.
12. **The factory reset** removes `history.ring` and empties the places, and raises the history's
    **generation**: an hour or a day the saver took before the reset is dropped, not written. On
    the box the open handle is closed before the removal; a removal asked while a save holds the
    file is left pending and done by the holder (the slot files' pattern,
    `firmware/src/slot_files.rs`). The ring is not in the backup (R2.13), so no backup reads it and
    the removal never waits for one (the energy's pattern, `home/energy_ops.rs`, is not needed). A
    write taken before the reset never restarts the history: it is dropped by the generation, and
    a write that finds the ring gone after the reset leaves the new home's history alone.
13. A **restore** does not touch `history.ring` (decided above).
14. The engine never reads or writes the flash itself: it asks the program's `Storage`. Three
    calls are added: `ring_size(name)` (the size, `None` when missing), `ring_read(name, ranges)`
    (several byte ranges in one call, the bytes back in order, at most 8 KiB per call) and
    `ring_write(name, size, sectors, make)` (whole sectors at aligned offsets; `make`: make the
    file of `size` first, refused when it exists). On the box every call runs on a thread whose
    stack is in internal RAM (D59): the saver's own thread, or, for an API worker, the permanent
    `impacts` thread through `JobStorage` (D98, D128), where history reads queue behind the
    impacts', dashboard's and accounts' calls.

### R3: The routes (Sowel's `src/api/routes/history.ts`)

Behind the home's password, as today; in safe mode as today (the routes are served, from what the
file holds): the safe mode starts no engine and no saver, so its home **reads the ring's directory
once at start** (`Home::history_read_directory`, in the thread that builds the home, whose stack is
in internal RAM, D59): the places and the file id are set, nothing is recorded or written, and a
missing file, one of another size or no valid directory leaves the history without a file.

1. `GET /api/v1/history/<equipmentId>`: `{"aliases": [...]}`, the aliases of the equipment that
   have a place in the store. Read from RAM only (no flash read).
2. `GET /api/v1/history/sparkline/<equipmentId>/<alias>`: `{"values": [...]}`, Sowel's 24 h
   sparkline: the means of the last 48 half hours (from the 5-minute means), the oldest first, at
   most 48, a half hour without readings skipped.
3. `GET /api/v1/history/<equipmentId>/<alias>?from=-24h&to=&aggregation=auto`: `{"points":
   [{"time","value"[,"min","max"]}...], "resolution", "dataType", "category"}`, `from` and `to`
   as today (ISO 8601 or relative `-30m`, `-24h`, `-7d`, `-365d`).
   - `raw`: the 5-minute means, `"resolution": "raw"`, in the last 7 days;
   - `1h`: per hour, `value` the mean and `min`, `max` of its 5-minute means, in the last 7 days;
   - `1d`: per UTC day, `value` the mean and `min`, `max` of the day's 5-minute means, today
     (computed from its hours) and the 370 days before;
   - `auto`: Sowel's `autoResolution` (`src/history/history-query.ts`) exactly, the range in hours
     **not rounded** (6 h 1 min is over 6 hours): `raw` up to 6 hours, `1h` up to 168 hours, else
     `1d`; for the category `power`, `raw` up to 24 hours, else `1h` whatever the length. Only the
     box's bounds differ: the `1h` points exist for the last 7 days (a `power` `auto` over 30 days
     holds the last 7 days of hours), and a `raw` over 48 hours is answered as `1h` (next).
   - **Bounds of an answer**: a `raw` range longer than 48 hours is answered as `1h`, and the body
     says `"resolution": "1h"`; at most 600 points (`MAX_ANSWER_POINTS`; a `1d` answer holds at most
     the 371 days kept).
   - Points exist only where data exists: past the retention, before `since`, an empty range or
     `from` after `to`: no points there. Unknown equipment 404, bad `aggregation` or date 400, an
     alias with no place `{"points": [], ...}` (as today). A missing file or a refused read: the
     points the RAM holds (the hour in progress and the closed hour), 200.
4. The query's flash reads run with the home's lock released: the route copies from the home
   what it needs (the place, `since`, the file id, the range, the hour in progress and the closed
   hour) into a ticket, lets the home go, reads the file (headers first, then only the cells of
   its place, in calls of at most 8 KiB), and writes the answer as text directly (no JSON tree,
   D140's rule), **streamed in pieces of about 2 KB** on the host and the box: the largest answers
   (576 `raw` points, 27 KB; 371 `1d` points, 24 KB) held whole put the worst case 28 KB over the
   ceiling (measured during the build).

### R4: The interface (equipment page)

1. Sowel's history panel (`ui/src/components/history/HistoryPanel.tsx`, its range selector and
   its line chart): one row per alias of `GET /history/:id` (the page's own category list for the
   sparklines is replaced by it), its human label and unit as the Values card's; one row open at a
   time, the first one open on arrival; a range selector **6 h, 24 h, 7 d, 30 d, 1 year**, 24 h by
   default; the chart of the open row, with the minimum to maximum band when the points carry them
   (`1h`, `1d`) and the resolution named under it ("5 min", "hourly", "daily").
2. The chart is an SVG of Solite's own (Sowel's uses recharts, over the interface's budget), in the
   Resources page's `HealthSparkline` idiom: a few time and value ticks, a hover or arrow-key
   readout of a point (time, value, min, max), Sowel's tokens only. The line joins consecutive
   points, as Sowel's, and breaks only where two are further apart than 1 hour (`raw`) or 3 steps
   (`1h`, `1d`).
3. The Values card's "Last 24 hours" sparklines stay (Sowel's), fed by the store, for the aliases
   of `GET /history/:id`.
4. No alias: no panel. Loading and error states as Sowel's (a spinner, the error text); no points:
   "No data for this period".
5. Cost: the panel, the selector, the chart and their utilities about 3 KB gzip. Both limits
   hold: the first load under 200 KB gzip (`npm run check:bundle`) and the whole packed interface
   under 195 KB gzip (`crates/ui-embed/tests/embed.rs`).

### R5: Memory, flash and budgets

1. RAM: the places (about 2.1 KB) and the closed hour (1.7 KB) in place of spec 067's 1.9 KB. The
   worst-case test fills the 32 places and the closed hour, then, **with the four page clients and
   Sowel's full queue alive**, runs the saver's two passes (a stop that writes the directory and
   two hours; a day later, an hour and a day close) and serves the two largest answers:
   **1,080,744 bytes, 600 bytes under the ceiling of 1,081,344, which is not raised** (the passes
   transiently hold at most about 18.5 KB at a stop and 14.7 KB for a day close, measured with the
   test's placeholder home counted). The peak itself is reached while the long lists stream; the
   passes and the largest history answer sit about 33 KB under it, and the 1,540 bytes over the
   first figure (1,079,204) are the closed hour, alive through that peak. The test counts one
   transient at a time, as every worst-case figure: a saver pass beside the HTTP workers' peak is
   not counted (a convention older than this spec, written in D145); the test's header lists the
   new bounds. If it did not fit,
   `MAX_SERIES` 24 (above).
2. Flash: one sector an hour, one more a day, the directory when a series comes or goes: about
   26 writes a day. Each hour sector is rewritten once a week (about 260 times in 5 years); a day
   pair takes the 7 writes of its week once every 53 weeks, about 4 per copy (about 20 in 5 years).
3. The box check's budgets (D39, `box.sh saves --budget`, `log --budget`): the history adds one
   write per hour of the run, one at a day close, one for the directory when the run pairs a
   series, two at a flush, and the making once (counted apart, its first time); D39's arithmetic
   and the box demo's budget say so.
4. On the box, the kept-open file takes one more of FatFS's file slots (`max_files` 8 → 9, about
   4.6 KB, D116's figure); the box check reads the internal RAM floor (`heap:` line).

### R6: Logs

At the start: `history: <n> series, ring <file id>` or `history: no ring yet`; a making:
`history: ring made in <ms> ms`; a write failure `history: cannot write hour <h>: <reason>`; a lost
hour `history: hour <h> lost: <reason>`; full: R1.3's lines; a day closed: `history: day
<YYYY-MM-DD> closed (<n> series)` at `debug`.

### R7: Spec 067's history replaced

The RAM history of spec 067 (8 series of 48 half hours) is removed; its three routes keep their
paths and shapes and answer from the store (R3).

## Living spec delta

### docs/living-spec/README.md, "Keeps the last 24 hours of the numeric data" (:2097-2123)

- Renamed **"Keeps a year of history of the numeric data"**, rewritten: Sowel's default rule (R1),
  at most 32 series; 5-minute means kept 7 days and a minimum, mean and maximum per UTC day kept
  371 days, in `history.ring` written once an hour, kept across restarts; a power cut loses at
  most the hour in progress, never a closed day; a stop that saves keeps it. A 33rd series not
  recorded; a series whose binding is gone freed when a place is wanted. Not in the backup; a
  restore leaves it; the factory reset deletes it. The three routes with their reach (R3). The
  equipment page's history panel (R4). The memory and flash figures (R5).

### docs/living-spec/README.md, the saves and their files (:80-150)

- New: `history.ring`, written in place, whole sectors, once an hour and once a day; its own
  kept-open file, not a slot file; the box check's write counts (R5.3).

### docs/living-spec/README.md, "Stays within a memory budget" (:3535-3580)

- Changed: the 24 h history's 1.9 KB → the history's places and closed hour, about 3.8 KB; the
  largest answers counted.

### docs/living-spec/README.md, backup, restore and factory reset (:1483-1510 and the reset)

- New: the history is not in the backup; a restore leaves it as it is; the factory reset deletes
  `history.ring`.

### No longer true

Sentences false once this lands, rewritten in the present tense in the same change:

- `docs/living-spec/README.md:2097-2123`: the whole "Keeps the last 24 hours" section → the delta
  above.
- `docs/architecture.md:46` ("the last 24 hours of the numeric data in RAM: at most 8 series of 48
  half-hour means ... no I/O") → the store, its ring, the saver's hourly block, the deferred read.
- `docs/design-system.md:61` (no history section among the deviations), `:71` ("`api/history.ts`
  keeps `getSparklineData` only"), `:118` ("the box serves an equipment's 24 h only, spec 067") →
  the panel ported with its SVG chart; the API's two calls; zone pills still without sparklines
  (the box serves no zone history).
- `docs/memory-budget.md:17` (the clause on spec 067's 1.9 KB) and `:84` (the 24 h history's row)
  → the store's rows (RAM, flash written, the making).
- `docs/sowel-subset.md:197-199` (the reach of the three routes) and `:390` (the history's
  differences) → R3's reach, D145's divergences.
- `crates/core/src/api/history.rs` and the files' doc comments that say "24 hours in RAM".
- D94 stays as written; D145 replaces it.
- Also searched: `history`, `24 hours`, `24 h`, `half hour`, `half-hour`, `sparkline`,
  `MAX_HISTORY_SERIES`, `spec 067`, `8 series` in `docs/` (roadmap and decisions excepted),
  `README.md`, `CLAUDE.md`, `.claude/`.

## Acceptance criteria

- [x] A temperature reported every minute for a simulated week reads back as 2016 five-minute
      points (three `raw` queries of 48 h and one of 24 h), 168 hourly points (one `1h` query of
      7 days) and 7 daily points, with means, minimums and maximums right.
- [x] After a stop that saves and a start, the curves are the same and the hour in progress
      continues; with the clock set late, the saved hour is loaded before any reading.
- [x] After a cut (no save at stop), only the hour in progress is missing; a cut during a day
      sector's write loses no closed day.
- [x] A series freed and its place reused shows none of the old series' data, in its hours and in
      its days.
- [x] A file made again (factory reset) shows no data of the old one; an hour taken before the
      reset is not written after it.
- [x] Sowel's three routes answer with Sowel's shapes from the store; `auto` picks Sowel's
      resolution; a 3-day `raw` is answered as `1h`; no answer over 600 points.
- [x] The equipment page shows the history panel with its five ranges and the chart, in Hybrid and
      Dark, on a phone width too.
- [x] The engine's worst case is under its ceiling, not raised; the interface under 200 KB first
      load and 195 KB packed.
- [x] One sector written an hour, one more a day (counted by the test's storage).
- [x] On the box: the paired temperature sensor's curve over 24 hours, kept after a restart (read
      over the API on 2026-12-28: every day since 2026-12-14 kept across four power cuts; the box ran
      the image of 2026-12-14, before main was merged in).

## Edge cases

- **The clock not set**: nothing recorded, no file made, the directory read.
- **The clock set late** after a restart: the saved hour loaded first (R2.6).
- **The clock goes back** under an hour: readings of a closed 5 minutes dropped; over an hour: the
  hour in progress restarts at the new time; a `since` after the current hour is clamped to it;
  records of the hours that did not happen are not served past `now` and are overwritten as their
  places come round. A start with the clock back reads the directory's `since` in the future and
  clamps it to the current hour (the series is not hidden until the clock passes it again).
- **The clock jumps forward** (box off for days): no records for the gap; the days of the last 7
  whose hours are in the file whole are closed (R2.7).
- **A day with no reading in its last hour**: closed all the same, at the first quiet tick of the
  next day (R2.5).
- **The file missing**: made at the next write (new file id); **of the wrong size**: removed and
  made again; **a read or write error**: handle reopened, retried, never remade.
- **The data partition full**: the making tried at most once a day; the routes answer the hours in
  RAM.
- **A record torn by a cut**: its cells no data; a day sector torn: the other copy holds (R2.9).
- **Both directory copies invalid**: no series; the store starts again with a new file id at the
  next write (the old records then never match).
- **32 series taken, none freed**: the 33rd not recorded (R1.3).
- **The hour boundary while the saver has not taken the hour**: the closed hour buffer (R2.4).
- **A hold over an hour**: the hours after the first closed one lost, logged (R2.11).
- **A reset while a write is in flight**: the write dropped by the generation (R2.12).
- **A restore**: the file untouched (R2.13).
- **An empty range or `from` after `to`**: `{"points": []}`; **`raw` over 10 days**: `1h` over
  the 7 days held.

## Sowel contract

- Types: `HistoryPoint`, `HistoryQueryResult` (`src/shared/types.ts`, around lines 547-590), the
  body's `category` added by `src/api/routes/history.ts`; the routes of
  `docs/technical/api-reference.md` (history section). Names and shapes unchanged.
- What is recorded: `src/shared/history-defaults.ts` (`CATEGORY_DEFAULTS_ON`, `ALIAS_DEFAULTS_ON`,
  `ALIAS_DEFAULTS_OFF`, `resolveHistorize` without override).
- Divergences (D145, replacing D94's): `raw` is the 5-minute mean (Sowel: every point); `min`
  and `max` are those of the 5-minute means; days are UTC; `raw` over 48 hours answered as `1h`;
  `auto` is Sowel's exactly, with a `power` range over 7 days answered as `1h` over the 7 days
  held; at most 600 points; retention 7 days of 5 minutes and 371 days of days; `energy`, booleans, enums
  and texts not recorded; no `historize` override; `status`, `retention`, `bindings`, the `PUT`
  flag and the zone routes not served.
- The interface ports Sowel's `HistoryPanel.tsx` and `TimeRangeSelector.tsx`
  (`ui/src/components/history/`), with a "1 year" range more and an SVG chart in place of
  recharts' `TimeSeriesChart`.

## How the user will check it

1. **On the Mac**: `solite-host --sim` with a scenario reporting a temperature and a power, sped
   up, plus a `history.ring` built by an ignored test (`crates/host/tests/history_demo.rs`) holding
   a year of a synthetic temperature: the equipment page's panel at 24 h, 7 d, 30 d and 1 year
   (screenshots in Hybrid and Dark), and the API's answers; a restart of the host keeps the
   curves.
2. **On the box** (with the user's yes to flash): the temperature sensor paired with the box, its
   24-hour curve after a few hours, then a software restart: the curve is still there; the
   `flash:` count of the hour's write within the run's budget, the `heap:` line's internal RAM
   floor, the making's time.

Result:

- **Mac, 2026-12-13** (`solite-host --sim` with the TH01 of `scenarios/snzb02.json` in real time, an
  account, a room and a `sensor` equipment made through the API): `GET /history/:id` lists
  `temperature`, `humidity` and, after its first report, `battery` (Sowel's default rule has it);
  after two five-minute slots, a stop by Ctrl-C and a start on the same data folder, the `raw` answer
  is the same (19.5 at 20:15Z, 19.58 at 20:20Z). With the year of `history_demo` written for that
  equipment: `auto` over 24 h answers 23 hourly points with min and max, over 7 days 167, over a
  year 365 daily points. Screenshots of the panel at 24 h, 7 d, 30 d and 1 year in Hybrid and Dark,
  and at a phone's width. The demo found the axis text scaled with the page's width (the chart now
  draws at its measured width, tested) and a missing space after the colon of "Résolution".
- **Box**: not run (no flash in this change's autonomy); the temperature sensor's 24-hour curve,
  a restart, the `flash:` count, the `heap:` floor and the making's time wait for a box session.
