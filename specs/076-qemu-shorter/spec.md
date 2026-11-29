# Spec 076: qemu-shorter

## Context

After spec 074 the CI's qemu job sets the time of a critical pull request (10.5 of 10.6 minutes on
run 46312747905: 1.6 setup, 1.8 build, 7.0 of QEMU). The QEMU run of that job, read from the
firmware's own clock:

| Phase | Firmware time |
| --- | --- |
| Boot, the blank data partition formatted | 10 s |
| The realistic home's five files written to the emulator's flash (`seed`), before any measure | 114 s |
| The engine's scenario and its last save (the engine gate) | 122 s |
| Install step, 3 `motion-light` instances replayed (the script gate), the depth script, 4 instances replayed | 87 s |
| The engine study, a 32 KB script with 4 instances replayed | 44 s |
| Eight scripts replayed | 44 s |
| Total | 421 s |

The user asked to make it as short as possible (2026-11-29, "lot B", full autonomy); the audit of
2026-11-29 (`ci-audit.md`) proposed the levers and their risk.

## Goals

1. The QEMU run takes about 150 s less, with every gate it has today and one more.
2. No figure the gates read moves: same image, same scenario, same instances where a gate reads.

## Out of scope

- A faster scenario (`SPEED`) for the replays: the events closer together could lower the peaks
  the gates read; not without a before/after proof (inbox if wanted).
- The engine study (spec 057) out of the image: about 5 s, for a feature flag and its checks.
- The box's image's QEMU run (`--box`): it checks the first boot, which formats: unchanged.

## Requirements

### R1: A data partition made on the host

1. `scripts/qemu.sh`, for the sim image, makes the data partition on the host with ESP-IDF's
   `components/fatfs/wl_fatfsgen.py` (FAT with wear levelling, 4096-byte sectors, long names, the
   size of `storage` in the built partition table) from the firmware's `SEED` files
   (`firmware/src/simulated.rs`, read from the source, five of them, taken from
   `firmware/fixtures/`), and merges it at the offset of `storage` in the flash image.
2. The firmware is unchanged: it mounts the partition as it is and finds `devices.json`, so
   `seed()` writes nothing.
3. The run fails when the serial log shows `storage: formatted` or `seed: realistic home written`
   (the partition did not mount, a mismatch of the wear-levelling layer or sector size included, or
   lacked the home): the gain would be lost silently. Checked while the run goes, so it fails in
   seconds.
5. Each `SEED` name is read from the fixture of the same name (`include_str!("../fixtures/<name>")`):
   `qemu.sh` checks it, so the partition holds what `seed()` would write.
4. The `SEED` list not read as five files, a fixture missing, or the generator failing: the run
   fails with that reason.

### R2: The four instances of `motion-light` and the 32 KB script in one replay

1. The script phase plays four `motion-light` instances and four instances of the 32 KB script in
   the same replay (two replays before). Each share is counted to its own recipe (D88), so each
   `script sizes:` line reads what it read alone.
2. `motion-light`'s instances are deleted before the eight scripts, so that phase starts as before.
3. A new gate: the four `motion-light` instances' peak at most the script memory limit (224 KB);
   it was logged and read by no check (161.5 KB on the CI).

## Living spec delta

### docs/living-spec/README.md

- Changed: the QEMU image's data partition "blank at every run" → made on the host at every run,
  already holding the realistic home for the sim image, blank for the box's image.

### No longer true

- `docs/architecture.md`: "the data partition blank at every run" and "then six instances ...
  and a script of 32 KB with six" → the prefilled partition, the one replay of four and four.
- `scripts/qemu.sh` header: "the data partition stays blank, so every run formats it".

## Acceptance criteria

- [ ] The CI's QEMU run (firmware clock at the last line) about 150 s shorter than on the runs of
      spec 074's pull request (421 s on 46312747905), read on this pull request's run with the
      runner noted (the runners differ by up to 1.5 times); the qemu job about 8 min or less. The
      partition's making on the host is timed in the run's log (`wl_fatfsgen.py`, under a second
      on the Mac).
- [ ] `engine:` the same figures as before at KB resolution (peak 297 KB, internal minimum
      165 KB, 50 devices reported); both `script sizes:` lines within 2 KB of before, with their
      margin to the 224 KB share in `plan.md`; the eight scripts' runtime within 8 KB (a stated
      risk: that phase now starts after the 32 KB script was loaded beside four live
      `motion-light` instances, deleted only after the replay; before, they were deleted first, and
      QuickJS's collections, which follow the runtime's total, may keep a different garbage). If a
      `script sizes:` figure moves by more than 2 KB, the replays are split back.
- [ ] The run's log has no `storage: formatted` and no `seed:` line; the box's run (`--box`) still
      formats.
- [ ] The four instances' gate fails when its limit is set below the peak (checked once by hand).

## Edge cases

- `firmware/partitions.csv` without `storage`: the run fails, naming it.
- A seventh file added to `SEED`: the run fails until `qemu.sh` reads it (the count is checked).
- The partition made by a newer ESP-IDF that the firmware cannot mount: the firmware formats it,
  the run fails on R1.3.

## Sowel contract

None.

## How the user will check it

The before/after of the qemu job on the pull request's run, the phases from the firmware's clock,
and the gates' figures side by side.
