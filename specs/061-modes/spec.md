# Spec 061: minimal modes (roadmap C1)

Written on 2026-11-28 for roadmap item C1 "Minimal modes": Sowel's modes (day, night, away), their
routes and events; no calendar and no triggers at first. Sowel files mirrored:
`src/shared/types.ts` (`Mode`, `ModeWithDetails`, the five `mode.*` events of `EngineEvent`),
`src/api/routes/modes.ts`, `src/modes/mode-manager.ts`, `docs/technical/data-model/modes.md`,
`docs/technical/api-reference.md` (Modes), and Sowel's spec 219 (mode groups, Sowel 1.91.0,
merged 2026-11-28: `Mode.group?`, `Mode.activatedAt?`).

## Decisions (the session, the user asleep, 2026-11-28)
1. The model and the API are Sowel's, groups included.
2. The box's interface does not copy Sowel's modes page (the user finds its UX poor): each group
   is one segmented choice, the ungrouped modes are switches, editing is a modal. The remark is a
   line of the roadmap's "Sowel issues to open".
3. Impacts, calendar and triggers stay out (the impacts are not trivial: they reach orders and
   recipe instances).

## Context
Solite has no modes. Sowel's modes are named states ("Day", "Night", "Away") that a user turns on
and off; a mode's impacts (orders, recipe toggles, recipe parameters per zone), its calendar and
its button triggers are what make it act. The proposals of the roadmap (the rest of C) and the
link with Sowel (G) need the modes to exist first.

## Goals
- Sowel's `Mode` (groups and `activatedAt` included) as Solite's JSON, listed, read, created, updated, deleted, activated and
  deactivated through Sowel's routes, with Sowel's answers and error texts.
- The state of a mode (`active`) survives a restart, as Sowel's.
- The five `mode.*` events on the `modes` topic of `/ws`.
- A Modes page in the interface (Sowel's `ModesPage` and `ModeForm`, cut to what exists).

## Out of scope (what the subset leaves out, in `docs/sowel-subset.md`)
- Impacts: `PUT`/`DELETE /modes/:id/impacts/:zoneId`, `GET /zones/:zoneId/mode-impacts`,
  `POST /modes/:id/apply-to-zone/:zoneId`. A mode is served with `impacts: []`, so Sowel's
  `ModeWithDetails` shape holds; activating a mode changes its state and sends its event, nothing
  else. Impacts come when a recipe or a proposal needs them.
- The calendar (`/calendar/*`, `calendar.*` events) and the mode triggers
  (`GET /modes/:id/triggers`, button bindings): Solite has no buttons bound to effects and no
  calendar.
- Roles: Solite has one account (D47), so Sowel's admin / standard split (issue #912) does not
  apply.
- The audit log rows of the activations (Solite has no audit log).
- Recipes: Sowel's recipes read no mode and receive no mode event; modes act on recipes only
  through their impacts (`recipe_toggle`, `recipe_params`), out of scope above. The script API's
  `mode()` (a draft: "active mode of the zone") stays `Not available in Solite`: Sowel's modes
  belong to no zone, so it is not a small read. The script API is unchanged.
- Backup: `modes.json` is not in the archive of `/backup` yet (a line of the roadmap's inbox); a
  restore leaves the box's modes as they are.

## Requirements
### R1: the model
- `Mode`: `id` (UUID v4), `name`, `icon?`, `description?`, `active`, `createdAt`, `updatedAt`
  (ISO 8601). At most `MAX_MODES` = 8 modes (400 `Too many modes (8)` past it), so that the
  bound is written next to the collection. Name 1 to 64 characters after trimming (Sowel only
  asks it non-empty); icon and description as the zones'.
- Modes are not exclusive: several can be active (Sowel's rule), except within a group.
- `group?`: trimmed, at most 50 characters, empty or `null` means none (400 `Mode group longer
  than 50 characters`, 400 `Mode group must be a string`). A group exists while a mode carries
  its name. `activatedAt?`: the time of the last activation (ISO), absent if never.
- Activating a grouped mode first deactivates the other active modes of its group (one
  `mode.deactivated` each, before its own `mode.activated`). Moving an active mode into a group
  with an active mode keeps the most recently activated active (a mode never activated is the
  oldest, a tie goes to the moved mode), the others get `mode.deactivated`, then `mode.updated`.
- Modes are kept in `modes.json`, written by the saver after the same delay as the zones, read at
  start (a file that cannot be read stops the start, as the others). Factory reset deletes them.

### R2: the routes (Sowel's paths, methods, bodies, answers)
| Route | Answer |
| --- | --- |
| `GET /api/v1/modes` | the modes with `impacts: []`, ordered by name (byte order, as SQLite) |
| `GET /api/v1/modes/:id` | one mode with details; 404 `Mode not found` |
| `POST /api/v1/modes` `{name, icon?, description?, group?}` | 201 the mode; 400 on a missing or invalid field |
| `PUT /api/v1/modes/:id` `{name?, icon?, description?, group?}` | 200 the mode; 404 `Mode not found: <id>` |
| `DELETE /api/v1/modes/:id` | 204; 404 `Mode not found: <id>` |
| `POST /api/v1/modes/:id/activate` and `/deactivate` | 200 `{"ok":true}`; 404 `Mode not found: <id>`; no event when the state is already the asked one |

Unknown fields in a body are refused (400 `Unknown field: f`), as the other Solite routes do
(Sowel lets them pass).

### R3: the events
`mode.created` and `mode.updated` (`mode`), `mode.removed` (`modeId`, `modeName`),
`mode.activated` and `mode.deactivated` (`modeId`, `modeName`), on topic `modes`.

### R4: the interface
A "Modes" entry in the administration menu after Topology; a page where each group is one
segmented choice (a tap picks the mode, a tap on the active one clears the group) and the
ungrouped modes are switches; a modal to create and edit (name, group with the existing groups
suggested, description, icon) and to delete; in French and English. The page follows the live
events.

## Test plan
See `plan.md`.

Box (2026-11-29, release 0.5.0 over the air from 0.4.0): two modes created in one group, the first
activated then the second: the first is deactivated, the second active (Sowel's spec 219 rule);
both deleted (204). The 7 recipes still installed, the shared runtime at 564 KB, the internal
RAM's lowest 90 KB, the devices' data arrive. Spec 061 is done.
