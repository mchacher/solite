# Spec 069: The zone page as Sowel's

## Context

The user (2026-11-29): the zone pages, their equipments and behaviours do not follow Sowel's; the
same UI and UX everywhere it can be, strictly. A comparison of the two (Sowel's `HomePage`,
`/home/:zoneId`, against Solite's `ZonePage`) found: one column where Sowel has two, an "Add
equipment" button in the header where Sowel has a "+" in the panel, no controls on the rows of a
dimmable or colour light, a switch, a shutter or a thermostat although the box has their data
and orders (specs 048, 050, 051), only the name clickable, and a flat zone tree. The zone's work is
cut in two iterations (the user): this one, the page and its equipment rows; the next, the
recipes as Sowel's (spec 070). Second part of "the interface exactly as Sowel's" (roadmap, Next).

Also here, from spec 068's box run: the internal RAM's bar of Settings is orange at rest (Wi-Fi,
radio and system hold about 74 % of it from the start); it gets a threshold of its own.

## Goals

1. The zone page laid out as Sowel's: header, pills, two columns, the Equipments panel with its
   "+" and its empty state.
2. Each equipment row as Sowel's `CompactEquipmentCard`, with its controls for every type the box
   knows.
3. The sidebar's zone tree as Sowel's `SidebarZoneTree`: chevrons, collapse, the active branch open.
4. No middle dot and no em dash in the texts of these pages.
5. The internal RAM's bar coloured by its free RAM against the 64 KB floor.

## Out of scope

- The recipes' panel as Sowel's (spec 070): this one only moves Solite's Recipes panel into the
  right column, its content unchanged.
- A zone's modes (spec 071, mode impacts), the zone commands (all lights, all shutters: zone orders
  the box does not serve), the Activity panel (no activity feed on the box), the pills' 24 h
  sparkline (Sowel's reads a zone history the box does not keep), the water valve and other types
  the box does not know (solar, UPS, EV, pool, gate, heater, VMC, camera, weather).
- The thermostat's power button (`toggle_power`, not served since spec 051): not shown.
- The sidebar's other entries (Administration, Settings, Modes, a Home entry): after Sowel's
  redesign of them (Sowel issue #1345).
- The equipment and device detail pages: unchanged here, apart from their middle dots (R5).

## Requirements

### R1: Layout and header

- The page holds Sowel's `max-w-[1200px]` wrapper. The header: the room's name as Sowel's `h1`
  (shown from `lg`; below it the top bar names the room, as Sowel's) and `ZoneHeroLead` (already
  ported), shown from `sm`. The "Ajouter un équipement" button leaves the header.
- Under it, the pills (`ZoneAggregationPills`, already ported) gain Sowel's shutter pill
  ("open/total, position") for a room with shutters; the separator is a comma, not a middle dot.
- The body: Sowel's grid `grid-cols-1 lg:grid-cols-[1.5fr_1fr] items-start gap-6`; left the
  Equipments panel, right the Recipes panel (Solite's, unchanged, moved).
- No room: Sowel's empty state (an icon disc, "Aucune zone", Sowel's message) with a link to the
  Topology page, in place of today's line.

### R2: The Equipments panel

- Sowel's `Panel` lid "Équipements" with the count and a "+" button (`w-8 h-8 rounded-sm border`)
  that opens the equipment form with the room chosen (today's `NewEquipmentForm`).
- The sections as today (Sowel's `SECTIONS`, `SliceHeader`), the openings' icon Sowel's
  `ShutterClosedIcon` instead of `DoorClosed`.
- Empty room: Sowel's empty state (icon disc, "Aucun équipement", "<room> n'a pas encore
  d'équipement", the "Créer un équipement" button opening the form).

### R3: The equipment row (Sowel's `CompactEquipmentCard`, cut to the box's types)

Common to every row, as Sowel's `EquipmentRow`:
- `group/eqrow relative flex items-center px-[1.1rem] py-[0.55rem] min-h-[52px]
  hover:bg-border-light/40`; the icon tile `w-8 h-8 rounded-md` with Sowel's family colours
  (`tileClasses`), a lit light glowing (`animate-glow`); a shutter's tile drawing its position
  (`ShutterIcon`).
- The name is a link stretched over the whole row (`after:absolute after:inset-0`) to the
  equipment's page; the controls sit above it and keep their own clicks. The name in Sowel's
  `MarqueeName` (two lines, scrolls when cut).
- Readings (`RowReadings`, they give way first on a narrow screen) then controls (`RowControls`,
  never hidden).
- Degraded (a device offline among several, a stale binding): Sowel's icon-only badge inline.
  Offline (every device offline): Sowel's minimal row (muted icon, name, badge, no reading, no
  control). Disabled: the controls hidden, the readings kept (a disabled sensor still shows its
  values), the row no longer dimmed (Sowel's; today's dimming is dropped on purpose).
- A refused order: Solite's text under the row for 5 s stays (`role="alert"`), for every control
  of the row (the power button, a light's brightness or colour, a shutter's buttons and slider, a
  thermostat's stepper): the box answers with a reason Sowel's engine does not have.
- Sliders and steppers send as Sowel's: a slider sends once on release (`useSliderOverride`), the
  setpoint stepper sends after Sowel's pause between clicks (`useSetpointCommit`), so a burst of
  clicks makes one order.

Per type:
- **Lights** (`light_onoff`, `light_dimmable`, `light_color`): Sowel's `LightControl` compact for
  every light type: its power button and, when the light has the order, its brightness slider.
  Sowel's compact row has no colour control (the colour is set on the equipment's page), so
  neither has Solite's.
- **Switch**: `LightControl` compact (its on/off) and, when bound, its live power in W (Sowel's
  `power-reading`), its age when stale.
- **Sensor**: the first value and a low-battery alert as the reading, the other values as extra
  readings that give way first (Sowel's), from `SensorValues`.
- **Shutter**: Sowel's `ShutterStatePill` reading and `ShutterControl` compact (open, stop when
  the shutter can stop, Sowel's `allSupportStop` of `lib/binding-utils`, ported into Solite's
  `bindingUtils.ts`, close; the position slider from `sm`), with `shutter_position`,
  `shutter_move` and `set_shutter_position` (spec 050).
- **Thermostat**: Sowel's inside temperature reading and `ThermostatCard` compact (the setpoint
  stepper, `set_setpoint`, spec 051), without the power button.
- **Button and any other type**: Sowel's generic row: the first binding's value as the reading,
  no control.

### R4: The zone tree (Sowel's `SidebarZoneTree`)

The root as a Home-icon link; deeper zones with a chevron button that opens and closes them
(open by default at depth 0, the active zone's branch opened by itself), the `Layers` icon for a
zone with children, `DoorOpen` otherwise, `text-small`, indent `8 + depth * 12` px; the links stay
Solite's hash links. The opened state lasts for the page's life (Sowel's).

### R5: Texts

No middle dot (U+00B7) and no em dash (U+2014) in what the zone page, the equipment rows, the
pills, the zone tree, the equipment list and page (its binding dialogs included), the device list and page and
Discovery show: each becomes a
comma, a colon, a line break or two separate elements, case by case; an empty value shown as `—`
becomes Sowel's empty mark replaced by an empty cell or "Aucun" / "None". A UI test checks the
French and English messages of the keys these pages use, and the components' own joins.

### R6: The internal RAM's bar (Settings, System)

Its % stays `(total - free) / total`; its colour comes from the free RAM against the box's 64 KB
floor (the internal RAM floor of decisions D27 and D83, the one the box keeps): green while `free` is at least 80 KB, orange
from 64 KB to 80 KB, red under 64 KB. At rest the box has about 97 KB free and 85 KB at its
lowest (spec 068's run), so the bar is green; if a later measure falls under 80 KB at rest, the
bar is orange and says so, as it should. The detail line says the floor: "97 Ko libres, 85 Ko au plus
bas. Seuil de sécurité : 64 Ko". The summary badge takes this colour like the others'.

## Living spec delta

### docs/living-spec/README.md, "Shows the home in the browser"

- Changed: **The room** item → R1 to R3 (two columns, the "+" in the panel, the empty states, the
  rows and their controls per type, the stretched link, the offline and degraded rows).
- Changed: **The room's recipes**: "under its equipments" → in the right column.
- Changed: **Sidebar**: the rooms as a tree with chevrons (R4).
- Changed: the Resources' internal RAM colour rule (R6).
- Changed: a disabled equipment's row is no longer dimmed; its controls are hidden (Sowel's).
- Changed: the "—" of the Devices' Equipment column and the other empty marks (R5).

### No longer true

- `docs/living-spec/README.md`, "The room": "a light with its power button, a sensor with its
  values, any other equipment with its name, icon and status badge; a disabled one dimmed without
  control" and "an "Add equipment" button opens the equipment form" → rewritten (R1 to R3).
- Same file, "The room's recipes": "under its equipments, the **Recipes** panel" → "in the right
  column, the Recipes panel".
- Same file, Devices: "("—" when none)" in the Equipment column, and the bindings' "— when none"
  of the equipment page → R5's empty mark.
- `docs/design-system.md`, any line that says the room is one column or lists the rows' controls:
  searched at build time with "ZonePage", "EquipmentRow", "ZoneTree", "one column".

## Acceptance criteria

- [ ] On a desktop, the room shows two columns: Equipments left, Recipes right; on a phone, one.
- [ ] A dimmable or colour light dims, a switch shows its power, a shutter
      opens, stops, closes and moves to a position, a thermostat's setpoint steps, all from the row.
- [ ] A click anywhere on a row (but its controls) opens the equipment's page.
- [ ] The zone tree folds and unfolds; the active room's branch is open.
- [ ] No middle dot or em dash on these pages.
- [ ] On the box: the internal RAM's bar is green at rest.

## Edge cases

- An equipment with no binding: the generic row with no reading.
- A light with no state order (read only): no control, its state as the reading.
- A shutter that cannot stop: no stop button (Sowel's `allSupportStop`).
- A thermostat with no setpoint binding: its temperature only.
- A switch with no power binding: no power reading.
- Every device offline: the minimal row. A disabled equipment: no control.
- A zone tree of one root only: the root alone, no chevron.
- A very long name: the marquee; on a phone the readings give way, the controls stay.
- The internal RAM at exactly 80 KB and 64 KB free: green, orange; 63.9 KB: red; the summary
  badge takes the worst colour.
- A disabled sensor: its values, no control.

## Sowel contract

Mirrors Sowel's UI files (`../sowel` at build time): `ui/src/pages/HomePage.tsx` (layout, header),
`ui/src/components/home/ZoneEquipmentsView.tsx`, `CompactEquipmentCard.tsx`,
`equipment-row-layout.tsx`, `row-state-icon.tsx`, `ui/src/components/ui/MarqueeName.tsx`,
`ui/src/components/equipments/ShutterControl.tsx`, `ThermostatCard.tsx` and their helpers
(`lib/thermostat-state`, `setpoint`, `hooks/useSetpointCommit`, `lib/power-reading`),
`ui/src/components/icons/ShutterIcons.tsx`, `ui/src/lib/binding-utils.ts` (`allSupportStop`),
`ui/src/hooks/useSliderOverride.ts`, `ui/src/components/layout/SidebarZoneTree.tsx`,
`ZoneAggregationPills.tsx` (shutter pill). No API change. Divergences, decision D96: the rows cut
to the box's types, no thermostat power button, the refused-order text kept, the recipes' panel
kept Solite's until spec 070, the refused-order text under the row, hash links instead of the router's, the middle dots replaced (Sowel
issue #1343), the internal RAM's colour rule.

## How the user will check it

On the Mac (`cargo run -p solite-host -- --sim scenarios/garage.json --serve`): the garage in two
columns, the light's row, the motion sensor's row, the tree. `scenarios/shutter.json` and
`scenarios/thermostat.json` for the shutter's and the thermostat's rows. On the box after the release:
the garage's ZBMINIR2 and SNZB-03PR2 rows, the tree, the internal RAM's bar green.

## Decisions taken for the user (2026-11-29, overrulable)

- A disabled equipment's row is no longer dimmed, as in Sowel; its controls are hidden.
- Sliders send on release and the stepper after a pause, as Sowel's hooks do.
