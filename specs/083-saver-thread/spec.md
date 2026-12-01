# Spec 083: Saves that no longer deafen the radio

## Context

Milestone K. K2 (spec 080) measured the engine's loop on the box; K4 (spec 082) shrank the readings'
file to 7 % of `devices.json` and timed each save: on the box a save costs about 1 s whatever its
size (`devices.json` of 2 devices: write 93 ms, sync 368 ms, the renames and removal 490 ms;
`device-values.json` 941 ms; `recipe-state.json` 1004 ms). The save runs in the engine's loop, so
for that second the loop reads nothing from the radio (`load:` `away from the radio 945.7 ms`),
twice every 10 minutes and at each definition change. The recipes hold the home lock 12.8 ms at
the most: the saves, not the recipes, are what deafens the radio today.

Step 2 of `inputs/note-architecture-taches-messages.md` ("a storage task") answers it: the periodic
saves run on a thread of their own, so the engine's loop keeps reading the radio while a file is
written. A flash write still pauses both cores' caches for each erase or program (tens of ms), but
the UART's interrupt runs from internal RAM (`CONFIG_UART_ISR_IN_IRAM`) into a 4 KB buffer that
holds about 350 ms at 115200 baud, so no frame is lost between two such pauses.

## Goals

1. On the box, the periodic saves run on a `saver` thread; the engine's loop no longer waits for
   them: `away from the radio` drops from about 950 ms to tens of ms while files are saved.
2. Nothing else changes: the same files, the same moments (2 s coalesce, 10 minutes, the clock's
   gate, `saves hold` and `flush`), the stop's forced save, the last rung's save, the radio ladder's
   save, the write counter.

## Out of scope

- The host program and the QEMU image: they keep the saves in the loop (no radio to deafen on the
  host; the QEMU image measures the engine as before).
- A shorter save (fewer renames, FAT settings): an inbox line (the save's fixed cost).
- The recipes out of the home lock (K6, step 1 of the note), the home task (step 3).

## Requirements

### R1: The loop's saves become a parameter (core)

`engine::run_metered` takes the saves as `&mut dyn LoopSaves`, a trait with `feed()` (each turn, the
engine thread's watchdog) and `tick(home, now) -> Result<(), String>` (each turn). `Saver<S>`
implements it as today (`feed` then `tick(home, now, false)`; a tick that is not a stop never
returns an error: a failed write is logged and retried at its retry time), so `engine::run`, the
host and the QEMU image are unchanged in behaviour.

`Saver` becomes `Send`: its gate, feed and sink boxes gain a `Send` bound (`with_gate`, `with_feed`,
the sink), so it can be shared with a thread; the callers' closures already are.

### R2: The `saver` thread (firmware, radio image)

- The engine thread's `Saver` is shared as `Arc<Mutex<Saver<FatStorage>>>`.
- A `saver` thread (stack 12 KB in internal RAM: it reads and writes the flash, D59; core 0), started
  when the engine's loop starts, subscribes to the task watchdog (20 s, as the engine thread), and
  every 200 ms, until its stop flag is set, locks the saver and ticks it (`tick(home, wall_ms(),
  false)`), recording the tick's time as the `load:` line's `save` figure (the meter of spec 080);
  the saver feeds the watchdog before each file (the calling thread's). It never holds the home lock
  across a flash call (the saver locks it per chunk, as today).
- The task watchdog's subscription becomes per task (today one global flag in `supervisor.rs`): the
  engine thread and the `saver` thread each subscribe, feed and unsubscribe their own; the `saver`
  thread unsubscribes before it exits.
- The engine's loop runs with a `LoopSaves` whose `feed()` feeds the engine thread's watchdog and
  whose `tick` writes nothing (`Ok`).
- The stop (the console's restart, an update): `drive` sets the saver thread's stop flag, waits for
  it to exit (at most the tick in progress: every file then due, about 1 s each, as long as the old
  in-loop save), then runs the forced save as today; `STOPPED` is set after both, so the console's
  10 s wait and the update's wait cover the tick in progress.
- The last rung and the radio ladder lock the shared saver with a bound (`try_lock` retried for at
  most 15 s, feeding their own watchdog meanwhile: a tick writes every file due); past it they go
  on without the save, logged (`saver: busy, going on without the save`), as `watch_threads` does
  for a stuck thread. The saver thread itself waits for the lock with `try_lock`, feeding its own
  watchdog.
- Fallback: when the `saver` thread cannot start (`saver: cannot start its thread: ...: the
  engine's loop saves instead`), the engine's loop ticks the shared saver inline, as before the
  spec.
- The thread logs its stack's high-water mark once an hour, or at the stop, like the other job
  threads (`saver: thread stack <n> of 12288 bytes never used`).

### R4: The save's steps timed (firmware)

The `flash:` line names where a save's second goes: `flash: <n> writes since boot (<file>,
<ms> ms: write <a>, sync <b>, names <c>)` (the content written, the file's sync, the renames and
removals that give the complete file its name, in milliseconds), in `firmware/src/storage.rs`.

### R3: Memory

One 12 KB stack in internal RAM, made once, never freed (the box runs about 113 KB free, 88 KB at
its lowest: about 76 KB at its lowest after it, against the 64 KB floor of D23). Nothing grows. A row
in `docs/memory-budget.md`'s internal RAM table.

## Living spec delta

### docs/living-spec/README.md

- Changed (the radio image's saves, around lines 66-82): on the box the saves run on a `saver`
  thread (12 KB, internal RAM, watched by the task watchdog), not in the engine's loop, so the radio
  is read while a file is written; the host and the QEMU image save in their loop.
- Changed (the watchdog, around line 2255): the `saver` thread is subscribed too; the longest
  known block of the engine's loop is no longer a flash write.

### No longer true

- README.md:2255 ("What blocks without reading the radio is a flash write, the longest known being
  the 3.8 s save of a 98 KB `devices.json`") → the saves are on their own thread.
- docs/architecture.md: the engine's loop "save what is due" for the box.
- docs/memory-budget.md: the internal RAM table gains the `saver` stack.
- README.md:66: the `load:` line's `save` is, on the box, the `saver` thread's longest tick.
- crates/core/src/engine/saver.rs:233-234 ("read on the engine thread, never by an API worker"):
  the saver's thread on the box.

## Acceptance criteria

- [x] On the box, from a boot, with saves of about 1 s happening (`flash: ... (<file>, ~1000 ms
      ...)`), every `load:` line's `away from the radio` (a maximum since boot) stays under 100 ms,
      its `save` shows the saver thread's longest tick, and the `serial:` line's `full` count does
      not rise.
- [x] The files are saved at the same moments as before (the Mac's saver tests unchanged).
- [x] A console restart still saves the files due before restarting.
- [x] The internal RAM's lowest free figure stays above the 64 KB floor.

## Edge cases

- A save in progress when the stop is asked: the engine waits for it (the lock), then the forced
  save writes what is still due.
- A failed write on the saver thread: retried at its retry time, as today (same files, same moments).
- The saver thread hangs in a write for more than 20 s: the task watchdog restarts the chip
  (`watchdog`, not a reason of spec 081: accepted).
- The radio at 460800 or 921600 baud (the probe's other speeds): the 4 KB buffer lasts 90 or 45 ms;
  a flash erase is shorter, but the demo checks that the serial line's `full` count does not rise
  during a save (the `serial:` line).
- Saves held by the console: the thread ticks, the gate holds, as today.

## Sowel contract

None.

## Decided in autonomy

- Saves first, recipes later: K2 to K4's measures show the saves (about 1 s each) deafen the radio,
  the recipes (12.8 ms) do not; step 2 of the task note is taken before step 1 (K6), recorded in
  D111 and the roadmap.
- The shared saver behind a mutex rather than a message queue: the rare paths (stop, last rung,
  radio ladder) keep their code; the lock waits at most one file.
- The task watchdog for the `saver` thread rather than a liveness counter of spec 081: it is never
  idle on a queue (it ticks every 200 ms), so the watchdog's rule fits.

## How the user will check it

The box's serial log: a `flash:` line of about 1 s, and the `load:` line after it with `away from
the radio` in tens of ms (it read 945.7 ms before).

Result, 2026-12-01, the Dongle Max, the radio image of this branch flashed by USB with
`--keep-storage`, the box's own home, one capture from a power-on:

- a rename at 60 s: `flash: 2 writes since boot (devices.json, 963 ms: write 115, sync 368, names
  479)`, written by the `saver` thread;
- at 240 s: `serial: 115200 baud, rx buffer 4096 B, highest 0 B, full 0 times` and `load: longest
  since boot: lock wait 0.0 ms, lock held 12.5 ms, away from the radio 14.8 ms, save 966.5 ms`:
  the radio was read throughout the save (945.7 ms away before, spec 082), and `save` is the
  thread's tick;
- an asked restart (`POST /api/v1/system/restart`) at 257 s: `saver: thread stack 9212 of 12288
  bytes never used`, the stop's save `flash: 3 writes since boot (recipe-state.json, 1009 ms ...)`,
  `restarting`; next boot `supervisor: boot after asked`.
- The code-review fixes (the 15 s bounded waits feeding the watchdog, the living spec's fallback and
  stop lines) came after this run, covered by the Mac tests and the firmware build.
