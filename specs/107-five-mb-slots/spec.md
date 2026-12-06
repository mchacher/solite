# Spec 107: five-mb-slots

## Context

The radio image is 74 % of its 4 MB application slot after specs 105 and 106, and the slot's 90 %
ceiling (D131) binds before the ESP32's window for code run from flash (3,342,336 bytes, 74 %
used): the image is the code plus about 650 KB of read-only data and RAM sections, so the ceiling
(3,774,873 bytes) is reached while the code still has about 240 KB of window left. The storage
partition holds 7.9 MB and uses 608 KB. The user asked for as much flash room as possible before
the 1.0 and delegated the choices (2026-12-06); the table can only change while few boxes run
(each needs one USB flash, D25).

## Goals

1. Application slots of 5 MB each (`ota_0`, `ota_1`), the storage 5.9 MB: the code window, not the
   slot, becomes the image's first limit.
2. A box on the old table keeps working and updating; nothing flashed by mistake loses a home.
3. A documented, tested way to move a box to the new table with its home, network and Wi-Fi.

## Out of scope

- Moving the debug box: done by the user's decision after the merge (its Sowel link must be made
  again from Sowel, `sowel.json` not being in the backup, D-link rules).
- A larger window for code (hardware limit), a hardware SHA (roadmap inbox).

## Requirements

### R1: The table

`firmware/partitions.csv`: `nvs` 0x9000 0x6000, `otadata` 0xF000 0x2000, `phy_init` 0x11000 0x1000
(unchanged), `ota_0` 0x20000 **0x500000**, `ota_1` **0x520000 0x500000**, `storage` **0xA20000
0x5E0000** (6,160,384 bytes; the wear-levelling trailer 0xD000, so 6,107,136 bytes for FAT). The
table ends at 16 MB.

### R2: Sizes follow the table

- `crates/core/src/update/mod.rs`'s `SLOT_BYTES` becomes 0x500000 (the largest image an upload,
  a manifest or `--update-sign` accepts). A box still on the old table refuses a larger image by
  its own slot's size, read on the chip (`firmware/src/ota.rs`, 413 `Image too large for the update
  slot`), before any write: no box is harmed by an image it cannot hold.
- The image ceiling stays 90 % of `ota_0` as the table gives it (`scripts/lib/firmware.sh`):
  4,718,592 bytes (4608 KB) pass, 4,718,593 fail; the size line says "of the 5120 KB ota_0 slot".
- QEMU's data partition (`scripts/qemu.sh`) computes the wear-levelling trailer from the
  partition's size (0xD000 for 0x5E0000), as `crates/core/src/storage_mount.rs::trailer_size`
  does, instead of the fixed 0x11000.

### R3: No mismatched flash

`sh scripts/box.sh flash --keep-storage` reads the box's partition table (0x8000) first; when it
differs from the image's, it refuses (`--keep-storage needs the box's partition table; this image
changes it: move the box with docs/release.md, "Moving a box to the 5 MB slots"`) and writes
nothing. Without `--keep-storage` a flash writes the new table and erases the storage (as today).

### R4: Moving a box

`docs/release.md` gets "Moving a box to the 5 MB slots": export the backup (`GET /api/v1/backup`
or the Backup page), flash over USB without `--keep-storage` (the storage is erased and formatted
blank, D114), put the Wi-Fi back (`box.sh wifi --from-file`), create the first account (the
setup window after a power-on), restore the backup (`POST /api/v1/backup`: home, Zigbee network
with its keys, Wi-Fi), then attach Sowel again from Sowel (the link is not in the backup). A box
updated over the air keeps its old table and its 4 MB slots until moved; a release whose image
passes 4 MB says so in its notes.

## Living spec delta

### docs/living-spec/README.md

- Changed: the partition table (slots of 4 MB and a data partition of about 7.9 MB → slots of 5 MB
  and a data partition of about 5.9 MB), the FAT region's figures (0x7E0000 → 0x5E0000, trailer
  0x11000 → 0xD000), the largest update image (4 MB → 5 MB, a box on the old table refusing what its
  slot cannot hold), the size line ("4096 KB ota_0 slot" → "5120 KB"), `box.sh flash
  --keep-storage`'s refusal on a table change.

### No longer true

Every "4 MB slot", "0x420000", "0x820000", "0x7E0000", "3,774,873", "3686 KB" and "7.9 MB" in
`docs/` (living spec, architecture, memory budget's current rows, release.md, hardware.md) and the
code's comments, rewritten; history rows and past specs left as history; `docs/memory-budget.md`'s
stale `SIZE_CEILING_PERCENT=80` sentence corrected; D25 and D131 not edited, D136 replaces their
sizes.

## Acceptance criteria

- [ ] The new table builds, every image fits, `validate.sh --pre-merge` green (QEMU's data
      partition made with the computed trailer).
- [ ] The size boundary tests at 4,718,592 / 4,718,593 bytes; `SLOT_BYTES` 5 MB in the update
      tests (an upload of 5 MB + 1 refused, 5 MB accepted by a 5 MB adapter, refused 413 by a 4 MB
      adapter).
- [ ] `box.sh flash --keep-storage` refuses on a table change, flashes when the table is the same
      (tests with the fake esptool).
- [ ] `docs/release.md`'s move procedure, checked on the debug box after the merge (the user's
      decision).

## Edge cases

- An image between 4 and 5 MB offered to a box on the old table: 413 before any write (tested
  with a 4 MB adapter).
- `--keep-storage` on a box already on the new table: allowed (same table).
- A box whose table cannot be read over USB: `--keep-storage` refuses (cannot prove it safe).
- A storage partition erased and blank after the move: formatted at the first boot (D114).

## Sowel contract

None.

## How the user will check it

The validate and the script tests here; the box move (backup, USB flash, Wi-Fi, account, restore,
Sowel link) after the merge, on the user's go, its result written in this spec.
