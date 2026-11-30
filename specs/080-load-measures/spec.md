# Spec 080: Measured under load

## Context

Milestone K, "a box that holds on its own" (docs/roadmap.html, work notes, increment K2). The
later increments K4 (the `devices.json` split), K5 (the shim in native code) and K6 (recipes out of
the home lock) each promise that the radio waits less. Today nothing measures that on the box:
the home lock's hold is timed only by a Mac test (`crates/core/tests/lock_time.rs`), the engine's
loop has no timing at all, and a save is timed only in the QEMU measuring image
(`firmware/src/simulated.rs`, feature `flash-saves`). The box's figure, "roughly 20 to 50 times the
Mac", is an estimate (docs/memory-budget.md). Step 0 of `inputs/note-architecture-taches-messages.md`
says: measure first, beside the `heap:` line.

This spec gives the engine a meter of its own, printed beside the `heap:` line, and a burst that
wakes the 16 recipe instances on the Mac. The figures it reads are the baseline of K4 to K6.

## Goals

1. The engine's loop measures, since boot, its longest wait for the home lock, its longest hold of
   it, its longest stretch away from the radio and its longest save, on every image.
2. The box prints these four figures beside each `heap:` line; the QEMU image and the Mac host
   print them at the end of their run.
3. A Mac measure of the burst that wakes the 16 instances (the most the home holds).
4. The figures of the Mac, QEMU and one pass on the box written in docs/memory-budget.md.

## Out of scope

- Fixing what the figures show: K4, K5, K6.
- A watchdog per thread: K3.
- The figures in the API (`GET /system/resources`) or the interface: the serial line is enough for
  a baseline; added later if the user wants it.
- A burst on the box: decision D39 (no stress against the box); the box pass reads the meter over
  its normal running and one flow.
- Timing the API's own holds of the lock one by one: the engine's wait for the lock is what the
  radio pays for them, and it is measured.

## Requirements

### R1: The engine's load meter (core)

A `LoadMeter` in `crates/core/src/engine/load.rs` keeps four maxima since it was made, in
microseconds, each an `AtomicU32` (the ESP32 has no 64-bit atomics; a figure saturates at
`u32::MAX` µs, 71 minutes; no lock, read from another thread):

- **lock wait**: the time the engine's turn waits to take the home lock (`lock(home)` in
  `engine::run`'s main block);
- **lock held**: the time from that lock taken to its release, the block that applies the
  measures, recomputes the zones, ticks and runs the recipes;
- **away from the radio**: the time from the end of one `radio.poll_pairing()` to the start of the
  next one (the pings, the order runner, the verbose lines and the save step included): the
  longest stretch in which the loop reads nothing from the radio;
- **save**: the time `saver.tick` takes in the loop (one or several files written, or nothing).

A new `engine::run_metered(..., load: &LoadMeter)` records the four at each turn; `engine::run`
keeps its signature and calls it with a meter of its own, so the callers that need no figures
(`firmware/src/script_phase.rs:170`, the six calls of `crates/core/tests/engine.rs`) are
unchanged. The callers that print the line call `run_metered`: `firmware/src/radio_engine.rs:477`,
`firmware/src/simulated.rs:296`, `crates/host/src/serve.rs:792` (the host's only caller, for
`--sim` and `--serve`).

"Away from the radio" starts at the end of the first `poll_pairing` of a `run_metered` call: the
first turn records nothing for it, and a new call (the firmware calls the engine again after a
radio restart, `radio_engine.rs:468-477`) starts its clock again, so no stretch spans a restart.
The last stretch before a stop or an error is never closed (its save is in `save`).

Recording is a `fetch_max`: a few nanoseconds, no allocation. A duration is converted with
`u32::try_from(as_micros()).unwrap_or(u32::MAX)`. The meter's memory is fixed (4 × 4 bytes),
nothing grows; no effect on the interface's budget (a serial line only).

### R2: The `load:` line

`load_line(&LoadSnapshot) -> String` in the core gives:

`load: longest since boot: lock wait <a> ms, lock held <b> ms, away from the radio <c> ms, save <d> ms`

Each figure in milliseconds with one decimal, rounded half up to the tenth in integers
(`(µs + 50) / 100` tenths, saturating): `0.0 ms` for 49 µs, `0.1 ms` for 50 µs, `3770.4 ms` for
3,770,400 µs. A meter that recorded nothing prints `0.0 ms`
everywhere. The line has its own prefix: the `heap:` line and its parsers are unchanged.

### R3: Where it is printed

- **Box (radio image)**: right after each `heap:` line (every 240 s), before the `scripts:` lines.
- **QEMU image** (`firmware/src/simulated.rs`): once at the end of the scenario, after the final
  `saver.tick`: after the `saves:` line in the `flash-saves` build, after `scenario: <n> saves run
  without the emulator's flash` in the others.
- **Mac host** (`crates/host/src/serve.rs`): `log::info!` of the line once `run_metered` returns,
  on `Ok` and on `Err` alike (`--sim` at the end of its scenario, `--serve` on stop).

### R4: The 16-instance burst on the Mac

`crates/core/tests/lock_time.rs` gains an ignored measuring test (run as its others, release,
`--ignored --nocapture`): the realistic home, the builder's 3 instances deleted, seven copies of
`motion-light` installed under other ids through `home.load_installed_script_recipe` (the id
replaced in the text, as `memory_worst_case.rs:499-530` does; the copy helper moved into
`tests/realistic` and shared by both tests), then 16 instances, 2 per recipe, all on the first
zone and its lights; every create answers 201. One motion report wakes all 16 at once; the hold of
the lock per batch is printed (mean and longest over the same turns as the other tests). The
orders the 16 queue are part of the measure: the test prints the orders queued by the first wake
against the queue's bound (`MAX_UNATTENDED`, 32), and says when it is full and the rest refused
(the queue keeps no count of its refusals); a figure, not a gate. The comment "at most 6 instances (D85)"
of the existing test is corrected to the bound it reads (4, `MAX_INSTANCES_PER_SCRIPT`).

### R5: The figures

docs/memory-budget.md gets, in its "What is measured" table, a row per figure of the `load:`
line read on the box (one pass, D39), a row for the QEMU image's line and one for the 16-instance
burst on the Mac; the old row's "on the box roughly 20 to 50 times longer, E, not measured" is
replaced by the box's figure.

The box pass: the radio image of this branch flashed with its storage kept (`box.sh flash --image
radio --keep-storage`, built with `release/update-key.pub`; the user gave their yes to flash for
this autonomous run, 2026-11-30; without it the box rows stay "not measured" and the spec stays
"built, box check pending"), the box's own home running at least two
`heap:` periods (8 minutes), during which one ordinary flow runs once under
`sh scripts/box.sh saves --budget <n>`; the `heap:` and `load:` lines read from its serial log.

## Living spec delta

### docs/living-spec/README.md

- Changed (the radio image's lines, `README.md:62`): every 240 seconds it logs `serial: ...`,
  `heap: ...` **and `load: longest since boot: lock wait <a> ms, lock held <b> ms, away from the
  radio <c> ms, save <d> ms`: the engine's longest wait for the home lock, its longest hold, its
  longest stretch without reading the radio and its longest save, since the boot**.
- New (the QEMU image's end lines, near `README.md:87-119`, and the host's `--sim` end lines):
  the same `load:` line once, when the run ends.

### No longer true

- docs/memory-budget.md:19: "on the box roughly 20 to 50 times longer, **E**, not measured" → the
  measured figure (R5); the other "not measured" mentions of the lock or of the box's save time in
  the same file are checked and updated where the box pass measures them.
- crates/core/tests/lock_time.rs: "A script recipe holds at most 6 instances (D85)" → 4.
- Searched for `heap:`, `lock_time`, `saves:`, `K2` in docs/ (roadmap and decisions excepted),
  README.md, CLAUDE.md, .claude/: no other sentence made false.

## Acceptance criteria

- [x] The box's serial log shows a `load:` line right after each `heap:` line.
- [x] The QEMU run and the host's `--sim` run end with a `load:` line.
- [x] The 16-instance burst is measured on the Mac and its figure is in docs/memory-budget.md.
- [x] The box's four figures (one pass) are in docs/memory-budget.md, replacing the estimate.
- [x] The `heap:` line and every script that reads it are unchanged.

## Edge cases

- A meter read before any turn: all `0.0 ms`.
- A save that writes nothing: its time (near zero) is recorded, the maximum is unchanged.
- A turn that ends with an error (`?` in the loop): the figures recorded so far stay; the error
  path is unchanged.
- Very long figures (a 3.8 s save): printed in full, `3770.4 ms`, no unit switch.
- On the box the line is printed from the radio's read, on the engine's own thread; atomics
  still make the meter readable from any thread (the unit test does it, a later API read may).
- The lock wait counts only the engine's main block, not `pairing_step`'s short locks: the figure
  is a lower bound of the radio's wait, said so beside it in docs/memory-budget.md.

## Sowel contract

None: a serial log line of the box, not part of the API.

## Decided in autonomy

- One line of its own, `load:`, beside `heap:` rather than fields appended to it: the `heap:`
  line has five parsers (`scripts/lib/firmware.sh`, `scripts/box-session.sh`, tests), none touched.
- Maxima since boot, as the `heap:` line's `(min ...)`: the baseline is the worst seen; no reset,
  no average (the Mac tests give the means).
- "Away from the radio" rather than a whole turn: a turn includes the radio's read with its
  timeout, which is idle time; what K4 to K6 shorten is the time the loop reads nothing.
- No burst on the box (D39); the burst runs on the Mac, the box gives the figures of real running.

## How the user will check it

The serial log of the box, the line after `heap:`, and the new rows of docs/memory-budget.md with
the Mac, QEMU and box figures. Result of the box pass, 2026-11-30, the Dongle Max (ESP32-D0WDR2-V3, 16 MB), the radio image of
this branch built with both public keys, flashed with `--keep-storage`, its own home (one
`motion-light` instance):

- One boot of 9 minutes (`box.sh log --image radio --seconds 560`; opening the port resets the
  box, so the capture is its own boot), with one pass over HTTP at 5 minutes (a login, pairing
  closed, the interface's eight reads at once, all 200 in 0.06 to 1.03 s), as R5 asks:
  - at 4 minutes: `load: longest since boot: lock wait 0.0 ms, lock held 12.3 ms, away from the
    radio 19.3 ms, save 0.5 ms`, right after `heap: internal 116 KB free (min 88 KB) ...`;
  - at 8 minutes, after the pass: `load: longest since boot: lock wait 5.9 ms, lock held 12.3 ms,
    away from the radio 19.3 ms, save 0.5 ms`;
  - `flash: 1 writes since boot` (the boot's own): the pass wrote nothing.
- An earlier try ran the pass under `box.sh saves`, which resets the box when it opens the port:
  its figures (lock wait 0.9 ms, saves held) came from a second boot and are not kept.
- QEMU (`sh scripts/qemu.sh`): `load: longest since boot: lock wait 0.2 ms, lock held 27.6 ms, away
  from the radio 111.6 ms, save 92.3 ms`.
- Mac, 16 instances of 8 recipes woken by one motion report: 1339 µs on average, 1836 µs at most.
