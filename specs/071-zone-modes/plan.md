# Plan: Spec 071

## Steps

- [x] 1. Living spec, sowel-subset, D98
- [x] 2. Core model, bounds, validation (`modes/impacts.rs`)
- [x] 3. The file: read on demand, written in the request's call; backup and restore
- [x] 4. Routes of R2; `impacts` in the mode answers
- [x] 5. Running on activation, group exclusion and apply-to-zone; `impactCount`
- [x] 6. Deleting a mode, a zone, the factory reset
- [x] 7. Worst-case memory test with the largest file and an activation
- [x] 8. UI: the Modes slice (ports), its API and store
- [x] 9. Docs; QEMU (`sh scripts/qemu.sh`)
- [ ] 10. Box: Night's impact on the ZBMINIR2

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| impacts JSON | serialize an impact of each action type | Sowel's field names (`modeId`, `zoneId`, `orderAlias`, `instanceId`) |
| PUT impact | new pair | 200, the impact; the file written |
| PUT impact | same pair again | replaced, its id kept |
| PUT impact | unknown mode / zone | 404 |
| PUT impact | 8 actions, a 256-byte value accepted; 9 actions, a 257-byte value, a malformed action | 200; 400 |
| PUT impact | a change that would pass 8 KiB | 409, the file unchanged |
| PUT impact | the write fails | 500, the file unchanged |
| PUT impact | unknown equipment or instance | 200; skipped when run |
| PUT impact | 32 pairs accepted, the 33rd | 200; 409 |
| DELETE impact | existing / none | 204 / 404 |
| GET zone impacts | a zone with two modes' impacts | both; `[]` for a zone with none; 404 unknown zone |
| GET mode | a mode with impacts | `impacts` filled (ModeWithDetails) |
| activate | an order action | the order sent as the equipment route sends it |
| activate | recipe_toggle and recipe_params | the instance disabled / its params replaced, others kept |
| activate | an action whose equipment is gone | skipped, logged, the next action runs |
| activate | group exclusion | siblings off first (their events), then the impacts, then `mode.activated` |
| activate | a mode already on | nothing runs, no event |
| activate | deactivate | nothing runs |
| activate | `mode.activated` | Sowel's `{modeId, modeName}` |
| apply-to-zone | existing / none | runs that impact / 404 |
| delete mode / zone / factory reset | with impacts | their impacts gone from the file |
| file | missing; 8 KiB + 1 byte; not JSON | no impact; logged; not rewritten when read, rewritten at the next change |
| restart | an impact set | still there after the home is loaded again |
| backup | export and restore | the impacts come back |
| memory_worst_case | the largest file on disk and an activation | under 1 MiB, ceiling unchanged |
| sowel_contract | the routes | listed, `docs/sowel-subset.md` updated |
| ZoneModesSection | a zone with an impact | the Modes slice, "N active", the row green when active |
| ZoneModesSection | "+" | lists the modes without an impact here; adding one opens the editor |
| ImpactEditor | add an order action and save | PUT with the action |
| ImpactEditor | remove the last action | DELETE |
| ImpactEditor | refused | the box's text in the editor |
| messages | the slice's keys | no U+00B7, no U+2014 |

## Validation

- [ ] Validate command green (`--pre-merge`, critical: QEMU included)
- [ ] Agent review (Opus: the memory, the file read on demand, the running of actions), blocking findings fixed
- [ ] Box run with the batch's release
