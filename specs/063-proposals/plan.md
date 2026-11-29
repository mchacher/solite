# Plan: Spec 063

One pull request.

## Steps
- [x] 1. Living spec: the spec, D90, the subset's rows, the roadmap.
- [x] 2. Core: `needs` in the catalogue, `Home::recipe_proposals`, the two routes.
- [x] 3. Interface: `api/proposals.ts`, `SetupModal`, the Discovery button, English and French.
- [x] 4. Docs, `sh scripts/validate.sh --changed`.
- [ ] 5. The full validate (QEMU), a box run once the catalogue carries `needs`.

## Test plan
| Module | Scenario | Expected |
| --- | --- | --- |
| catalogue | `needs` kept; too many needs, an empty need, 5 alternatives, 33 characters | kept; the entry kept without `needs` |
| core unit | `choose`: needs met or not, newer firmware, already instantiated, installed or not | as R2 |
| ui | an install that fails | its reason shown, no instance |
| core unit | a need met by a type, by `data:<category>`, by one of two types; an empty need | met, met, met, not met |
| core unit | `fill`: zone, list slot, single slot, default, optional slot | as R2 |
| core unit | `fill`: a required slot the room lacks, a required slot with no default | `None` |
| api | a relay, a motion sensor | `light_onoff`, `sensor`, with bindings |
| api | unknown device; POST on the route | 404; 405 |
| api | empty catalogue; unknown zone; POST | `[]`; 404; 405 |
| ui | create in a room, bindings posted | equipment and bindings requests |
| ui | add a recipe not held | install, proposals again, instance with the room's params |
| ui | a new room | zone created first |
| ui | nothing to propose | message |
