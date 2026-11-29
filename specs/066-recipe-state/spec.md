# Spec 066: recipes remember their state and their log across a restart

Written on 2026-11-29 in an autonomous run (the user asleep): each decision is written here with
its reason, for the user's review. Milestone H, the line "recipe logs and state kept across a
restart". Sowel files read: `src/shared/types.ts` (`RecipeInstance`, `RecipeLogEntry`),
`src/recipes/engine/recipe-state-store.ts`, `recipe-manager.ts` (`writeLog`, `getLog`, the restore),
`docs/technical/recipe-development.md` ("Publish at start").

## Context
Today a restart (an update, a power cut, a Wi-Fi reset) empties every instance's `api.state` (the
keys a script keeps: `timerExpiresAt`, `overrideMode`...) and its log (20 lines). Sowel keeps both
in SQLite (`recipe_state`, `recipe_log`) and serves them after a restart. What Sowel does with the
state: the recipe's `createInstance` can read `ctx.state` again at start; its own recipes
(`motion-light`) do **not** re-arm a timer from it (timers are not persisted: "the core keeps
nothing across a restart"). So "an expiry in the past fires at once" is **not** what Sowel does:
Sowel leaves the stale key until the recipe rewrites it. Solite does the same (R4), and says so.

## Goals
- The state text and the log of an instance are the same after a restart, within today's bounds.
- A script can read what it kept (`api.state.get` at `start`), so it can resume by itself.
- The flash writes stay in D39's budget, an older release still starts (D54).

## Out of scope
- Persisting timers (QuickJS closures cannot be saved; Sowel does not either).
- Persisting the log of a deleted instance, or a longer log (`MAX_LOG_ENTRIES` stays 20).
- Putting the file into the `/backup` archive (see D93: runtime state, not configuration).

## Requirements
### R1: what is kept
- Per instance: its state text (a JSON object, at most `MAX_STATE_BYTES`, 512) and its log (at
  most `MAX_LOG_ENTRIES`, 20 entries of at most `MAX_LOG_MESSAGE_BYTES`, 200). The JSON of the log
  entries is Sowel's `RecipeLogEntry` (`id`, `instanceId`, `timestamp` ISO 8601, `message`,
  `level`); the state is the object `GET /recipe-instances` serves.
- The state of a disabled or not yet started instance is the one read and not yet given.

### R2: where, and the older release (D54)
- A new file, `recipe-state.json` (an array of `{id, state, log}`), written by the same saver and
  chunked as the other lists. `recipes.json` is untouched: an older release never reads the new
  file and ignores it, so a rollback cannot stop the box at start. (A new field in `recipes.json`
  would have been ignored too, as serde skips unknown fields, but would have rewritten the 16
  params at every log line.)
- Read at start after `recipes.json`: a missing file is no state; a file that cannot be read, is
  over 128 KiB, is not a JSON array, or an entry that is not whole or names no instance, is
  dropped with a warning. The start never stops for it.

### R3: when (the flash budget, D39)
- Not with the definitions: a log line is not a reason to rewrite a file. `recipe-state.json` is
  written at most every 10 minutes (`RECIPE_STATE_INTERVAL_MS`), only when a state or a log
  changed, and at once on a stop or a flush. At most 6 writes an hour, about 111 KB at worst each.
- A failed write is tried again at the next interval. A power cut loses at most 10 minutes of
  state and log (the devices' values are the same, D13).
- A measure with no recipe changing: no write.

### R4: the restart
- At start the engine gives the instance's kept state to its recipe: the shim loads it into
  `api.state` before the script's `start` runs. The built-in `motion-light`-style scripts rewrite
  their keys at start (as in Sowel): no behaviour change. A script that wants to resume a timer
  reads its own key and decides; an expiry in the past is the script's to fire.
- The kept state is given once, at the first start after the restart; a later stop and start
  (disable/enable, update, failure and return) begins from an empty state as today.
- The log's ids go on after the highest id read.

### R5: bounds
- `MAX_KEPT_FILE_BYTES` (128 KiB) bounds the read; a read state or log is cut to the bounds of R1
  whatever the file says. Worst case in RAM: the file text and its parsed array while it is read,
  about 250 KB, once at start (on the memory budget's list, `docs/memory-budget.md`); the writing
  is chunked by 4 instances (at most 30 KB). The 1 MiB ceiling is not raised.

## Living spec delta
`docs/living-spec/` (the files and the recipes' page): state and log kept in `recipe-state.json`.

## Test plan
- [ ] A restart keeps state and log: write, load a new home, same state in `GET /recipe-instances`
      and same log in `GET .../log`; log ids go on.
- [ ] A file with 40 entries or an oversized state is cut to the bounds on load.
- [ ] `recipes.json` alone (no state file) loads; a corrupt, a huge, a non-array file, and an
      entry for an unknown instance never stop the start.
- [ ] A script reads at `start` what it kept (`api.state.get`).
- [ ] The saver: an hour of log lines every second gives at most 6 writes; none when nothing
      changed; a stop writes at once; an instance deleted is dropped from the file.
- [ ] `recipes.json` bytes unchanged (`recipe_json_bytes.rs`); memory tests green.
- [ ] `sh scripts/validate.sh --changed` green.

## Edge cases
- Instance deleted then another created: new id, no kept state.
- A script whose `start` throws with kept state: the state stays for the next try.
- Clock not set (1970) at a restart: timestamps are kept as read; the saver's interval counts from
  the gate's opening.

## How the user will check it
On the Mac: `cargo run -p solite-host -- --sim scenarios/garage.json --serve`, make the light go
on by motion, stop and start the host: the instance's log and state are still there.

Box (2026-11-29, release 0.9.0 over the air from 0.8.0): the garage's `motion-light` instance had
1 log line; after `POST /system/restart` it has 2 (the kept one and the new start's): the log
survives a restart. Memory unchanged (internal lowest 90 KB, the shared runtime 568 KB). Spec 066
is done.
