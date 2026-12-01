# Spec 087: A home never erased because its partition does not mount

## Context

Step 2 of the save plan approved by the user on 2026-12-01 (`inputs/note-sauvegardes.md`). At
start the box mounts its data partition (FAT with wear levelling, 8 MB at `/data`, offset
0x820000); when the mount fails, for any reason, it formats the partition at once
(`firmware/src/storage.rs` `mount`, logged `storage: formatted (<reason>)`): the devices, the
Zigbee network's keys (`zigbee.json`, the only copy once the box formed a network), the recipes and
the Wi-Fi setting are erased, and nothing is left to recover. A partition that was never written
(a box just flashed without `--keep-storage`) still needs the format.

What this protects: a partition that does **not mount** (a damaged boot sector or wear-levelling
mapping). The study's main risk, a directory or allocation sector torn by a power cut during a save,
mostly leaves a FAT that still mounts with files gone or garbled; that case is steps 3 to 5 of the
plan (writes that are never torn), not this spec.

## Goals

1. The box formats its data partition only when the partition's data region is blank (every byte
   `0xFF`).
2. A partition that does not mount and holds data is kept: no format, nothing else started, the
   serial log says so every minute with the way out.
3. The way out is the user's, over USB, with commands that exist.

## Out of scope

- A FAT that mounts but lost its files (steps 3 to 5); repairing a FAT, reading files out of a
  damaged one (the backup keeps the bytes).
- A network or an LED signal in the kept state (inbox line).
- `box.sh flash` refusing `--keep-storage` over a partition that is not Solite's (inbox line).
- A box demo of the damage (it needs a raw write of the Dongle Max's flash: inbox line, with the
  user).

## Requirements

### R1: The data region (core, `crates/core/src/storage_mount.rs`)

The wear-levelling layer keeps, at the end of the partition, two copies of its state and one config
sector; it writes them at its first mount, even when the mount then fails. A pure function gives
their size from the partition's size and sector size as ESP-IDF's `WL_Flash::config` computes it
(for 0x7E0000 and 4 KB sectors: 2 × 32 KB + 4 KB = 0x11000, the data region `[0, 0x7CF000)`); a test
pins it for the box's partition. **Blank** means every byte of the data region is `0xFF`.

### R2: The decision (core)

`decide(access, sleep)` with `trait PartitionAccess { fn mount(&mut self, format: bool) ->
Result<(), String>; fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), String>; fn
size(&self) -> u32; }`:

- mount (no format) tried up to 3 times, 200 ms apart; a success after a failure logs a warning;
- still failing: the data region read in 4 KB chunks, stopping at the first byte that is not `0xFF`;
  - blank: mount with format → `Formatted("blank partition")`, or the error as today;
  - data at an offset → `Kept { reason, offset }`;
  - a read error → `Kept` (what cannot be read is not known blank), the error in the reason.

The lines (exact texts):

- `storage: cannot mount /data (<reason>), the partition holds data (at 0x<offset>): kept, not formatted`
- every 60 s: `storage: kept unreadable; to recover: sh scripts/box.sh backup --out <folder>, then sh scripts/box.sh flash --image <image> (erases it); without the repository: esptool erase_flash, then write_flash of the release (docs/release.md)`

### R3: The firmware

- `storage.rs`: the access on ESP-IDF (`try_mount`, `esp_partition_find_first` +
  `esp_partition_read`); `try_mount` calls `wl_unmount` on its handle when the mount fails (a failed
  `esp_vfs_fat_spiflash_mount_rw_wl` leaves the instance mounted; at most 8 exist).
- `main.rs`: on `Kept`, the first line, then the second every 60 s, for ever; no Wi-Fi, console,
  engine or radio (they need the partition); the supervisor's record is not touched (`boot()` runs
  after the mount). The main task is not subscribed to the task watchdog.
- Written after the decision: nothing in the data region. The mount attempt itself may rewrite the
  wear-levelling's trailer (ESP-IDF's `WL_Flash::init` when both state copies are bad): accepted,
  it holds no file.

### R4: The scripts

- `box.sh log` checks `storage: cannot mount` before the missing-line check, fails with the way out.
  A test in `crates/host/tests/box_script.rs` with `--from-file`.
- `qemu.sh --box --storage blank|good|damaged|wl-damaged`: blank (the 0xFF fill), good (the
  existing `wl_fatfsgen.py` image), damaged (the good image with its first 16 KB overwritten),
  wl-damaged (the good image with its trailer's two state copies overwritten: ESP-IDF's
  `WL_Flash::init` writes a fresh state and the FAT mounts with its files, seen in QEMU). Kept runs expect the
  two lines and no `network:` line, timeout 75 s. Not added to `validate.sh` (about 75 s a run): a
  demo and a manual check, said in `docs/commands.md`.

### R5: Memory and time

A 4 KB buffer, freed after the read; the raw read only after 3 failed mounts (8 MB at most, about
1 s). Nothing grows.

## Living spec delta

### docs/living-spec/README.md

- Changed (:36-37): formatted only when its data region is blank; a partition that does not mount
  and holds data is kept, the two lines, nothing else started.
- Changed (box.sh log, ~:2576): fails on `storage: cannot mount`, printing the way out (qemu.sh's
  `--storage` in `docs/commands.md`).

### No longer true

- README :36-37 ("it formats the partition when it cannot mount it").
- `docs/architecture.md:58` ("formatted when it does not mount").
- `storage.rs` doc comment of `mount`; `scripts/qemu.sh:9-10, 114-115` checked (the box's
  partition stays blank, so its run formats it: still true).
- `docs/roadmap.html` row S2's text (keeps the data and waits; no safe mode, no network).

## Acceptance criteria

- [x] QEMU, blank partition: `storage: formatted (blank partition)`, then the usual start.
- [x] QEMU, good FAT: mounted, unchanged.
- [x] QEMU, damaged FAT: the kept line, the way-out line at 60 s, no `network:`.
- [x] QEMU, wl-damaged: mounted with its files (the wear-levelling's state rebuilt by ESP-IDF).
- [x] The Mac tests of the plan pass.

## Edge cases

- A blank partition after a first mount attempt (the trailer written, the data region `0xFF`):
  formatted.
- A power cut during the first format (trailer written, data region still `0xFF`): formatted.
- A first flash over Sonoff's firmware without an erase (Sonoff's bytes at 0x820000): kept, where
  today it formats; the way-out line covers it (`erase_flash`). A behaviour change on first install,
  said in `docs/release.md`.
- The mount fails once and succeeds on a retry: mounted, a warning.
- The raw read fails on a later chunk: kept.
- An OTA image just installed, then a kept start: it waits for a confirmation it never gets; at the
  next start the bootloader may go back to the other slot, which formats if it is older than 087.
  Accepted until both slots carry 087 (decided below).
- A restore marker on a kept partition: never read (not mounted).

## Sowel contract

None.

## Decided in autonomy

- Blank means the data region all `0xFF`, read raw: the mount's error code cannot tell a
  never-written partition from a damaged one, and the trailer is written by the attempt itself.
- No network in the kept state: nothing written until the user acts over USB.
- The OTA rollback to a pre-087 slot is accepted rather than marking an unconfirmed image valid in
  the kept state (marking it valid would keep an image that may be what broke the mount).
- The decision in the core behind a trait, tested on the Mac (CLAUDE.md).
- Decision D114.

## How the user will check it

`sh scripts/qemu.sh --box --storage <blank|good|damaged|wl-damaged>`: formatted, mounted, kept
with the lines, mounted. Result, 2026-12-01, QEMU (the box image of this branch): `blank` → `storage: formatted
(blank partition)`, `storage: /data, 0 KB used of 7964 KB`; `good` → `storage: /data, 4 KB used of
7964 KB` and `network: wifi (setting auto), no link started`; `damaged` → `storage: cannot mount
/data (ESP_FAIL), the partition holds data (at 0x0): kept, not formatted`, the way-out line at
+60 s (5.5 s and 65.5 s), no `network:`; `wl-damaged` → `storage: /data, 4 KB used`, mounted (the
wear-levelling's state rebuilt by ESP-IDF on this fresh image). Not run on the box (inbox line).
