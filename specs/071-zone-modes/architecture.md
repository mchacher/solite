# Architecture: Spec 071

## Overview

```
PUT/DELETE impact ─> api ─> read mode-impacts.json (size first) ─> change ─> saver writes it (D39)
POST activate / group exclusion / apply-to-zone ─> Home turns the mode on ─> the impacts of that
   mode read from the file ─> each action: equipment order | recipe enable/disable | recipe params
GET /modes, /modes/:id, /zones/:id/mode-impacts ─> read the file, answer, drop it
```

The impacts are never held between requests (memory: the worst case has 1.7 KB left).

## Data

- `mode-impacts.json`: a JSON array of `ZoneModeImpact` (`crates/core/src/modes/impacts.rs`, new),
  at most `MAX_IMPACTS` (32), `MAX_IMPACT_ACTIONS` (8) each, values and params at most 256 B, the
  file at most 8 KiB (`MAX_IMPACTS_FILE_BYTES`), size checked before reading.
- `EngineEvent::ModeActivated` unchanged (Sowel's shape); the impacts run are counted in the log.

## Where the file is read

The core's `Home` does no I/O, but takes the `Storage` trait for a call, as
`home/script_install.rs` (around line 325) reads an installed recipe on demand through
`&dyn Storage` and `read_bytes`. The impacts follow it: `Home::mode_impacts(&self, storage)`,
`Home::set_mode_impact(&mut self, storage, ...)`, `Home::remove_mode_impact(...)`, and the
activation `Home::set_mode_active(&mut self, storage, ...)` take the engine's storage, read with
`read_capped(MODE_IMPACTS_FILE, MAX_IMPACTS_FILE_BYTES)` (`engine/storage.rs`, around line 269),
change, and write in the same call. The core's `Home` holds a handle on the program's storage
(`Home::set_impact_storage`, given by `crates/host/src/serve.rs` and `firmware/src/scripts.rs`, as
the script files' reader is), since the API's `handle` has no storage argument; the routes take
the handle from the home and hand it to the methods, so the methods still take `&dyn Storage`.
A write is refused (409) while a backup reads the files or a restore waits for the restart (the
saver's `WriteMark`), and, being in the request's own call, ignores the console's `saves hold`.

### The call sites that turn a mode on

1. `POST /modes/:id/activate`: `api/modes.rs::switch` -> `Home::set_mode_active` ->
   `Home::run_mode_impacts` (the only call that turns a mode on; the siblings turned off by a
   group run nothing).
2. `POST /modes/:id/apply-to-zone/:zoneId`: `api/modes.rs` -> `Home::apply_mode_to_zone` -> one
   impact run, the mode's state unchanged.
3. None in the engine's loop, the recipes, the script API (`mode()` answers `Not available in
   Solite`), the factory reset (it deletes modes, it never turns one on) or the start (a mode
   active at the start is not run again). `Modes::update` can only turn modes off.

The impacts of a list are kept as JSON text of their actions (`ZoneModeImpact.actions` is a
`RawValue`), so a read holds about the file's size once, not twice as a typed tree.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/modes/impacts.rs` (new), `modes/mod.rs` | the model, bounds, parse, validate, upsert, remove |
| `crates/core/src/engine/storage.rs`, `saver.rs`, `mod.rs` | the file, read on demand, written through the saver |
| `crates/core/src/home/modes_ops.rs`, `equipment_ops.rs`, `recipe_ops.rs` | run the actions; deleting a mode or a zone removes its impacts |
| `crates/core/src/api/*` | the routes of R2; `impacts` in the mode answers |
| `crates/core/src/backup*` | the file in the backup and restore |
| `crates/core/tests/` (modes, api, memory_worst_case, sowel_contract) | the tests |
| `ui/src/components/home/ZoneModesSection.tsx` and its rows and editors (ports) | the Modes slice |
| `ui/src/api/modes.ts`, `types.ts`, `store/useModes.ts` | the impact routes and types |
| `docs/living-spec/README.md`, `docs/sowel-subset.md`, `docs/decisions.md` (D98) | as the spec says |
