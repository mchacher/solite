# Architecture: Spec 063

## Where it lives
- `crates/core/src/home/proposals.rs`: `Home::recipe_proposals(zone)`, built on demand, never kept.
  Pure helpers `need_met` and `fill` (unit-tested beside them). Reads the catalogue's entries
  (`install.catalogue`), the zone's equipments and the categories of the data they bind, and
  `recipes.recipe_info_text(id)` for an installed recipe's slots (the same JSON `GET /recipes`
  serves).
- `crates/core/src/api/devices.rs`: `equipment-proposal`, over `equipments::propose`.
  `crates/core/src/api/zones.rs`: `recipe-proposals`. Both in `api::ROUTES`; the host and the
  firmware route by prefix, so no change there.
- `crates/core/src/recipes/install/catalogue.rs`: `Entry.needs`, `MAX_ENTRY_NEEDS` (4),
  `MAX_NEED_ALTERNATIVES` (4), `MAX_NEED_CHARS` (32), checked in `parse`. The field is inside the
  catalogue's 32 KB bound, read whole; `tests/memory_worst_case.rs` lists the three.
- `ui/src/api/proposals.ts`, `ui/src/components/discovery/SetupModal.tsx`, a "Set up" button in
  `ZigbeeDiscovery.tsx`; the install and the instance go through the existing routes.

## Memory
The answer of `recipe-proposals` is built per request: at most 32 items (the catalogue's bound) of a
few hundred bytes, under the worker's response buffer. No new collection is kept.

## Why two read routes and no accept route
The install is a streamed job on the host and the firmware (`Reply::RecipeJob`); a core route that
installs and creates in one call would have to wait on it. The interface sequences the existing
routes, so the firmware does not change.
