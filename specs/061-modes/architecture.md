# Architecture: spec 061

## Where
- `crates/core/src/modes/mod.rs` (new): `Mode`, `Modes`, `MAX_MODES`, the rules (no I/O).
- `crates/core/src/home/modes_ops.rs` (new): the `Home` side: change flag, live events, the file's
  cursor, factory reset.
- `crates/core/src/api/modes.rs` (new): the routes, a pure function as the zones'.
- `crates/core/src/live/events.rs`: five `EngineEvent` variants; `live/topics.rs` already maps
  `mode.*` to `modes`.
- `crates/core/src/engine/{storage,saver}.rs`: `MODES_FILE = "modes.json"`, `load_modes`, written by
  the saver with the zones, the equipments, the recipes and the settings.
- `ui/src`: `api/modes.ts`, `store/useModes.ts`, `components/modes/{ModesPage,ModeForm}.tsx`, the
  nav entry, the `modes` topic and the `mode.*` events in `useLive.ts`, i18n.

## Decisions
- One file `modes.json` (a JSON array, as `zones.json`), not a key of `settings.json`: the settings
  hold nine strings and are checked against Sowel's keys.
- The list is not streamed: 8 modes of at most about 700 bytes each. The file is written with the
  existing cursor (a kind `SavedModes`).
- `impacts: []` is a constant of the serializer, not a stored field: when impacts come, the shape
  does not change.
- Memory: `MAX_MODES` modes of at most 64 + 32 + 500 characters; added to `memory_worst_case.rs`.
- No firmware change: the firmware reaches the core through `Storage` with a file name; the new
  file is one more name.
