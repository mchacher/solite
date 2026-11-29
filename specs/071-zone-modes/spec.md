# Spec 071: A zone's modes (Sowel's mode impacts)

## Context

Fourth part of "the interface exactly as Sowel's" (roadmap, Next). Sowel's Behaviours panel holds
a **Modes** slice: for each zone, what a mode does there when it turns on (Sowel's "impacts"):
"Night switches the garage light off and enables the motion light". The box has modes since spec
061 but no impacts: a mode is served with `impacts: []` and turning it on only changes its state
and sends its events (`docs/sowel-subset.md`). This spec gives the box Sowel's impacts, their
routes and their running, and the zone page Sowel's Modes slice.

Memory: the worst case (`crates/core/tests/memory_worst_case.rs`) has about 1.7 KB left under the
1 MiB ceiling after spec 067. The impacts are therefore **not held in RAM**: they live in a file
and are read when a route or an activation needs them (R3). The 1 MiB ceiling is not raised.

## Goals

1. Sowel's impact routes on the box, with Sowel's JSON.
2. Turning a mode on runs its impacts, as Sowel's `executeImpact`.
3. The zone page's Behaviours panel gains Sowel's Modes slice (`ZoneModesSection`).
4. The impacts are kept across a restart and in the backup, and cost no RAM at rest.

## Out of scope

- The calendar and the triggers of modes (Sowel's), the mode-cycle actions of buttons.
- The Modes page's own impact editor (Sowel edits impacts from the zone page; the Modes page stays
  as spec 061 made it).
- Zone orders as an impact action (they come with spec 072, the zone commands).

## Requirements

### R1: The model (Sowel's `ZoneModeImpact`, `ZoneModeImpactAction`, `src/shared/types.ts`)

- `ZoneModeImpact {id, modeId, zoneId, actions}`; one per (mode, zone) pair.
- `ZoneModeImpactAction`: `{type: "order", equipmentId, orderAlias, value}`,
  `{type: "recipe_toggle", instanceId, enabled}`, `{type: "recipe_params", instanceId, params}`.
- Bounds (written next to them): at most `MAX_IMPACTS` = 32 impacts in all, at most
  `MAX_IMPACT_ACTIONS` = 8 actions per impact, an order's `value` and a `params` object at most
  256 bytes of JSON each, and the file at most `MAX_IMPACTS_FILE_BYTES` = 8 KiB (checked by size
  before it is read, as spec 066's file). The file's cap is the real limit: a typical impact (two
  or three actions of short values) is about 250 bytes, so 32 of them fit; a change whose new file
  would pass 8 KiB is refused (409 `Mode impacts are full`). The 8 KiB cap bounds the transient
  RAM of a read: the text, its parsed form and, on a write, the new text, about 3 × 8 KiB in
  PSRAM for the time of one request, measured by the worst-case test (R3).

### R2: The routes (Sowel's, `docs/technical/api-reference.md`)

- `GET /api/v1/modes/:id` and `GET /api/v1/modes` serve the mode's real `impacts` (Sowel's
  `ModeWithDetails`) instead of `[]`.
- `GET /api/v1/zones/:zoneId/mode-impacts`: the zone's impacts, `[]` when none; 404 for an
  unknown zone.
- `PUT /api/v1/modes/:id/impacts/:zoneId` body `{actions}`: creates or replaces the pair's
  impact (Sowel's upsert, its `id` kept on a replace); 404 unknown mode or zone; 400 a malformed
  action, more than `MAX_IMPACT_ACTIONS`, a value or params too large; 409 when `MAX_IMPACTS` is
  reached by a new pair or the file would pass its cap (Solite's bounds); 200 with the impact. An
  action naming an equipment or an instance that does not exist is accepted and skipped when run,
  as Sowel's.
- `DELETE /api/v1/modes/:id/impacts/:zoneId`: 204, 404 when the pair has none.
- `POST /api/v1/modes/:id/apply-to-zone/:zoneId`: runs that impact now (R4), 200; 404 when the
  pair has none.
- Deleting a mode deletes its impacts; deleting a zone deletes the zone's impacts; the factory
  reset deletes them all. Deleting an equipment or an instance leaves the actions naming it, which
  are skipped when run (R4), as Sowel's.

### R3: Kept in a file, not in RAM

- `mode-impacts.json`, a JSON array of `ZoneModeImpact`, beside `modes.json`. No copy is held in
  RAM between requests: a route or an activation reads the file (size first, `read_capped`), does
  its work and drops it. The reads and writes are `Home` methods taking `&dyn Storage`, as
  `home/script_install.rs` reads an installed recipe's file on demand (around line 325): the engine
  hands its storage to that call, so the core stays free of I/O. A write is done in the same call
  (read, change, write), so two requests never lose each other's change (the engine handles one
  request at a time); the write counts in the flash budget (D39). A failed write answers 500 and
  leaves the file as it was.
- A missing file is no impact; a file that does not parse is logged once and treated as no impact
  (the modes still work), and rewritten at the next change.
- The backup (spec 035, 062) carries the file; a restore brings it back.
- The worst-case memory test runs a mode activation with `MAX_IMPACTS` impacts of
  `MAX_IMPACT_ACTIONS` actions on disk and the reading of the largest file, and stays under the
  unchanged 1 MiB ceiling; if it does not, a bound is lowered (written in the spec's result), never
  the ceiling.

### R4: Running

- When a mode turns on (`POST /modes/:id/activate`, and `apply-to-zone` for one zone), each of its
  impacts runs, each action in order, as Sowel's `executeAction`:
  an `order` goes through the same path as `POST /equipments/:id/orders/:alias` (its refusals
  logged, not stopping the others); a `recipe_toggle` enables or disables the instance as
  `POST /recipe-instances/:id/enable|disable`; a `recipe_params` replaces the given params as
  `PUT /recipe-instances/:id` (the instance's other params kept). An action whose equipment,
  order or instance is gone is skipped with a log line.
- Turning a mode off runs nothing (Sowel's). Activating a mode already on runs nothing and sends no
  event (Sowel's `activateMode` returns early); only `apply-to-zone` runs an impact again.
- A grouped mode turned on: its siblings are turned off first (their `mode.deactivated` events,
  nothing run), then its impacts run, then `mode.activated` (Sowel's order).
- `mode.activated` keeps Sowel's shape `{modeId, modeName}`; the number of impacts run goes to the
  log line, as Sowel's.
- Every call site that turns a mode on reaches the storage: the activate route, apply-to-zone, and
  any engine path that activates a mode (listed in architecture.md).

### R5: The zone page's Modes slice (Sowel's `ZoneModesSection`)

In the Behaviours panel (spec 070), above the Recipes slice: Sowel's slice "Modes" with "N actifs"
/ "N active", a "+" menu listing the modes with no impact for this zone, and one Sowel `ModeRow`
per mode that has an impact here (its name, green when active, its actions as Sowel's `ActionRow`,
edited with Sowel's `ImpactEditor` and `AddActionForm`: an order of one of the zone's equipments
with its value, a recipe instance of the zone enabled or disabled, or its params). Saving sends
`PUT /modes/:id/impacts/:zoneId`; removing the last action, or "Supprimer", sends `DELETE`. The
panel's count adds the modes' impacts to the recipe instances, as Sowel's. The box's refusals show
in the editor. No middle dot or em dash in these texts.

## Living spec delta

### docs/living-spec/README.md

- Changed: "Modes" (spec 061): a mode has impacts per zone, run when it turns on (R1, R4); the
  routes of R2.
- Changed: "The room's recipes" → the Behaviours panel's Modes slice (R5).
- Changed: the backup's contents gain `mode-impacts.json`.
- Changed: `docs/sowel-subset.md`: the impacts are no longer left out; the calendar and triggers
  still are.

### No longer true

- `docs/sowel-subset.md` 285-287: "Left out, each a 404 on the box: the impacts (...); a mode is
  served with `impacts: []`, and activating it changes its state and sends its events, nothing
  else" → rewritten.
- `crates/core/src/modes/mod.rs` header: "No impacts" → rewritten.
- The living spec's Modes item where it says a mode has no impacts.

## Acceptance criteria

- [ ] From a room's page, "+" in Modes, pick Night, add "Garage light: off", save: the row shows.
- [ ] Turning Night on switches the garage light off.
- [ ] After a restart the impact is still there; a backup and restore keep it.
- [ ] The memory worst case passes under the unchanged 1 MiB ceiling.
- [ ] On the box: Night's impact on the ZBMINIR2 switches it off.

## Decisions taken for the user (2026-11-29, overrulable)

- An action naming an equipment or an instance that does not exist is accepted and skipped when
  run, as Sowel's (no existence check at PUT).
- The file's cap is 8 KiB (about 32 typical impacts), to bound the transient RAM of a read.

## Edge cases

- 32 impacts accepted, the 33rd: 409. 8 actions accepted, a 9th: 400. A value of 256 bytes
  accepted, 257: 400. A change that would pass 8 KiB: 409.
- An unknown equipment or instance in an action: accepted, skipped when run.
- The equipment deleted after the impact was set: the action skipped, logged, the others run.
- A file over 8 KiB or that does not parse: no impact, logged; it is not rewritten when read, only
  at the next change.
- Two modes of a group: the sibling turned off runs nothing; the one turned on runs its impacts.
- A mode turned on again while already on: nothing runs, no event (Sowel's).

## Sowel contract

`src/shared/types.ts` (`ZoneModeImpact`, `ZoneModeImpactAction`, `ModeWithDetails`, the
`mode.activated` event's `impactCount`), `src/modes/mode-manager.ts` (`setZoneImpact`,
`removeZoneImpact`, `executeImpact`, `executeAction`, `applyModeToZone`),
`docs/technical/api-reference.md` (the impact routes), Sowel's UI `components/home/ZoneModesSection.tsx`
and its `ModeRow`, `ImpactEditor`, `ActionRow`, `AddActionForm`. Divergences, decision D98: the
bounds and their 400 and 409, the file not held in RAM.

## How the user will check it

On the box after the batch's release: the garage's Modes slice, Night set to switch the ZBMINIR2
off, Night turned on from the Modes page, the light off; a restart, the impact still there.
