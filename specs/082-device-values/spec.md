# Spec 082: Saves that keep the radio listening

## Context

Milestone K, increment K4 (docs/roadmap.html, work notes). `devices.json` holds both what a
device is (its id, name, zone, model, its data and orders, with their keys, types, categories and
units) and what it last said (each data's value and times, the device's status and last seen).
The readings change all the time, so the whole file (98 KB in the realistic home of 50 devices)
is rewritten every 10 minutes (D13) and at each stop; on the box that write took 3.8 s
(2026-11-22, docs/memory-budget.md), during which the engine's loop reads nothing from the radio
(its serial buffer holds 4 KB) and the radio misses frames. Almost all of the 98 KB is definition,
repeated identically at each write. `inputs/note-trois-points-solite.md`, section 1, lead 1: a
compact file of readings, written every 10 minutes; `devices.json` only on a real definition change.

K2 (spec 080) gives the baseline: the `load:` line's `save` and `away from the radio` figures.

## Goals

1. The readings go to a compact file of their own, `device-values.json`, rewritten every 10
   minutes and at a stop or a flush, as the readings of `devices.json` are today.
2. `devices.json` is rewritten only when a definition changes (a device paired, renamed, moved,
   removed, a data or an order added), and at a stop or a flush only when a definition is unsaved.
3. A home whose readings are written takes a small fraction of today's time: in the realistic home
   the readings' file is a fifth to a quarter of `devices.json`, and its write on the box about 1 s
   or less, against the 3.8 s of 2026-11-22.
4. A rollback to the previous release still reads `devices.json` (D54).

## Out of scope

- One file per device, an append-only log (the note's other leads).
- The radio on its own core or task (K6, the task note).
- A faster `devices.json` write: it stays 98 KB in the realistic home, written at a definition
  change, which is rare after pairing.
- The backup's content: unchanged (R5).

## Requirements

### R1: The readings' file

`device-values.json` (constant `DEVICE_VALUES_FILE` in `crates/core/src/engine/storage.rs`), a JSON
object written in chunks like `devices.json` (a new cursor kind `SavedValues` in
`crates/core/src/home/cursor.rs`, 4 devices at a time, the home's lock released between chunks,
D15; its first chunk opens `{"version":1,"devices":[` and its last closes `]}`):

```json
{"version":1,"devices":[
 {"id":"<device uuid>","status":"online","lastSeen":1764540000000,"updatedAt":1764540000000,
  "data":[["temperature",21.5,1764540000000,1764539000000],["battery",87,1764500000000,1764500000000]]}
]}
```

- per device: its `id`, `status`, `lastSeen` and `updatedAt` as epoch milliseconds (or `null`);
- per data that has a value: `[key, value, lastUpdated, lastChanged]` (the key, not the data's
  UUID: unique per device and short; times in epoch ms or `null`); a data with no value is left out;
- a device with no reading at all (never seen, no value) is left out.

Bounds: as `devices.json` (64 devices, 8 data each); the worst case's size is counted in
`memory_worst_case.rs` and `memory_ceiling.rs` (one chunk alive, bytes summed), as `devices.json`'s
is. Nothing new is held in RAM.

### R2: When each file is written

The `Saver` keeps the two flags it has (`definitions`, `values`), and writes:

- `devices.json`: when `definitions` is set, after the 2 s coalesce (D40), as today; at a stop or a
  flush only if `definitions` is set. Its format is unchanged: it still carries the readings as of
  its write, so an older release reads a whole home (D54).
- `device-values.json`: when `values` is set and 10 minutes passed since its last write
  (`VALUE_WRITE_INTERVAL_MS`), and at a stop or a flush when `values` is set. A write of
  `devices.json` also counts as a write of the readings (it carries them): it clears `values` and
  restarts the 10 minutes.

The flash write counter counts each file write as today; in steady running the box writes one
small file every 10 minutes instead of the 98 KB one: no more writes than before (D39).

Write rules in detail:

- a failed `devices.json` write sets `definitions` again (and `values`); a failed values write sets
  `values` again (`WritePolicy::failed` split, as the flags' clearing: `clear_definitions_and_values`
  for a devices write, `clear_values` for a values write);
- the values write has its own place in the Saver's order (after `devices.json`, before the other
  files), the same `write_mark` and `skipped` handling as `devices.json` while an export streams,
  and the same retry rule (`RETRY_MS`);
- `devices_only` mode (saver.rs:252) writes both device files and nothing else;
- a device file that keeps failing is retried after `RETRY_MS`, then the wait doubles on each
  consecutive failure up to `VALUE_WRITE_INTERVAL_MS`, and a success resets it (no 98 KB write
  every minute on a worn flash);
- the non-streaming paths (`DeviceStore::save`, `WritePolicy::due`, `Devices::to_json`, used by
  tests) write the whole `devices.json`, readings included, and never the values file. The host's
  `--pair` runs `Saver::devices_only`, so it writes `device-values.json` at the interval and at its
  stop like `--serve`.
- the factory reset removes `device-values.json` (through the storage's `remove`, as the restore
  does).

### R3: The load

`load_home` reads `devices.json` as today, then `device-values.json` if it exists, and applies it
over the devices: for each device found by id, its `status`, `lastSeen` and `updatedAt` together
when the file's `(lastSeen, updatedAt)` pair is greater or equal, compared in that order with a missing time
lowest (a status changed by silence moves `updatedAt`, not `lastSeen`); for each data found by key,
its value, `lastUpdated` and `lastChanged` when the file's `lastUpdated` is greater or equal (missing lowest, so two missing times apply the file's value: a reading taken before the clock was set survives a reboot).
Newer wins, so a `devices.json` written after the readings' file (a definition change) keeps its
fresher readings. Times before the clock was ever set (under `CLOCK_SET_AFTER_MS`) are dropped as
`Devices::from_list` drops them (the boot that wrote them is gone), and the `values` flag is set,
as `from_list` does for the times it forgets.

A missing file: nothing applied (a first boot after the update, a home restored). An unreadable
file, another version, a device or a key not found: logged once (`devices: values file ignored:
<reason>` or skipped entries counted in one line), never stops the boot, never overwrites
`devices.json`. The status is then refreshed as at any boot.

### R4: Interrupted writes

The values' file is written as every file (`storage.rs`: a temporary file synced, then renamed in
two steps), and the boot's recovery of an interrupted save (a lone `.tmp` deleted, a lone `.new`
promoted) applies to it.

A clock jump (`shift_before_clock`, registry.rs:175-199) shifts `created_at`, a definition field:
it now sets `definitions` (so `devices.json` is written once with the shifted times), and its
shifted readings set `values` as today.

### R5: Backup and restore

The archive is unchanged (`ARCHIVE_FILES`, `MAX_FILES` 10): its `devices.json` is a whole home.
A restore removes `device-values.json`, so the readings of the home replaced are never applied over
the restored one: a fixed list `EXTRA_REMOVALS = ["device-values.json"]` that the marker's emitter
(restore.rs:350) and `parse_marker` (restore.rs:374) both know, the marker's step cap raised to
`MAX_FILES + EXTRA_REMOVALS.len()`; a test with a full archive (10 files) plus the removal. A
restore applied by an older release leaves the file in place: harmless, newer wins.

The readings in the archive's `devices.json` are those the export streams from RAM (current), as
today.

### R6: The proof

- Mac: the write counts (`crates/core/tests/saves.rs`): readings alone write only the values' file
  at the interval and at a stop; a definition change writes `devices.json` (and no values file at
  the same turn); sizes of the two files in the realistic home printed by `memory_ceiling.rs`.
- Box: the measuring image (`box.sh flash --image sim`, `flash-saves`) runs the realistic home's
  scenario. Its `saves:` line gains the longest write of each device file: `saves: <n> written to
  flash, longest <ms> ms (<file>, <KB> KB), total <ms> ms; devices.json <ms> ms, device-values.json
  <ms> ms` (`-` for a file not written), and the scenario ends with readings only unsaved, so the
  stop writes the values file (a definition event of the scenario writes `devices.json` earlier,
  timed too). Target: the values file's write about 1 s or less (a fifth to a quarter of the bytes;
  the fixed cost of the sync and the renames is not proportional).
- The sequence on the box, each step once (no repeat: flash wear): a full-flash backup (`box.sh
  backup`, 16 MB, download mode), the measuring image (`box.sh flash --image sim`: it erases the
  storage and seeds the realistic home), its log, a full-flash restore (`box.sh restore`, the box
  back as it was, its image included), then this branch's radio image `--keep-storage`. The user
  allowed the flashes of this autonomous run (2026-11-30).

## Living spec delta

### docs/living-spec/README.md

- Changed (the files, around lines 66-82 and 388-393): the devices' readings (status, last seen,
  values and their times) are written to `device-values.json` every 10 minutes and at a stop;
  `devices.json` is written when a definition changes (2 seconds after the first unsaved change)
  and at a stop only if one is unsaved; it still carries the readings of its write.
- New: at boot the readings' file is applied over `devices.json`, the newer of the two winning
  per device and per data; a file that cannot be read is ignored (logged).
- Changed (the backup, around lines 892-902): the archive does not hold `device-values.json`; a
  restore removes it.

### No longer true

- README.md:68, :77 (the clock set restarts the values interval), :388-393 and :390: the values'
  writes now go to `device-values.json`.
- docs/architecture.md:125 ("values every 10 minutes, everything on stop") → the two files.
- D13 (decisions.md:185) and D40 (:682) describe `devices.json`'s values writes: replaced by D110
  (a new decision, never an edit).
- README.md:2235 (the watchdog: "the longest known being the 3.8 s save of a 98 KB
  `devices.json`"): stays true for a definition write; the readings' write is named with its
  measured time.
- docs/memory-budget.md:20 ("K4 measures it again") and :245 (the save stall row): the new figure.
- No interface change: the 170 KB gzip budget is not concerned.

## Acceptance criteria

- [x] In steady running (readings only), only `device-values.json` is written, every 10 minutes.
- [x] A definition change writes `devices.json` once (2 s coalesce), and it carries the readings.
- [x] A boot applies the newer readings; a corrupt values file is ignored and the boot goes on.
- [x] A rollback build reads `devices.json` (format unchanged; its readings are as old as its last
      write, a definition change: an older release shows stale readings until the radio speaks).
- [x] A restore removes the values file.
- [ ] On the box, the realistic home's `saves:` line shows the values file's write well under
      3.8 s (not run: needs the user's full-flash backup; estimated 1.2 s, the per-file time measured).

## Edge cases

- First boot after the update: no values file; readings come from `devices.json`.
- A data removed or renamed (its key gone) between the two files: its reading skipped, counted.
- A device removed: its readings skipped.
- Clock not set yet (1970 times): written as they are; at load, times under `CLOCK_SET_AFTER_MS`
  are dropped (R3).
- A stop during a values write: a lone `.tmp` deleted or a lone `.new` promoted at the next boot;
  `devices.json` and the previous (or the new) values file.
- A failed `devices.json` write: retried as a devices write (R2).
- An export streaming while the values file is due: skipped and retried, as `devices.json`.
- Both flags set at a stop: `devices.json` written (it carries the readings), the values file not
  (its readings would be the same).
- 64 devices × 8 data at their longest values: the worst case's bytes, under the archive bound.

## Sowel contract

None exposed: a stored file of the box. The field names inside follow Sowel's (`status`,
`lastSeen`, `updatedAt`, `lastUpdated`; `lastChanged` is Solite's, as in `devices.json`).

## Decided in autonomy

- `devices.json` keeps its full format (readings included) rather than losing its readings: a
  rollback (D54) then reads a whole home, with readings as old as the last definition change
  (stale until the radio speaks); it costs nothing since it is rarely written.
- Readings keyed by device id and data key, times in epoch ms: about a fifth of the size of
  `devices.json` without a second id scheme.
- Newer wins per device and per data at load, so the order of the two files' writes never loses a
  fresher reading.
- The values file stays out of the backup (as `recipe-state.json`, D93), and a restore removes it.
- The proof on the box with the measuring image, its storage saved and put back.

## How the user will check it

The `saves:` line of the measuring image on the box (realistic home), compared with the 3.8 s of
2026-11-22; the sizes of the two files; the box back on its own home after.

Result, 2026-12-01, the Dongle Max, the radio image of this branch flashed by USB with
`--keep-storage`, the box's own home (2 devices, one `motion-light` instance):

- Sizes (Mac, `memory_ceiling.rs`, realistic home of 50 devices): `devices.json` 94,622 bytes,
  `device-values.json` 6,935 bytes (7 %); worst case 64 × 8: 43,541 bytes, the engine's worst case
  1,046,589 bytes, under the 1 MiB ceiling (not raised).
- First boot after the update: no values file, `devices.json` read as before; after 10 minutes the
  values file was written; the next boot applied it with no `values file ignored` line.
- Each save timed on the box (the `flash:` line now names the file and its time): `devices.json`
  942 ms (a rename, coalesced: one write), `device-values.json` 1023 ms, `recipe-state.json`
  1029 ms. **A save costs about 1 s whatever its size** for these small files: the fixed cost of the
  FAT's steps dominates. `load:` after them: `away from the radio 945.7 ms, save 945.1 ms`.
- The realistic home on the box was not run: the measuring image erases the storage and needs the
  full-flash backup, whose confirmation the user types (box.sh, D55); an inbox line keeps it. Its
  readings' write is estimated at about 1.2 s every 10 minutes against 3.8 s (1 s fixed plus the
  2026-11-22 rate beyond it).
- Found: the fixed cost of about 1 s a save, which now dominates; an inbox line (where the time
  goes: the temporary file's sync, the two renames, the removal).
