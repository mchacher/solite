# Spec 063: the box proposes (pair a sensor, pick the room, accept a recipe)

Written on 2026-11-29 from the roadmap row "The box proposes" (rest of milestone C) and the true
north: "pair a sensor and pick the room, it proposes a relevant recipe". The user was asleep: every
decision below was taken by the builder, with its reason, for the user to read.

## Context
`equipments::propose` (spec 027) gives the type and bindings a paired device suggests, but nothing
exposes it ("Sowel has no route for it"). A recipe is installed from the Plugins page, its
instance filled by hand in a form. The catalogue (spec 042) holds a recipe's name, description and
file, not what it needs. Nothing links a pairing to a recipe.

## Goals
- After a pairing, one dialog: the equipment the box proposes for the device, the room to put it in
  (an existing one or a new one), then the recipes that fit that room, each added in one click.
- A click on a recipe the box does not hold installs it from the catalogue first (the existing
  install route), then creates the instance with its settings filled from the room.

## Out of scope
- Proposals for a device that is not just paired (a "propose" button on every device page).
- Recipes whose required settings the room cannot fill (a schedule's times, a thermostat's
  set-points): they are not proposed once installed, and are added from the room's page.
- An automatic install without a click (the user's yes is the click on "Add").
- A route on Sowel's side (Sowel issue, `docs/roadmap.md`).

## Requirements
### R1: the equipment a device suggests
`GET /api/v1/devices/:id/equipment-proposal` (Solite's own, D90) answers 200 `{type, name,
dataBindings: [{deviceDataId, alias}], orderBindings: [{deviceOrderId, alias}]}` from
`equipments::propose` (the bodies `POST /equipments/:id/data-bindings` takes), 404 `Device not
found`, 404 `No equipment to propose` for a device that is none (a battery alone). It creates
nothing: the interface creates the equipment once the room is picked, with Sowel's own routes.

### R2: the recipes that fit a room
- A catalogue entry gains an optional `needs` (Solite's own): a list, at most 4, of needs that must
  all be met; a need is a list, at most 4, of alternatives of at most 32 characters, one of which
  is enough; an alternative is an equipment type (`light_onoff`) or `data:<category>`
  (`data:motion`). A `needs` past a bound keeps its entry in the catalogue, without `needs` (never proposed), and the
  reason is logged: one bad entry never blocks the other recipes. Decision: the hint lives in the catalogue, not in the script's info, because a
  not-yet-installed recipe has no info, and Sowel's `RecipeInfo` has no such field to mirror.
- `GET /api/v1/zones/:id/recipe-proposals` (Solite's own, D90) answers the catalogue's entries,
  in its order, whose `needs` the zone meets (its own enabled equipments, sub-zones not counted:
  their types and the categories of the data they bind), skipping an entry without `needs` and one
  that needs a newer firmware, and a recipe that already has an instance holding this zone (so a
  second device in the room does not duplicate it). 404 `Zone not found`.
- Each item: `{recipeId, name, description, icon?, repo, installed, params}`. Installed: `params`
  is the body's `params` of `POST /recipe-instances`, made from the recipe's own slots: the zone
  slot is the room; each equipment slot takes the room's equipments of the types its
  `equipmentType` constraint names (all for a `list` slot, the first otherwise); a required slot
  with a `defaultValue` takes it. A required slot the room cannot fill drops the recipe from the
  list. Not installed: `params` is `null` (the info is not held).

### R3: the interface
A "Set up" button on each device found in Discovery opens a dialog: the proposal (type, bindings
count, editable name), the room (the zones, or "A new room…" with a name), "Create the
equipment" (zone if new, equipment, bindings; a refused binding deletes the equipment again),
then the recipe proposals, each with "Add": install if needed, read the proposals again for the
`params`, create the instance. English and French.

## Living spec delta
- `docs/living-spec/README.md`: "Proposals" bullet (exposed by the two routes), the catalogue's
  `needs`, the Discovery dialog.
- `docs/sowel-subset.md`: the two routes in the routes and Deviations tables; `docs/decisions.md`
  D90; `docs/architecture.md`; `docs/roadmap.md` (inbox, Sowel issue, row), `docs/roadmap.html`.

## Acceptance criteria
- [ ] A relay proposes `light_onoff` with its bindings; a motion sensor `sensor`; an unknown device
      404.
- [ ] A room with a motion sensor and a light gets `motion-light`, a room with a button and a light
      `switch-light` (given the catalogue's `needs`); a room with a light only gets neither.
- [ ] In the dialog, "Add" on a recipe not held installs it, then creates the instance from the room.
- [ ] `sh scripts/validate.sh --changed` green; the worst-case memory test still under its ceiling.

## Edge cases
- A required equipment slot with no `equipmentType` constraint is not filled: the installed recipe
  is not proposed (it is added from the room's page). None of the catalogue's recipes has one.
- A failed creation after a new room was made keeps that room in the dialog: a retry with the same
  name reuses it and makes no second zone.

## Open decisions (taken, for the user to read)
1. The matching hint is in the catalogue (`needs`), not derived from the slots alone: slots say what
   a recipe controls (a light), not what triggers it (motion), and an uninstalled recipe has none.
   The slots still decide the settings and drop an unfillable recipe. The catalogue of
   `mchacher/solite-recipes` needs the field added by the user for proposals to appear.
2. The equipment is created by the interface from the proposal route, not by one atomic route: fewer
   new routes, the rollback is the interface's.
3. Sub-zones are not counted in a room, to keep the rule plain.
4. The follow-up, if wanted: proposals from the device's page and an atomic server-side accept.

Box (2026-11-29, release 0.6.0 over the air, the catalogue v2026.11.29 with its `needs`): the
relay is proposed as `light_onoff` with its state data and order, the motion sensor with its
illuminance, occupancy (category `motion`) and battery; the garage, whose `motion-light` already
runs, gets no recipe proposed (an instantiated recipe is left out), the home zone none either.
Spec 063 is done.
