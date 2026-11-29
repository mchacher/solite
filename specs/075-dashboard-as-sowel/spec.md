# Spec 075: dashboard-as-sowel

## Context

The box has no overview: its home is the first room's page (spec 069), and to see the whole home
the user opens room after room. Sowel's home page is its dashboard ("Accueil"): a grid of tiles
the administrator composes, one tile per equipment or one per zone and family, each with its
controls and live state. The roadmap's next item is that page, "strictly Sowel's, no more" (the
user, 2026-11-29): the tiles of the equipments the box serves and the zone tiles, no recipe tile,
the edit mode as Sowel's.

Sowel reference: repository `github.com/mchacher/sowel` at commit `e706a146` (v1.92.x):
`src/shared/types.ts:2448-2491` (`WidgetFamily`, `WidgetConfig`, `DashboardWidget`),
`src/shared/constants.ts:260-272` (`WIDGET_FAMILY_TYPES`), `src/api/routes/dashboard.ts` (the
five routes), `docs/technical/api-reference.md:390-406`, `ui/src/pages/DashboardPage.tsx` and
`ui/src/components/dashboard/` (Sowel specs 033, 098, 149, 196, 201, 208).

Memory: the engine's worst case is 1.7 KB under the 1 MiB ceiling (D23, spec 067); the widgets
are therefore never held in RAM, as the mode impacts (D98).

## Goals

1. The dashboard is the box's home page, at the top of the menu as in Sowel, laid out, styled and
   behaving as Sowel's.
2. The administrator adds a tile for an equipment of a type the box serves, or for a zone and a
   family (lights, shutters, heating, sensors); renames it, changes its icon, picks a sensor's
   shown values, reorders by drag and drop, removes it.
3. Every tile shows its equipment's or zone's live state and acts as in Sowel (switch, dim,
   move a shutter, set a setpoint, all off).
4. The widgets are served at Sowel's routes with Sowel's JSON, kept in a file of their own, never
   in RAM.

## Out of scope

- Recipe tiles (`type: "recipe"`): no recipe of the box declares a `tile`; Sowel itself hides the
  Recipe tab when nothing can be pinned. The route answers as Sowel's does with no tile (R2).
- Tiles of types the box does not serve (energy, solar, weather, water heater, heater, VMC, pool,
  gate, EV, UPS, camera, appliance, water valve, awning, display) and the families `awnings`,
  `water`, `pool`, `displays`, `ventilation`, `power`.
- The timed variant of a tile (`config.timed`, Sowel spec 174): the box has no timed command.
- Anything Sowel's dashboard does not have: no health widget, no modes strip (the roadmap row's
  "modes and health" wording is corrected, decision of the user, 2026-11-29).
- A live event for widget changes: Sowel has none (another browser sees a change at its next
  load).

## Requirements

### R1: Data, Sowel's `DashboardWidget`

A widget is Sowel's `DashboardWidget`: `id` (UUID v4), `type` (`equipment` or `zone`; `recipe`
is a valid value never stored, R2), `label?`, `icon?`, `config?` (`visibleBindings?: string[]`,
`timed?: boolean` kept as given), `equipmentId?`, `zoneId?`, `family?` (`lights`, `shutters`,
`heating`, `sensors`), `displayOrder` (integer), `createdAt` (ISO 8601 UTC). An absent optional
field is omitted from the JSON, as Sowel's `rowToWidget`.

The widgets live in `dashboard-widgets.json`, a JSON array, read when a route needs it and
dropped after: nothing of them is held in RAM between requests. Bounds (written beside the code):
at most 16 widgets; a label of at most 64 characters; an icon key of at most 32 characters; at
most 8 `visibleBindings` of at most 32 characters each (the alias bound, `equipments::MAX_ALIAS_CHARS`,
counted as `api::input::alias` counts); the file at most 4 KiB, checked by its size before it
is read. A change whose result passes a bound is refused (R2). Orphan widgets (R3) do not count
toward the 16 or the 4 KiB, as orphan impacts. A file that cannot be read or parsed is logged once
(a flag of its own, not the impacts') and served as no widget; the next successful write replaces
it. Without a storage handle (some tests), `GET` answers `[]` and a write answers 500, as the
impacts' routes (`api/modes.rs`).

Memory: the ceiling of the worst case (1 MiB) is not raised. The worst-case test fills the file to
its cap and runs the routes with everything alive; 32 widgets and 8 KiB did not pass (1,052,382
bytes), so the caps are 16 widgets and 4 KiB (1,047,343 bytes, 1,233 under the ceiling).

### R2: Routes, Sowel's

| Route | Answer |
| --- | --- |
| `GET /api/v1/dashboard/widgets` | 200, the widgets ordered by `displayOrder`, then `createdAt` |
| `POST /api/v1/dashboard/widgets` | 201 the widget, `displayOrder` = the highest + 1 (0 for the first) |
| `PATCH /api/v1/dashboard/widgets/:id` | 200 the widget; `label`, `icon`, `config` each: absent leaves it, `null` clears it; an empty or absent body answers the widget unchanged |
| `DELETE /api/v1/dashboard/widgets/:id` | 204 |
| `PUT /api/v1/dashboard/widgets/order` | 200 `{"ok":true}`; each listed id gets its index as `displayOrder`; an unknown id is ignored |

Errors, Sowel's texts where Sowel has one:

- `POST`: `type` missing or not one of the three: 400. `equipment` without `equipmentId`, `zone`
  without `zoneId` or `family`, `recipe` without `recipeInstanceId`: 400. A `family` outside the
  four: 400. `Equipment not found` (400) for an unknown equipment; `Zone not found` (400);
  `Recipe instance not found` (400) for an unknown instance and `Recipe declares no tile` (400)
  for a known one (no recipe of the box declares a tile). Solite's own (decision D104): an
  equipment of a type the box does not serve: 400 `Equipment type not supported on the dashboard`;
  a 17th widget, or a `POST` or `PATCH` whose file would pass 4 KiB: 409 `Dashboard is full`
  (the file unchanged); a label, icon or binding past its bound: 400.
- `PATCH` and `DELETE` of an unknown id: 404 `Widget not found`.
- `PUT /order` without an array of non-empty strings in `order`: 400; more than 16 ids: 400; an id
  listed twice takes its last index.
- A body past 4 KiB (the file's cap): 413.
- Unknown fields of a body are ignored, as Sowel's routes do (Sowel's schemas keep
  `additionalProperties` open). `label: ""` is stored and then omitted from the answer (Sowel's
  `rowToWidget` drops an empty label); `label: null` at `POST` means no label; `config: {}` is
  stored and answered as `{}`.
- Attached to Sowel (D91): the API keeps the administrator's writes (D91 refuses a refusal in the
  API); the interface's client refuses the four writes (`ui/src/api/client.ts`,
  `WRITABLE_WHILE_ATTACHED` already does, no change). The one account of the box is the
  administrator, so no other role check exists today (milestone U adds the `user` role).
- Fixed with this spec: the zone orders (`POST /api/v1/zones/:id/orders/:orderKey`) are orders,
  not configuration, and join `WRITABLE_WHILE_ATTACHED` (the zone page's toolbar was refused while
  attached since spec 072, against the living spec's "every write but the orders").

The `config` object is kept as given within its bounds (`visibleBindings` an array of strings,
`timed` a boolean; other keys are dropped).

### R3: Cascades

Deleting an equipment drops the widgets of that equipment; deleting a zone drops the zone widgets
of that zone (Sowel's `ON DELETE CASCADE`). A widget whose equipment or zone is gone (the drop
could not be written) is left out of every answer and dropped at the next write. The factory
reset deletes the file. The file is in the backup archive (ten files); an archive without it
restores an empty dashboard; an older release refuses an archive that holds it (D54, as D98).

### R4: The page

Ported from Sowel's `DashboardPage.tsx` and its components, with their classes, cut to what the
box serves:

- Address `#/dashboard`; an empty or bare hash (`#/`, `#`) opens it (Sowel's wildcard redirects
  to `/dashboard`). The menu's first entry is Sowel's "Accueil" (English "Dashboard", Sowel's `nav.dashboard`) with the
  `LayoutDashboard` icon, above "Maison" and a separator, as Sowel's `Sidebar.tsx:116-123`. The
  zone tree's root ("Maison") still opens the root zone's page.
- Desktop header (`lg` and wider): the page title and `ZoneHeroLead` of the root zone; for the
  administrator the Edit / Done button and, in edit mode, Add widget.
- States: a load error with Retry, a spinner until loaded, the empty state (`LayoutDashboard`
  icon, Sowel's empty title and text, the admin's text and its "add first widget" button), the
  grid.
- The grid: `grid-cols-2 sm:grid-cols-3 lg:grid-cols-4`, every tile the same height
  (`h-[160px] sm:h-[240px]`); below `lg`, "Customize" under the grid and the sticky bottom bar in
  edit mode.
- Tiles by type: `light_onoff`, `light_dimmable`, `light_color` (Sowel's light tile: toggle on a
  click, brightness slider for the dimmable ones); `shutter` (position, open, stop, close);
  `thermostat` (temperature, setpoint stepper); `sensor` and `button` (Sowel's `isSensor`: the sensor
  tile, its values or the last action, `visibleBindings` honoured, the low-battery indicator drawn
  under 30 %, the box keeps no alert feed); `switch` (Sowel's switch presentation: On or Off
  and the toggle only). The recipe mode pills of an equipment (`CardModePills`) as Sowel's.
- Zone tiles, by family over the zone and its sub-zones, Sowel's `ZoneWidget.tsx` with its
  controls, through the zone orders the box serves (`crates/core/src/orders/zone.rs`): lights (on
  count over total, All on, All off, the brightness slider when every light is dimmable:
  `allLightsOn`, `allLightsOff`, `allLightsBrightness`); shutters (count and mean position, open
  and close all, Stop only when every shutter can stop: `allShuttersStop`); heating (mean
  temperature, power on and off, the setpoint stepper: `allThermostatsPowerOn`,
  `allThermostatsPowerOff`, `allThermostatsSetpoint`; Sowel's heater mode menu is cut, the box
  has no heater); sensors (the zone's aggregated values); a zone with nothing of the family shows
  Sowel's `dashboard.noEquipments`.
- Phone (under 640 px): Sowel's `MobileWidgetCard` (its state lines joined with " – ", the empty
  value "–", as v1.92.0) and its tap glyphs, the detail in Sowel's
  bottom sheet (`WidgetDetailSheet`), cut to the types above.
- Edit mode (administrator, not attached to Sowel): drag and drop with Sowel's `@dnd-kit` setup
  (pointer 8 px, touch 300 ms, keyboard), the jiggle on a phone, the grip, delete, the icon
  picker (the icons of the box's families), inline rename, the sensor's bindings picker (a refused
  rename, icon or shown-values change is shown on the page's line above the grid); a drop
  sends `PUT /order` with the whole list. The Add widget window: Sowel's `AddWidgetModal` with
  two tabs, Equipment (a zone, then its equipments of the served types) and Zone (a zone and one
  of the four families).
- Attached to Sowel: the page reads only (no Edit, no Customize), the tiles' orders still work,
  as the zone page (D91).
- The edit mode, the Add widget window and the phone's detail sheet are a lazy chunk, loaded on
  first use; the first load stays under the 170 KB gzip budget. `check-bundle-budget.mjs` also
  checks that `index.html` does not reference the chunk holding dnd-kit.
- The top bar names "Accueil" ("Dashboard") on the dashboard (where you are, D62); on a phone the drawer closes
  when "Accueil" is chosen, as for the other entries.
- Texts: Sowel's keys and French and English texts, no middle dot and no em dash.

## Living spec delta

### docs/living-spec/README.md

- New, "Shows the home in the browser": a Dashboard paragraph: the home page, its tiles, its
  edit mode, the bounds, read only when attached to Sowel.
- New, API section: the five `/api/v1/dashboard/widgets` routes, their answers and bounds.
- Changed, Backup: the plain files of the archive gain `dashboard-widgets.json` (ten files); "a
  release before spec 071 refuses `mode-impacts.json`" gains "and before spec 075
  `dashboard-widgets.json`".
- Changed, attached to Sowel: the zone orders stay allowed with the other orders.
- New: the top bar's "Accueil" on the dashboard.
- New, Storage: `dashboard-widgets.json`, read on demand, never held.
- Changed, Sidebar: "the root of the tree is Sowel's Home entry, which opens the root zone" →
  the first entry is "Accueil" (the dashboard), then "Maison", whose root opens the root zone.
- Changed: "the room shown ... at first the first room with equipments" → an empty address opens
  the dashboard; a zone address opens its room.
- Changed: "The room (spec 069, as Sowel's home page)" → "as Sowel's zone page".
- Fixed in passing: the Memory section's "No mode exists in the tool" (false since spec 061).

### No longer true

Found by searching `home page`, `first room`, `Home entry`, `nine files`, `nine`, `chooseZone`,
`ZonePage`, `mode-impacts.json`, `ARCHIVE_FILES`, `MAX_FILES`, `WRITABLE_WHILE_ATTACHED` in `docs/`, `README.md`, `CLAUDE.md`, `.claude/`: each sentence is rewritten in the
present tense in the same change and listed here during the build.

## Acceptance criteria

- [x] An empty address opens the dashboard; "Accueil" heads the menu.
- [x] A fresh box shows Sowel's empty state with "add first widget".
- [x] A tile is added for a light, a dimmer, a colour bulb, a shutter, a thermostat, a sensor, a
      plug and a button, and for a zone in each of the four families; each shows its live state
      and acts as in Sowel.
- [x] Rename, icon, bindings, drag and drop and delete work and survive a reload.
- [x] Deleting an equipment or a zone removes its tiles.
- [x] The routes answer Sowel's JSON (checked against `DashboardWidget` in the contract test).
- [x] The 17th widget is refused with 409; attached to Sowel, the interface offers no edit and
      its client refuses the writes, while the tiles' orders, zone orders included, still work.
- [x] The memory worst case passes under the unchanged 1 MiB ceiling, the file filled to its cap.
- [x] The first load stays under 170 KB gzip; the edit mode is a lazy chunk.
- [x] Backup and restore keep the dashboard.

## Edge cases

- No widget file: an empty list. A corrupt or oversized file: logged once, an empty list, mended
  by the next write.
- A widget whose equipment or zone is gone: not served, dropped at the next write.
- An equipment whose type changed to one the dashboard does not serve: the tile shows Sowel's
  generic tile (as Sowel does for any type it has no tile for; the button is a sensor, not that case).
- An equipment offline: the tile keeps its last values (Sowel's tiles have no offline look at `e706a146`).
- `PUT /order` with ids missing from the list: the missing keep their order value (Sowel's).
- Two browsers: the second sees a change at its next load (no event, as Sowel).
- A write while a backup reads the files: refused as the impacts' (D98).
- An equipment removed while its tile is shown: the tile disappears at the `equipment.removed`
  event (the store drops it, the page skips a widget without its equipment).

## Sowel contract

Mirrors `DashboardWidget`, `WidgetConfig`, `WidgetFamily` (`src/shared/types.ts:2448-2491`) and
the routes of `src/api/routes/dashboard.ts`. Divergences (decision D104): the bounds and their
409/400, the type check of an equipment, the family subset of four (Sowel's route accepts the
same four, its `VALID_FAMILIES`), no recipe widget ever stored.

## Decided in autonomy

- Zone tiles in, recipe tiles out, strictly Sowel (the user, 2026-11-29).
- 16 widgets and 4 KiB: the 32 and 8 KiB of the impacts (D98) put the worst case at 1,052,382
  bytes, over the 1 MiB ceiling; with 16 and 4 KiB it is 1,047,343 (1,233 bytes under it). Four
  rows of four tiles fit an annex.
- An equipment of an unserved type is refused at `POST`, so the picker and the API agree (the
  user: "only the supported equipments"; Sowel would give it a generic tile).
- The lazy chunk for the edit mode, the Add window and the phone sheet (the user agreed,
  2026-11-29).
- The attached guard stays in the client (D91), and the zone orders' refusal while attached, a
  bug since spec 072, is fixed here because the zone tiles need them.
- Unknown body fields ignored, as Sowel (Solite's other routes refuse them: a divergence of those
  routes, not of this one).
- The roadmap row and the inbox lines (recipe tiles when a recipe declares a tile, timed tiles,
  unserved types, a widget event) are committed to `main` alone (D101), not in this branch.

## How the user will check it

On the Mac, with a new synthetic scenario `scenarios/dashboard.json` (one device of each served
kind: relay, dimmer, colour bulb, shutter, thermostat, temperature sensor, plug, button, taken
from the existing one-device scenarios) and `scripts/demo-dashboard.sh`, which creates a zone and
one equipment per device through the API: `cargo run -p solite-host -- --sim
scenarios/dashboard.json --serve`, the interface at `:8080`: the empty dashboard, a tile per
equipment and a zone tile per family, a light switched from its tile, All off on the zone tile,
a reorder by drag and drop, a reload that keeps it all; screenshots in the Hybrid and Dark themes, desktop and phone width. The box is not
flashed in this run (no explicit yes): its run is one pass in the next box session.

### Result (2026-11-29, on the Mac, the user away: run in autonomy)

`solite-host --sim scenarios/dashboard.json --speed 10` paired the eight synthetic devices
(`--pair 20`), then `--serve 8091 --ui ui/dist`; `scripts/demo-dashboard.sh 8091` made the zone
"Dashboard demo" and its eight equipments; eight equipment tiles and four zone tiles were added
through the API (each 201), and screenshots were taken with Playwright: the empty state ("No
widgets configured", "Add a widget"); the grid on a desktop in Hybrid and Dark (four columns: the
two lights on, the colour bulb off, the shutter at 60 % with its three buttons, the thermostat's
stepper at 19.0°, the sensor's 19.6° and 54 %, the plug on, the button's "toggle" as a sensor, the
zone tiles: lights 2/3, shutters 60 %, heating, sensors); the phone in Dark (Sowel's cards and
their tap glyphs); the edit mode (grips, palette, sliders on the sensors, delete, "Add a widget"
and "Done") and the Add window's two tabs; a tile's title opened the equipment page with
"← Dashboard". The thermostat tile showed "–" for its temperature: the demo's equipment was made
through the API with `deviceIds`, which binds the device's own key `local_temperature`, where
Sowel's `createWithAutoBindings` binds its contract alias `temperature` (a gap older than this
spec, in the roadmap's inbox for `/solite-fix`; the interface's equipment form binds
`temperature`). The box was not flashed (no explicit yes).
