# Spec 084: More equipment types (water heater, heater, water valve)

## Context

Roadmap row "More equipment types" (milestone I2, "Equipment types without rules"). Solite accepts
Sowel's 31 equipment types but gives behaviour (binding rules, controls, zone counts) to 8 of them
(`crates/core/src/equipments/rules.rs`, D43); a water heater, an electric heater or a water valve
can be created but binds nothing and shows no control. An annex often has exactly these: a water
heater on a metered relay, an electric heater on a relay (or its pilot-wire relay), an irrigation
or water valve. Sowel's rules live in `ui/src/components/equipments/bindingUtils.ts`
(origin/main), its zone counts in `src/zones/zone-aggregator.ts`, its heater contract in
`src/shared/heater-contract.ts` (spec 217), its recipe in `sowel-recipe-presence-heater` (v1.0.1).

## Goals

1. `water_heater`, `heater` (relay wiring) and `water_valve` get Sowel's binding rules, aliases,
   on/off control and dashboard tile, as Sowel's.
2. A zone counts its water valves (`waterValvesTotal`, `waterValvesOpen`) as Sowel does.
3. Sowel's `presence-heater` recipe joins the catalogue as a script, same id, slots and behaviour.

## Out of scope

- `vmc` (two speeds, Sowel's candidate rule of spec 153): a later increment.
- The heater's pilot-wire wiring (`pilot_wire_mode`, `set_pilot_wire_mode`): needs categories and
  vendor definitions from the rest of I1.
- The water valve's irrigation keys and flow (vendor datapoints): their aliases are kept, nothing
  produces them yet; `waterFlowSum` stays absent.
- The zone order `allHeatersMode`, the power submeters total.
- The other 20 types: "as a real device needs one".

## Requirements

### R1: Binding rules (core, `rules.rs`), as Sowel's `bindingUtils.ts`

- `water_heater`: data `light_state`, `temperature`, `power`, `energy`; orders `state`, `on`,
  `R1`..`R4`; type alias `temperature` → `water_temperature` (kept out of the room's average).
- `heater`: data `generic`, `light_state` (`pilot_wire_mode` not produced); orders `state`, `on`,
  `R1`..`R4` (aliased `state`).
- `water_valve`: data `light_state`, `battery`, `generic`; orders `state`, `irrigation_duration`,
  `irrigation_interval`, `irrigation_capacity`, `total_number`, `auto_close_when_water_shortage`;
  aliases `current_device_status` → `status`, `irrigation_duration` → `duration`,
  `irrigation_interval` → `interval`, `irrigation_capacity` → `capacity`, `total_number` → `cycles`,
  `auto_close_when_water_shortage` → `autoCloseOnShortage`; order category `valve_toggle` → `state`.
- `has_rules` lists the 11 types; the dashboard accepts them (D104's rule: a type with rules).
- Recognition (`propose.rs`) never proposes the three: they are picked by hand, as `door`; a plain
  relay is still proposed as `light_onoff`.
- Named deviation (`docs/sowel-subset.md`, "Deviations"): the heater's `pilot_wire_mode` data,
  `set_pilot_wire_mode` order category and `HEATER_CATEGORY_ALIASES` are not ported (no device of
  Solite produces them yet).
- A valve's bindings are capped by `MAX_BINDINGS` (8 + 8, D80), above Sowel's 6 order keys.

### R2: The water valves of a zone (core, `zones/aggregate.rs`), as `accumulateWaterValve`

Each `water_valve` that is not offline (an offline equipment is skipped before counting, as Sowel's
`computeDirectAccumulator`; a degraded one counts) adds 1 to `waterValvesTotal`; it adds 1 to
`waterValvesOpen` when its binding aliased `state` is on. Its bindings stay out of the room's other
figures and of `unavailable` (as today). A child zone's valves roll up into its parent as the other
counts do. The aggregation's running sum (`Sum`) gains the two counters; the zone's fields exist;
nothing grows.

### R3: The interface (`ui/`)

- The equipment form offers the three types (labels and icons in English and French, Sowel's).
- The water heater: Sowel's row and tile in subset: the on/off toggle, the power when bound, the
  water temperature when bound; the day's energy is left out (Solite keeps no day computation).
- The heater: Sowel's `HeaterControl` (relay branch) and `HeaterModeBadge`, with
  `ui/src/lib/heater-contract.ts` ported in subset (relay wiring only: `relayMode`,
  `resolveHeaterState`): relay on = eco, off = comfort, the strings "ON"/"OFF" read as such, an
  unknown reading shows both buttons and assumes nothing; the order sent is the relay's on for eco,
  off for comfort; labels `controls.heater.*` in English and French.
- The water valve: a plain on/off toggle; the irrigation settings and the flow are left out (said in
  the subset doc).
- Every hard-coded type list of the interface takes the three where Sowel's does:
  `EquipmentDetailPage.tsx` (`SWITCHABLE`), `CompactEquipmentCard.tsx` (`isKnownType`, the
  controls), `equipment-running.ts` (the tile's colour from `relayStateOn`), `useEquipmentState.ts`,
  `widget-zone.ts`, `binding-candidates.ts`, `resolveWidgetPresentation.tsx` (a pinned tile shows the
  type's control as its row does).
- The zone's water-valve pill comes back (open of total), as Sowel's.
- The client's binding mirror (`bindingUtils.ts`) carries the same rules as R1.

### R4: The `presence-heater` recipe

`recipes/scripts/presence-heater.js`, ported from `sowel-recipe-presence-heater` 1.0.1 (its source
read with `gh api` and followed line by line; if it cannot be read, the port follows the registry
description and `presence-thermostat.js`, and says so) as specs
052, 054 and 055 ported theirs: same id, slots (`zone`; `heaters`, equipments of type `heater` with
an order aliased `state`; `timeout` default 30m; `nightStart`, `nightEnd`; `maxOnDuration`), texts
in English and French, behaviour (motion in the zone → comfort; no motion for `timeout` → eco; the
night window forces eco; `maxOnDuration` forces eco; comfort = relay off, eco = relay on; the
current mode in the state, key `currentMode`, values `comfort` and `eco`). The order sent: `state`
with the value the heater's order accepts for on and off (its enum value matching `on`/`off`, else
"ON"/"OFF"), as Sowel's `heaterModeOrder`. Slots: the `heaters` slot is a list with
`constraints.equipmentType: "heater"` (checked by `slots.rs`) and `validate` refuses a heater with no
`state` order with Sowel's text. Before the clock is set, no night window (as `presence-thermostat`).
Within the bounds: 32 KB of source, 4 instances, 224 KB, 200 ms a call; the catalogue's lists of
scripts take it (`firmware/src/script_phase.rs`'s sources, `engine_layouts.rs`, the memory tests and
`docs/memory-budget.md` that count the catalogue, a pinned response as for `presence-thermostat`), and
the QEMU phase still passes with nine scripts in the catalogue (eight loaded at once, the bound).
It is signed with the recipe key at the next release (no key in the repository); the tests load
its source as the other catalogue scripts.

### R5: Contract

`docs/sowel-subset.md`: the table of types with behaviour gains the three (the contract test reads
it); the snapshot rewritten if Sowel's files changed; a new decision replaces D43's "eight types"
and "water valve counts stay 0".

## Living spec delta

### docs/living-spec/README.md

- Changed (equipments): 11 types with behaviour (the three added, their bindings and controls).
- Changed (zones): `waterValvesTotal` and `waterValvesOpen` are counted.
- New (recipes): `presence-heater` in the catalogue (after its release signing).

### No longer true

- docs/sowel-subset.md:14 and :214-228 ("the other 23 are accepted without rules") → 20; the
  "proposed by recognition" sentence for the three rows.
- README.md:759-763, :1620, :1784 (eight types, the other 23, the valve's bindings and counts),
  :1172 checked; :145-149 (the catalogue's script count).
- docs/design-system.md:42, :116 (the valve pill), :117 (the card's controls).
- docs/architecture.md:41.
- D43 (decisions.md:732-741): superseded by D112.
- UI headers: `equipment-running.ts:2`, `ui/src/components/home/ZoneAggregationPills.tsx:2-4`, the
  dashboard files saying the box has no heater.
- `rules.rs` header (the heater, water heater and valve aliases "cut on purpose").
- `ui/.../bindingUtils.ts` header, `ZoneAggregationPills.tsx` comment on the cut pill.

## Acceptance criteria

- [x] A metered relay bound to a water heater gives it `state`, `power`, `energy`,
      `water_temperature`; its toggle switches the relay.
- [x] A relay bound to a heater gives it `state`; its toggle reads eco/comfort.
- [x] A zone with two water valves, one open, shows "1 of 2".
- [x] `presence-heater` passes the plan's scenarios (motion → comfort, timeout → eco, night → eco,
      max duration → eco, refusal without `state`).
- [x] The contract test passes with the three rows.

## Edge cases

- A water heater's temperature never enters the room's temperature (alias).
- A water valve with no `state` binding: counted in the total, never open.
- A heater bound to a device with `R1`..`R4`: aliased `state`, as Sowel.
- `presence-heater` with a heater lacking a `state` order: refused at validation (Sowel's text).
- `presence-heater` at the night window's edges, across midnight.

## Sowel contract

`src/shared/types.ts` (the zone fields, `EquipmentType`; it wins over the docs),
`ui/src/components/equipments/bindingUtils.ts` (RELEVANT_DATA, RELEVANT_ORDERS,
RELEVANT_ORDER_CATEGORIES, aliases), `src/zones/zone-aggregator.ts` (`accumulateWaterValve`),
`src/shared/heater-contract.ts` and `ui/src/lib/heater-contract.ts` (relay wiring),
`ui/src/components/equipments/HeaterControl.tsx`, `HeaterModeBadge` (`controls.heater.*`), `src/shared/types.ts` (zone fields), the recipe
repository `sowel-recipe-presence-heater` 1.0.1. A subset; one named deviation (the pilot wire).

## Decided in autonomy

- The heater in relay wiring only (the pilot wire needs I1's rest); `vmc` deferred (a candidate
  rule and a three-state control of its own).
- The recipe enters the catalogue's sources now, signed at the next release.

## How the user will check it

Mac: the host with a scenario of a metered relay and a valve (simulated radio), the interface's
zone page with the three equipments, their controls and the valve pill; the recipe's tests. Box:
the box's own relay bound as a water heater once (a definition write), its toggle from the
interface. Result, 2026-12-01, Mac (the host with `scenarios/plug.json`, a metered plug, simulated radio): a
`water_heater` made on the plug binds `state` (light_state), `power`, `energy` (and `current`: the
API's create with `deviceIds` binds every data, as Sowel's `createWithAutoBindings`; the form's
binding plan filters by type), its order `state` OFF answered 200, its dashboard pin 201 (400
before); a `water_valve` on the same plug: the zone's `waterValvesOpen` 1, `waterValvesTotal` 1,
`lightsOn` 0 (the water heater counts as no light).

Box, 2026-12-01, the image of this branch flashed by USB with `--keep-storage`: the box's own
ZBMINIR2 relay bound as a test `water_heater` gives the binding `state` (`light_state`, false) and
the order `state`; the test equipment then deleted (two definition writes); no order was sent to the
relay (it drives something real in the home).

