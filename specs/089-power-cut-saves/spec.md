# Spec 089: Saves that survive a power cut (S3, S4, S5)

## Context

Steps 3 to 5 of the save plan (`inputs/note-sauvegardes.md`, approved by the user on 2026-12-01).
Every save of a file on the box writes a `.tmp`, syncs it, renames it twice and removes the old
file (`firmware/src/storage.rs` `put`, `finish_save`): about 10 sector rewrites, 9 of them FAT
metadata, among them the one sector that holds the directory entries of **every** file of `/data`.
FAT rewrites a sector in place (erase, then write), so a power cut inside that window can empty the
directory: the whole home lost, not only the file being saved (read in the code, not reproduced).
Since spec 085 the box at rest writes about 2 files an hour, both of them readings that come back
by themselves: `device-values.json` and `recipe-state.json`. They are the only files written in
steady running, so they carry nearly all of the exposure.

The plan's answer: write those two in place, in a file reserved once and kept open, in two slots
A and B written in turn, each with a sequence number and a check (CRC); FatFS then writes the data
sectors only and never touches the directory or the allocation table, so a cut during a save can
tear at most the slot being written, and the other one holds the previous save.

The plan had three steps: a probe image to check on the box that such writes survive a cut (S3),
then the slots for the readings (S4), then for the recipes' state (S5). This spec builds them as
one change (decided in autonomy, see below): the probe **is** the slot writer of S4 and S5 driven in
a loop, so one build and one box session check all three, and the box check stays the gate before
the merge.

## Goals

- In steady running, a save of the readings or of the recipes' state rewrites no FAT metadata.
- A power cut at any moment of such a save loses at most that save: the previous one is read at the
  next start; no other file is touched.
- A probe that writes in a loop for 60 seconds, so a person can unplug the box during a write and
  see what survives; in QEMU, the same probe killed at random instants, repeated.
- What the files hold, their caps, their cadences (spec 085), the backup and the Mac host stay as
  they are.

## Out of scope

- The definitions' files (`devices.json`, `zones.json`...): they keep their save (rare, D54). The
  exposure that remains is the few seconds a person changes the home.
- LittleFS, a raw partition, NVS (the note's section 4: kept aside).
- The Mac host (`crates/host`): it keeps plain files; a Mac file system has no such window.
- The 60-minute cadences of spec 085: unchanged.

## Requirements

### R1: The slot format (core, `crates/core/src/engine/slots.rs`)

1. A **slot file** is a file of fixed size made of **regions**, one per slotted name, each of two
   slots of the same size; every offset and size is a multiple of `SLOT_SECTOR` = 4096 bytes (the
   box's FAT and wear-levelling sector).
2. The box's slot file is `state.slots` with two regions, in this order:
   `device-values.json` then `recipe-state.json`. A slot holds a 64-byte header and a payload of at
   most the name's existing cap (`MAX_VALUES_FILE_BYTES`, `MAX_KEPT_FILE_BYTES`: 128 KiB each), so
   a slot is 33 sectors (132 KiB) and the file 528 KiB (132 of the partition's 2016 sectors).
3. The header (little-endian): magic `SLT1`; format version 1; the region's index; the sequence
   number (u32, 1 for the first save); the payload's length in bytes; the CRC-32 (IEEE, `crc32fast`,
   already in the lock file) of the payload; the CRC-32 of the header's first bytes; the rest zero.
4. A slot is **valid** when its magic, version, region index and both CRCs match and its length is
   at most the payload cap. The **current** slot of a region is the valid one with the higher
   sequence; none valid is no content.
5. A save of a payload goes to the other slot than the current one (slot A when none is valid),
   with the current sequence plus one, in this order: the payload's sectors after the first one,
   padded to whole sectors, then the first sector (header and the payload's first 4032 bytes) last.
   Until that last write ends, the slot's old header no longer matches its torn payload (CRC) or
   the sector is blank: the slot is invalid and the other one stays current. The written range is
   only the sectors the payload needs (a 7 KB payload writes 2 sectors).
6. A payload longer than its cap is refused (`<name>: <n> bytes, over its slot's <cap>: not
   written`), nothing written; the previous content stays current. A save when the current
   sequence is `u32::MAX` is refused the same way (never reached: one save a minute for 8 000
   years).
7. An **invalidation** of a region is a save of an empty payload (length 0): one sector, as safe
   as any save; a slot of length 0 reads as no content. (Zeroing both slots would leave the older
   one valid after a cut between the two writes, bringing back the readings of forgotten devices.)
8. A save streams the saver's chunks: each full sector of the payload after the first is written
   as soon as it is full, the length and the CRC computed on the way, the first sector's bytes kept
   in RAM until the end (8 KB held in all). A chunk that fails or a payload over the cap stops the
   save: the target slot (never the current one) is torn, the previous content stays current. A
   load checks the CRC reading one sector at a time into the payload it returns (no second copy);
   a mismatch is no content from that slot.
9. A medium write that fails: the region's RAM state becomes unknown (read again at the next
   access), so the next save never goes over the current slot.
10. The slot logic works on a `SlotMedium` trait (`read_at(offset, buf)`, `write_at(offset, bytes)`
   of whole sectors) and knows nothing of FAT. The state per region (current slot and sequence) is
   read once from the medium, then kept in RAM (a few bytes per region).

### R2: Old files and new slots (core)

1. `read` of a slotted name: when the old JSON file (`device-values.json`, `recipe-state.json`, or
   its `.new` an older release's cut save left, recovered as today) exists, it is the content (it
   can only exist written by an older release, or from before the first slot save, see R2.2);
   otherwise the current slot's payload; otherwise none.
2. After **every** slot save of a name that succeeds, the old file of that name (and its `.new`,
   `.tmp`) is removed while it exists: a removal that fails is logged and retried at the next save.
   A cut between the save and the removal reads the old file at the next start: at most one
   cadence older, accepted (the readings come back by themselves).
3. `remove` of a slotted name invalidates its region (R1.7) and removes the old file and its
   `.new`, `.tmp`. Callers: a restore's `EXTRA_REMOVALS` (`device-values.json` only; a restore
   leaves the recipes' state as today, D93) and the factory reset.
4. These rules are core functions over an `OldFiles` access (read, exists, remove of the old
   names), used by the firmware and tested on the Mac with an in-memory one.
5. An older release (D54) finds no `device-values.json` (or an old one) and no `recipe-state.json`
   it understands: it starts with the readings of `devices.json` and no kept recipe state, as
   before specs 082 and 066. It never reads `state.slots` (an unknown file).

### R3: The firmware's storage (`firmware/src/storage.rs`)

1. `FatStorage`'s `read`, `read_capped`, `over_cap`, `write` and `remove` route the slotted names
   to the slots; every other name is unchanged.
2. The slot file is opened once (read and write, never truncated) and **kept open for the whole
   run, never synced nor closed**: FatFS updates a file's directory entry only on a sync or a
   close, and its writes of whole aligned sectors go straight to the partition. The handle lives in
   a `static` behind a mutex, opened at the first slotted access.
3. When `state.slots` is missing or has another size, it is (re)made: removed if present (logged:
   `slots: state.slots of <n> bytes, remade`), created, written whole with zeros (132 sector
   writes, once; no reliance on how ESP-IDF's `ftruncate` extends, and no stale content from freed
   clusters), synced, closed, then reopened as in R3.2. That is the only time
   it rewrites metadata. If it cannot be made (partition full, an error), the slotted names fall
   back to the old JSON files with today's save, logged once: `slots: <reason>, saving as files`.
4. A slot save logs, as every save, `flash: <n> writes since boot (<name>, <ms> ms: write <ms>,
   sync 0, names 0)`; the old file's removal of R2.2 is counted as a write.
5. The data partition is mounted with `max_files: 6`: the kept `state.slots`, the probe's
   `probe.slots` while it runs, and the four of today (a save's `.tmp`, an API read, a backup's
   staging and its source).
6. The first read of a region logs once `slots: <name>: seq <n> in slot A|B, the other <seq m|invalid>`,
   or `slots: <name>: empty`.
7. A restore's `remove` at start (`DataFiles::remove`, `backup_files.rs`) calls the slot helper
   of R2.3 for a slotted name, through the same static handle.
8. A save streams the saver's chunks, which take the home lock, while it holds the slots' lock;
   so a removal (the factory reset holds the home lock) never waits for the slots' lock: when a
   save holds it, the removal is recorded and done right after that save (`slots: <name>: emptied
   after the save in progress`), so the replaced readings never outlive it. Only a medium error
   closes and reopens the kept handle; a failed removal of an old file is logged and retried.
9. The build refuses `CONFIG_FATFS_IMMEDIATE_FSYNC` (a `compile_error!` on its cfg): it would sync,
   so rewrite the directory, at every write.

### R4: The probe (firmware)

1. The radio image's serial console reads one more line, `saves probe` (never from the network):
   logs `probe: writing for 60 s`, then on its own thread writes, in a loop for 60 seconds, a
   payload of 8 KB (a counter and a fixed pattern) to a third slot file, `probe.slots` (one region
   of 2 slots of 3 sectors), through the same code as R3, logging `probe: wrote seq <n> in <ms> ms`
   after each write, and `probe: done, <k> writes` at the end; its handle is closed at the end
   (one directory write for the probe's file only). A second `saves probe` while one runs logs
   `probe: already running`.
2. At every start, before the engine, when `probe.slots` exists, the box reads it and logs
   `probe: seq <n> valid in slot A|B, the other <seq m|invalid>` and `probe: files <count>,
   <bytes> bytes` (every file of `/data` but the two slot files: their count and total size).
3. A feature `power-cut-probe` (any image, never a release) starts the same 60-second probe 5
   seconds after the storage line, without the console, logging `probe: started at boot`: the
   image QEMU's power-cut run uses. `scripts/release.sh` refuses an image holding that line.
4. A probe's writes are bounded: 60 seconds at about 200 ms a write on the box (estimated) is about
   300 writes of 3 sectors (8 KB and the header), 900 sector erases, under a third of what the box erased in a day before spec
   085. One run per box session (D39).

### R5: The QEMU power-cut run (`scripts/qemu.sh --power-cut <n>`)

1. The box's image with `power-cut-probe`, over the prefilled partition of `--storage good`; `n`
   runs (1 to 50) on the same flash image: each boots, waits for `probe: wrote seq` lines, kills
   QEMU (SIGKILL) at a random instant within the next 3 seconds; the next boot must show the
   probe's `seq <n> valid` with `n` at least the last `wrote seq` logged before the kill, the same
   `probe: files` line as the second boot (the box's image runs no engine, so the files only
   change at the first boot), no `storage: formatted` and no `kept`.
3. What it proves and what not: a kill stops QEMU between two flash operations, never inside an
   erase or a program, so it proves the order of the writes and that FatFS touches no metadata
   alone; it does not see a metadata write (a directory rewrite leaves an intact volume when the
   cut never tears it). That FatFS rewrites no metadata in steady running rests on FatFS's code
   (`f_write` writes whole sectors straight, the directory only at `f_sync`/`f_close`) and on the
   box's `flash:` lines (`names 0`); a torn sector is the core tests' (AC1) and the box's (AC5).
2. Exit 0 and `qemu: power cut <n> runs: all intact` when every run passes; exit 1 with the first
   failing run's lines. A demo, not in `validate.sh` (a run takes about a minute).

### R6: Memory and time

1. RAM: the kept file's FatFS object and the two more file slots of the mount (about 4.6 KB
   each, internal RAM when ESP-IDF allocates them there); the region state (a few bytes
   each); a save's two sectors (8 KB) during the save (R1.8); a load's payload as before. The QEMU run checks that the internal RAM minimum stays at least 64 KB.
2. Time (estimated, measured on the box in the session): a slot save of the readings about 200 ms
   (2 sectors) against about 1 000 ms today; the first creation of `state.slots` once, about 12 s
   of writes on the saver's thread (the radio keeps listening, spec 083).
3. Space: 528 KB of the 7.9 MB partition (24 KB more while a probe file exists); the free-space
   checks of the recipe and script installs count it as used, with room.

## Living spec delta

### docs/living-spec/README.md

- "How it saves" (the saver's paragraph): on the box, `device-values.json` and `recipe-state.json`
  are no longer files of their own: each is kept in two slots of `state.slots`, a file of 528 KB
  reserved once and kept open, written in turn, each with a sequence number and a check; a save
  rewrites only the slot's data sectors, never the partition's directory or table, so a power cut
  during it loses that save only (the previous one is read at the next start) and never another
  file. The names stay the names of the content. The Mac host keeps them as files. An old
  `device-values.json` or `recipe-state.json` (an older release's) is read first, then removed
  after the next save. The `flash:` line of such a save says `sync 0, names 0`.
- The serial console: `saves probe` (R4.1) and the `probe:` lines of a start (R4.2).
- The backup's "Never in it" sentence: a restore empties the readings' slots instead of removing
  `device-values.json` (and removes the file if an older release left one).
- The recipes' state paragraph: "in `recipe-state.json`, a file of its own" becomes "kept as
  `recipe-state.json` (on the box, in the slots of `state.slots`)".
- The factory reset's sentence: the readings' slots emptied (with `users.json` removed).
- The power-cut sentence ("A power cut loses at most..."): unchanged, plus "a cut during a save of
  the readings or the recipes' state loses only that save".

### No longer true

- `docs/living-spec/README.md`: the sentence that every file of the box is saved through `.tmp`,
  a sync and `.new` (the slotted names are not); "Never in it: `device-values.json` (a restore
  removes the file...)"; "in `recipe-state.json`, a file of its own"; the factory reset's
  "`device-values.json` removed" (the last three rewritten above).
- `docs/architecture.md`: `recipe-state.json` and `device-values.json` as files of their own.
- `docs/memory-budget.md`: the mount's file slots (`max_files`).
- `crates/core/src/recipes/kept.rs` (module comment) and `crates/core/src/engine/storage.rs`
  (`DEVICE_VALUES_FILE`'s comment: "a restore removes it").
- `docs/decisions.md` D-entries (history) stay; D116 records the change.

## Acceptance criteria

- [x] AC1: core tests: a save then a load gives the payload back; saves alternate A/B with growing
  sequences; a load after a cut at **every** sector write of a save (sector not written, written
  blank, written half) gives the previous or the new payload, never another, never none when one
  existed (R1.5).
- [x] AC2: core tests: the old-file rule (R2.1 to R2.3), the cap refusal (R1.6), the invalidation
  (R1.7), a corrupt header or payload (CRC), a header of another region, a stale valid-looking slot
  zeroed by the creation (R3.3).
- [x] AC3: the box's image builds; `qemu.sh` (sim) still passes, internal RAM minimum ≥ 64 KB.
- [x] AC4: `qemu.sh --power-cut 10`: all intact (the order of the writes, R5.3).
- [ ] AC6: the firmware refuses `CONFIG_FATFS_IMMEDIATE_FSYNC` at build; `release.sh` refuses a
  `power-cut-probe` image. Checked: the power-cut image's ELF holds the line `release.sh` greps for; the
  `compile_error!` is not exercised (it needs ESP-IDF rebuilt with the option).
- [x] AC5 (box, the user present, before the next release; done 2026-12-01): the radio image flashed
  `--keep-storage`; the making of `state.slots` logs its time (`slots: state.slots made in <ms> ms`,
  the saver feeding the watchdog meanwhile); the first save logs `sync 0, names 0` and the old file removed; `saves probe`,
  the box unplugged during the writes, replugged: `probe: seq` at least the last written, the home
  intact (devices, zones, recipes), the readings back. One unplug: a spot check of the real flash,
  not a proof (the logic's proof is AC1, the order's AC4).

## Edge cases

| Case | Expected |
| --- | --- |
| First start of this build on a box with `device-values.json` | read from the file; first save to slot A, file removed |
| `state.slots` missing / wrong size | remade (R3.3), one metadata write |
| Partition full, cannot make `state.slots` | old JSON files, logged once (R3.3) |
| Both slots invalid (never written, invalidated) | no content: readings from `devices.json` |
| Cut during the payload sectors | that slot invalid (old header, payload CRC fails), other current |
| Cut during the first (header) sector | sector blank or torn: header CRC fails, other current |
| Cut between the save and the old file's removal | old file read at next start (one cadence older) |
| Payload over the cap | refused, logged, previous content stays (R1.6) |
| Restore applied at start | region invalidated, old file removed (R2.3, R3.7) |
| Rollback to an older release, then this one again | the older release's new `device-values.json` wins (R2.1), then removed |
| Stale clusters of an old `state.slots` | headers zeroed at creation (R3.3): never valid |
| A slotted access from a PSRAM stack | refused as every flash call (`flash_allowed`) |
| `saves probe` twice | `probe: already running` |

## Sowel contract

Nothing exposed changes: the file names, their JSON and the API are as they are. Not applicable.

## Decided in autonomy

- **S3, S4 and S5 as one spec and one change**: the probe drives the very writer of S4 and S5, so
  one build and one box session check all three; S3's gate (the box check, AC5) stays: no merge
  before it. Why: the user asked to shorten the delivery time; three specs would build the same
  code three times and need three box sessions.
- **One slot file, two regions**, not one file per name: one kept handle, one creation.
- **The slot size is the existing cap** (128 KiB): no new limit, a file the core would have
  ignored for its size is refused the same way.
- **The old file wins when present** (R2.1): it can only be newer than the slots.
- **The Mac host keeps plain files**: the logic is the core's and tested there with an in-memory
  medium that cuts at every write; the FAT side is the box's and QEMU's.
- **A probe of 60 s on the box**, about 600 sector erases, once (D39): unplugging needs writes in
  flight.
- **The old file wins when present** costs a stale file if its removal kept failing: the removal
  is retried at every save (R2.2), so it lasts at most until a save succeeds in removing it.
- **QEMU before the box**: the QEMU run cannot tear a sector (R5.3); with the core's cut-at-every-
  write tests it is the gate to the box session, and the box session (one unplug) the gate to the
  merge.
- **The first save makes `state.slots`**, never a read or a removal (built): the 12 s creation
  runs on the saver's thread, not in the start; a read without the file reads the old file only.
- **QEMU's prefilled partition holds a zeroed `state.slots`** (built): QEMU's slow flash takes
  80 s to make it; the creation path is run in QEMU for `probe.slots` only, and on the box.
- **Merged before the box check** (the user's question, 2026-12-01, with the merge granted): the
  CI is green, QEMU runs the very FatFS code of ESP-IDF the box runs, and the core's cut tests and
  QEMU's power-cut run pass. The box check (AC5) moves from before the merge to before the next
  release: it confirms the real flash's behaviour, it does not guard the code.

## How the user will check it

1. QEMU (done in the build, 2026-12-01): `sh scripts/qemu.sh --power-cut 10`: `qemu: power cut
   10 runs: all intact`, each next boot read the last sequence written before the kill (a probe
   write takes about 1.5 s in QEMU's slow flash). `sh scripts/qemu.sh` (sim): passes, internal RAM
   275 KB free at the engine line (minimum 165 KB; 94 KB at the lowest in the 8-script phase);
   `flash: 1 writes since boot (device-values.json, 1534 ms: write 1534, sync 0, names 0)` and
   `recipe-state.json, 511 ms: ... sync 0, names 0` (QEMU's flash, not the box's figures).
2. On the box, one session (needs the user's yes to flash, D6): back up, flash the radio image
   `--keep-storage`, read the first `device-values.json` save (`sync 0, names 0`), type
   `saves probe`, unplug the box during the writes, replug, read the `probe:` lines and check the
   home in the interface.
3. On the box (2026-12-01, the radio image of main flashed `--keep-storage`, the user present):
   `slots: state.slots made in 12474 ms` (once, the watchdog fed, no restart); a save of the
   recipes' state `flash: ... (recipe-state.json, 472 ms: write 472, sync 0, names 0)` against
   1029 ms before (spec 082); the probe's writes of 3 sectors 240 to 350 ms each. A `panic` typed
   during `saves probe`: `probe: seq 92 valid in slot B, the other seq 91`, 92 the last written,
   the storage mounted. **The box unplugged by the user during `saves probe`** (the last line read
   `probe: wrote seq 142`): at the next start `storage: /data, 608 KB used`, `probe: seq 142 valid
   in slot B, the other invalid` (the cut tore slot A's write of seq 143), `probe: files 11, 20643
   bytes` as before the cut, both state regions valid, `boot after power-on, 0 restarts`. Not seen:
   the removal of an old `device-values.json` (the box had none). The 472 ms is above the 200 ms
   estimated: the write of a slot's sectors through the wear-levelling layer, not metadata.
