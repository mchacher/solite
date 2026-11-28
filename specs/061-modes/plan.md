# Plan: spec 061

One pull request.

## Steps
- [x] 1. Living spec delta: `docs/sowel-subset.md`, living spec, memory budget, architecture.
- [x] 2. Core: `modes` module, `Home` operations, events, storage and saver, factory reset.
- [x] 3. API: the six routes in `ROUTES`, the contract test (types, events, routes).
- [x] 4. Interface: API, store, page, form, nav, live events, i18n; Vitest.
- [x] 5. Docs, `sh scripts/validate.sh --changed`.

## Test plan
| Module | Scenario | Expected |
| --- | --- | --- |
| core modes | create, rename, delete, activate, deactivate | Sowel's JSON; sorted by name; ISO dates |
| core modes | a group: trimmed, blank or null leaves it, 51 characters refused | as Sowel |
| core modes | activate in a group; move an active mode into a group | the others off with their events; the latest activated kept |
| core modes | the 9th mode | 400 `Too many modes (8)` |
| core modes | a file with 12 modes, a duplicate id | 8 kept, duplicate dropped, file rewritten |
| api | each route, its errors (404 texts, 400 name, unknown field, bad JSON) | as spec R2 |
| api | activate twice | second one answers `{"ok":true}`, no second event |
| live | the five events on topic `modes` | received with Sowel's fields; not on another topic |
| saves | a created mode | written to `modes.json` after the delay; read back with its `active` flag |
| saves | a failed write | tried again, as the zones' |
| factory reset | modes exist | gone, `mode.removed` sent |
| contract | `Mode`, `ModeWithDetails` fields, five events, six routes | equal to Sowel's, the left-out routes listed |
| memory | worst case with 8 modes | under the 1 MiB ceiling |
| ui | page lists, creates, edits, deletes, switches; live event updates it | as Sowel's page |
