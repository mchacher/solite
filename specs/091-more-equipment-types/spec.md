# Spec 091: More equipment types (energy meters, awnings, doors and gates, pool)

## Context

Roadmap rows "Energy meters", "Awnings, doors and gates" and "Pool" (milestone I2, "Equipment types
without rules"). After spec 084 Solite gives behaviour (binding rules, controls, tiles) to 11 of
Sowel's 31 equipment types (D112). Nine more are things a Zigbee box meets in an annex:
`energy_meter`, `main_energy_meter`, `energy_production_meter`, `appliance`, `awning`, `door`,
`gate`, `pool_pump`, `pool_cover`. They can be created today but bind nothing and show no control.
With this spec 20 of the 31 types have behaviour. The other 11 stay without rules: ten come from a
network or a cloud (`weather`, `weather_forecast`, `solar_panel`, `media_player`, `camera`,
`display`, `ups`, `ev_charger`, `electric_vehicle`, `pool_heat_pump`, the user, 2026-12-01) and
`vmc` waits (see "Out of scope").

One spec, **one pull request**, built in this order: **A** energy, **B** openings (awning, door,
gate), **D** pool (the block letters keep the roadmap's order; the
ventilation block C is not in this spec). A block's steps leave the tree green, but the three are
merged together.

Sowel's sources (origin/main of `../sowel`; `src/shared/types.ts` wins over the docs):
`ui/src/components/equipments/bindingUtils.ts` (RELEVANT_DATA, RELEVANT_ORDERS, the alias maps,
`computeBindingPlan`), `src/shared/binding-candidates.ts` (specs 150, 190), `src/shared/door-state.ts`
(spec 190), `src/equipments/equipment-manager.ts` (`create`'s 409s, `createWithAutoBindings`,
`deriveGateState`, `buildGateStateBinding`, `trackGatePending`, `deriveCoverState`,
`buildCoverStateBinding`, the propagation at ~2104-2135), `src/equipments/equipment-status.ts`,
`src/zones/zone-aggregator.ts` (`accumulateDoor`), and the UI: `EquipmentWidget.tsx`,
`ZoneWidget.tsx` (`ZoneAwningWidget`), `GateControl.tsx`, `door-pill.ts`, `gate-confirm.ts`,
`AppliancePanel.tsx`, `lib/appliance.ts`, `lib/energy-meter-display.ts`, `WidgetIcons.tsx`,
`components/icons/AwningIcon.tsx`, `ZoneAggregationPills.tsx`.

## Goals

1. The nine types get Sowel's binding rules, aliases, controls and dashboard tiles, as Sowel's.
2. A gate shows whether it is open (a contact) and a pool cover its state.
3. A zone counts its doors (`doorsTotal`, `doorsOpen`), as Sowel does; awnings, pool covers and pool
   pumps stay out of the shutter and light counts, as Sowel's.
4. The icons cut from `WidgetIcons.tsx` for these families come back from Sowel's file, unchanged.

## Out of scope

- **Ventilation (`vmc`)**: waits until a two-channel relay definition exists. It needs ordered
  sending of relay steps (break before make), a computed speed and `computedData`; none is built
  here. The roadmap row "Ventilation" stays in Next with that condition.
- **Metering staleness** (Sowel's electrical freshness windows on the metering types): not judged
  here; the status rules are unchanged. A roadmap inbox line says: "after spec 090's faster
  reporting pace, judge electrical staleness as Sowel".
- Energy history and views: day, hour, month computed energy, the `/energy` pages (spec 086's
  increments and spec 090). A meter's tile shows the live power only.
- The zone's `powerTotal` (Sowel's spec 170): stays `null`. `waterFlowTotal`, `allHeatersMode`.
- The appliance's run state derived from a plug (Sowel's spec 213) and its cycle tracking.
- The gate's confirmation (specs 146, 196), `invertDirection` (specs 154, 155), the LoRa `RS*`
  reed switches, the multi-action gate (an enum order with `OPEN`/`CLOSE`/`STOP` buttons): no
  Solite device produces them.
- The appliance's job phase, progress and remaining time: no Solite device produces them.
- The pool pump's daily runtime and the pool water temperature tracker; `pool_heat_pump`.
- The per-binding category override (`inferBindingCategory`): Solite's orders carry
  `light_toggle`, `shutter_move` and `set_shutter_position`, which the global aliases resolve.
- Recipes of these families (`pool-pump-schedule`, `appliance-cycle`...): later.

## Requirements

### R1: Binding rules (core, `equipments/rules.rs`), as Sowel's `bindingUtils.ts`

| Type | Data it may bind | Orders it may bind |
| ---- | ---------------- | ------------------ |
| `energy_meter`, `main_energy_meter`, `energy_production_meter` | `energy`, `power` | none |
| `appliance` | `generic`, `energy` | none |
| `awning` | `shutter_position` | `position`, `state`, `target_position` |
| `door` | `shutter_position`, `generic` | `position`, `state`, `target_position` |
| `gate` | `generic`, `contact_door` | `R1`..`R4`, `command`, `gate_trigger` |
| `pool_pump` | `light_state`, `generic` | `state`, `on`, `R1`..`R4`, `power1`..`power4` |
| `pool_cover` | `shutter_position`, `position`, `generic` | `state`, `position`, `target_position`, `shutter_state`, `shutter_position`, `shutter1_state`, `shutter1_position`, `shutter2_state`, `shutter2_position` |

- Aliases: the global category aliases already present cover `shutter_move`, `pool_cover_move`,
  `pool_pump_toggle` (`state`), `set_shutter_position`, `pool_cover_position` (`position`),
  `gate_trigger` (`command`). New: on a `gate` the order categories `light_toggle` and
  `toggle_power` alias `command` (Sowel's `TYPE_CATEGORY_ALIASES`, spec 150: wins over the global
  `state`) and the keys `R1`..`R4` and `gate_trigger` alias `command` (`STANDARD_ALIASES`). A
  `pool_pump`'s `R1`..`R4` keep their key as alias (Sowel gives it none).
- `has_rules` lists the 20 types; the dashboard accepts them (D104's rule: a type with rules).
- Recognition (`propose.rs`) never proposes the nine: they are picked by hand. An on/off relay or
  plug is still proposed as `light_onoff`, a contact or motion sensor as `sensor`, a shutter as
  `shutter`.
- A second `main_energy_meter` is refused on create `409 A main energy meter already exists`, a
  second `energy_production_meter` `409 A production energy meter already exists`
  (`EquipmentManager.create`). **A `PUT` that changes an equipment's type to one of them is
  allowed even when one exists**, as Sowel's update (no check there). `energy_meter` and `appliance`
  have no limit.
- **API create from `deviceIds`** (`createWithAutoBindings`): for a `gate`, every order of the
  devices is bound under the alias `command` (an alias already taken falls back to the order's
  key, then is skipped); data keep the key as alias. Other types are unchanged (key as alias).
- Named deviations (`docs/sowel-subset.md`): the LoRa `RS*` rule, `inferBindingCategory`, the
  multi-action gate, the heater's pilot wire (D112) are not ported.

### R2: Gate and pool cover virtual bindings (core, `equipments/view.rs`, `status.rs`, `home/`)

- **JSON of a virtual binding**, pinned (Sowel's `buildGateStateBinding`, `buildCoverStateBinding`):
  `id` `virtual:gate_state:<equipmentId>` or `virtual:cover_state:<equipmentId>`, `equipmentId`,
  `deviceDataId` `""`, `alias` (`state` for a gate, `cover_state` for a cover), `deviceId` `""`,
  `deviceName` `""`, `key` (`gate_state`, `cover_state`), `type` `"enum"`, `category`
  (`gate_state`, `cover_state`), `value`, no `unit`, `lastUpdated` and `lastChanged` the read's
  time (ISO), `stale` `false`. It is the **first** of `dataBindings`.
  Solite's `ValueType` has no enum and `DataValue.device_id` is an `Id`: the virtual binding is
  serialised by its own struct (`VirtualValue`) with those two fields as strings, `ValueType`
  and the stored `DataBinding` are not changed. `docs/sowel-subset.md` names it: a data binding's
  `type` may be `enum` and its `deviceId` and `deviceDataId` empty for the virtual ones, the
  contract test's list of binding fields allows them for these two categories only; the
  categories `gate_state` and `cover_state` join the list of data categories the API serves.
- **Gate state** (`deriveGateState`): `closed` when the first boolean `contact_door` binding is
  `true`, `open` when `false`, else `unknown` (no contact, a null value, a non-boolean value).
  After an order on the alias `command` **that succeeded** (Sowel's `trackGatePending` runs after
  the dispatch), the state is `unknown` until the next update of any data binding of that gate.
  The pending marks live in the home, not saved, one per equipment (at most 64, written next to
  it), cleared by deleting the equipment, by a restart, and by an update of **any** data binding
  of the gate (as Sowel's propagation: it clears on every binding update, then emits).
  Events: on a successful `command` the engine emits `equipment.data.changed` (`alias` `state`,
  value `unknown`); after **every** update of a data binding of a gate (the raw event of the
  binding as today) it also emits `equipment.data.changed` with `alias` `state`, the derived value
  and no `previous`. A failed order changes nothing: no mark, no event, the state stays as it was.
  Logging: the pending mark set and cleared are `log::debug!` lines (Sowel's debug), no warning.
- **Outcome route**: the order runner finishes an order on the radio side, the mark lives in the
  home. `OrderQueue` gets a bounded list of finished gate orders (equipment ids of orders on the
  alias `command` that succeeded, at most `MAX_ORDERS`; past it the oldest is dropped, which only
  loses a `unknown` display), filled in `OrderRunner::step` where it calls `queue.report`, and
  read and emptied by the home at its next turn (`tick`), which sets the marks and sends the
  events. No lock is held across the two.
- **Pool cover** (`deriveCoverState`): `value` from the binding of category `shutter_position`:
  `CLOSED` at 5 or less, `OPEN` at 95 or more, `PARTIAL` between, `null` with no numeric
  position (Sowel's `Number(value)`: a numeric string counts, a boolean or an empty string is 0 so `CLOSED`, `NaN` is `null`).
- **Status**: the virtual binding counts as a binding for the status, as in Sowel where it is in
  the list `deriveEquipmentStatus` reads: a gate with only a relay and no contact, or a pool cover
  with no position, is not `offline` for lack of bindings; with no device behind it, it adds no
  device (so such an equipment is `online`). One rule in `status.rs` (`counts_virtual(kind)`), read by
  `view::details`, by `view::status_with` (the zone aggregation) and by `status_tracker`, so the
  API, the zone's `unavailable` and the `equipment.status.*` transitions agree.
  `view::details` also takes the home's pending marks to give the gate's value.
- The virtual binding reaches no device, no history, no zone count (its categories are in no
  aggregation) and is not counted in the 8 + 8 binding bounds; it is built on read, never stored
  or saved.

### R3: Doors in the zone (core, `zones/aggregate.rs`, `equipments/door.rs`)

- **Door state** (Sowel's `door-state.ts`): the word of the binding aliased `state` when it is a
  string among `OPEN`, `CLOSED`, `OPENING`, `CLOSING`, `FAULT` (trimmed, any case: open, closed,
  moving, moving, fault), else its position (a numeric binding of category `shutter_position` or
  aliased `position`: above 0 open, else closed), else `unknown`. A word Sowel does not know is
  ignored.
- A door not `offline` adds 1 to `doorsTotal` and 1 to `doorsOpen` unless its state is `closed` or
  `unknown` (open, moving, fault count open), rolled up into the parent zones. Its
  `shutter_position` never reaches the shutter counts (they read `shutter` only); its other
  bindings add to the room's figures as any equipment's. The `Sum` gains two counters.
- **Awning, pool cover, pool pump** add nothing to `shuttersTotal`, `shuttersOpen`, `lightsOn` or
  `lightsTotal`, and an offline one adds nothing to `unavailable` for `shutter_position` or
  `light_state`. Already true in `aggregate.rs`; the plan pins it.
- The zone orders `allAwningsRetract`, `allAwningsStop` and `allAwningsExtend` are already routed
  to `awning` equipments (`orders/zone.rs`); nothing changes there.

### R4: The interface (`ui/`)

- The equipment form offers the nine types (labels and icons in English and French, Sowel's;
  `SOLITE_EQUIPMENT_TYPES` has 20). `EQUIPMENT_TYPE_CATEGORIES`, the client's `bindingUtils.ts`
  mirror (R1 tables, alias maps, the door word alias `state`), `binding-candidates.ts`: `pool_pump`
  as `light_onoff` (one candidate per on/off channel); `awning`, `door`, `pool_cover` as `shutter`
  (category fallback only, as today); a `door` also binds a single-channel device's end-state word
  (`isDoorEndStateData`); `gate` one candidate per trigger-like order (on/off channel, `R1`..`R4`,
  `command`, `gate_trigger`) with the device's `contact_door` data (the relay's own state not
  bound), or a contact-only candidate; the meters and the appliance one "all" candidate (the
  key-driven rules then keep what R1 lists).
- **Energy meters and appliance, and how energy is shown.** A tile shows the live `power` (the
  `power` category binding, a number, in W or kW) and, when the reading is stale (the API's
  `stale` flag), "–" and its age as Sowel's tile does. **No surface reads or formats an `energy`
  value**: Sowel's tile shows the day's energy from `computedData` (not computed here) and the
  appliance panel's energy line divides a cumulative Wh by 1000. Spec 090 changes what `energy`
  holds (a Wh delta plus `energy_total`, spec 086 R1); with no code reading it, both meanings
  work, and the detail page's bindings list shows the value and unit as stored.
  `energy_production_meter` draws its figure in the success colour.
  The appliance shows its state when a string `state` binding exists, else on/off from its power
  (`applianceIsOn`: a boolean, or 1 W and up), and its power.
- **Awning**: Sowel's shutter row and tile with the awning vocabulary (`deployed`, `retracted`,
  `extend`, `retract`: OPEN retracts, CLOSE extends), `AwningWidgetIcon`/`AwningIcon`.
- **Door**: the shutter's control and tile with `GarageDoorIcon` and the pill of `door-pill.ts`
  (`doorOpen`, `doorClosed`, `doorMoving`, `doorFault`; the position pill with no word); the zone
  pill shows doors as `<open>/<total>`, Sowel's `ZoneAggregationPills`.
- **Gate**: Sowel's `GateControl` and tile without the confirmation: the pill (`open`, `closed`,
  `unknown`, from the virtual `gate_state` binding), one button that sends the `command` order with
  no value (open when closed, close when open, "operate" when unknown), shown only for a boolean
  `command` order and an enabled gate; `GateWidgetIcon`, `SlidingGateIcon`, `GarageDoorIcon` by the
  tile's chosen icon. A latched relay (ZBMINIR2) is set on by the press and stays on: it pulses
  only if the device itself is set to pulse (its own setting, not the box's).
- **Pool pump**: the on/off toggle with `PoolPumpIcon`, in the presentation descriptor
  (`resolvePoolPump` without the runtime line). **Pool cover**: Sowel's cover tile and row with
  `PoolCoverIcon`, the position or `open`/`closed`, three buttons (OPEN, STOP, CLOSE; STOP hidden
  when the order's enum has none).
- Every hard-coded type list takes the nine where Sowel's does: `EquipmentDetailPage`,
  `CompactEquipmentCard`, `row-state-icon.tsx`, `equipment-running.ts`, `useEquipmentState.ts`,
  `widget-zone.ts`, `widget-utils.ts`, `widget-icons.ts`, `mobile-click-action.ts`,
  `WidgetDetailSheet.tsx`, `MobileWidgetCard.tsx`, `resolveWidgetPresentation.tsx`,
  `AddWidgetModal.tsx`, `ZoneWidget.tsx`.
- `WidgetIcons.tsx` regains `AwningWidgetIcon`, `GateWidgetIcon`, `SlidingGateIcon`,
  `GarageDoorIcon`, `EnergyMeterIcon`, `PoolPumpIcon`, `PoolCoverIcon`; `AwningIcon.tsx` is ported;
  drawings copied unchanged. The file's header names the cuts that remain.
- **Interface budget** (`npm run check:bundle`, the 170 KB gzip first load). The last figure written
  in `docs/design-system.md` is 131.7 KB (after spec 078; spec 084's addition is not written
  there); step 1 measures today's size and writes it. Estimates: A about +2 KB (the meter tile,
  one icon, the appliance panel), B about +6 KB (four icons, the gate control, the awning zone
  tile, the door pill), D about +3 KB (two icons, the cover tile); the three about +11 KB, to
  about 143 KB. The gate control, the appliance panel and the pool cover's detail content go in
  `WidgetDetailSheet`'s lazy chunk and the detail page's existing split; each block's measured
  size is written in the design system. If the first load passes 150 KB after a block, the
  block's detail panels move to a lazy chunk before merging.

### R5: Contract

`docs/sowel-subset.md`: the table of types with behaviour gains the nine (the contract test,
`crates/core/tests/sowel_contract.rs`, reads it); the section on virtual bindings (R2); the
deviation rows (the LoRa gate rule, `inferBindingCategory`, the multi-action
gate); the snapshot is rewritten if Sowel's files changed. A new decision (D118) replaces D112's
"eleven types" and "`vmc`... and the other 20 types wait for a real device".

## Living spec delta

### docs/living-spec/README.md

- Changed (Equipments, line 777): "every one of Sowel's 31 types ... eleven have Sowel's binding
  rules" becomes **twenty**, the nine added to the list; "the other 20 have no rule and no zone
  count of their own (a `door` or a `display` adds nothing to `doorsTotal` or `displaysTotal`)"
  becomes "the other eleven (`vmc` and the ten that come from a network or a cloud) have no rule
  and no zone count (a `display` adds nothing to `displaysTotal`)".
- New (Equipments): the meters and the appliance bind `power`, `energy` (and `generic` for the
  appliance) and no order; a second main or production meter is 409 on create (not on update);
  the awning, door and pool cover bind a position and the shutter's orders; the gate binds its
  trigger as `command` and a contact, and its first data binding is a virtual `state`
  (`open`, `closed`, `unknown`; `unknown` after a successful press until any of its bindings
  updates); the pool cover has a virtual `cover_state` (`OPEN`, `CLOSED`, `PARTIAL`); the pool pump
  binds its relay; the API's create from `deviceIds` aliases a gate's orders `command`.
  Recognition never proposes the nine.
- Changed (Equipments, the zone sentences): a door not `offline` counts in `doorsTotal` (and in
  `doorsOpen` unless closed or unknown), rolled up into the parents; awnings, pool covers and pool
  pumps are in no shutter or light count.
- Changed (Zone aggregation, line 888): "lights on and in total; shutters; water valves" gains
  "doors (open and total)".
- Changed (Dashboard, line 871 and the families sentence): "the keys of types the box has no
  equipment for (`allAwnings*`, `allThermostatsPowerOn|Off`) are accepted and reach nothing" becomes
  "`allAwnings*` reach the awnings of the zone; `allThermostatsPowerOn|Off` ... " (read the
  sentence and rewrite it whole at step 0). The zone tile families stay four: Sowel's route
  refuses `awnings` (`VALID_FAMILIES`, `src/api/routes/dashboard.ts`), and so does Solite's.
- Changed (Shows the home in the browser, lines 1683 and 1847): "its equipments of the eleven types
  with rules" becomes twenty; "no binding rules (one of Sowel's 20 others)" becomes "one of
  Sowel's eleven others"; the Add window's zone tab is unchanged. New: the tiles and rows of
  the nine (meters show their power and never an energy; the gate's button and pill; the awning's
  words; the door's pills; the pool cover's position), the door pill of the zone.

### No longer true

- README.md:777-796 ("eleven have Sowel's binding rules", "the other 20", "a `door` ... adds nothing
  to `doorsTotal`", "the dashboard accepts the equipments of these eleven types"), :871 (the
  `allAwnings*` reach nothing sentence), :888 (the zone list without doors), :1683, :1847;
  README :1172 and :2728 checked (they count something else).
- docs/sowel-subset.md:14 and "Equipment types with behaviour" ("the other 20", "Recognition proposes
  the first eight; the last three are picked by hand") and the deviations table (a route's four
  families).
- docs/design-system.md :42 and :116-117 (the types the tiles and cards serve, the pills), and the
  port-table rows at :48, :57, :61, :63, :67 (the rows that list cuts of `EquipmentWidget`,
  `ZoneWidget`, `WidgetIcons`, `binding-candidates.ts` and `equipment-type-meta.tsx`, the
  dashboard row, and the budget line at :153 which gets this spec's figures);
  docs/architecture.md:41 (eleven types).
- D112 (decisions.md:2453-2463: "Eleven equipment types", "`vmc`, ... and the other 20 types wait for
  a real device"): superseded by D118.
- Headers: `rules.rs` ("eleven"), `status.rs`, `aggregate.rs` (doors "present with their empty
  value"), `view.rs` (no virtual binding), `equipment-type-meta.tsx`,
  `binding-candidates.ts` ("cut to the eight", "the door, VMC and solar rules" cut), `bindingUtils.ts`,
  `WidgetIcons.tsx` (cuts list), `EquipmentWidget.tsx`, `ZoneWidget.tsx:2` ("the awning, water and pool
  families"), `ShutterControl.tsx:2` ("the awning, the pool cover and the door cut"),
  `resolveWidgetPresentation.tsx:1-6` ("the pool pump cut"), `ZoneAggregationPills.tsx`.
- docs/roadmap.html: rows "Energy meters", "Awnings, doors and gates", "Pool" done, 091; the
  "Ventilation" row stays in Next and its tech cell says it waits for a two-channel relay definition;
  the inbox gets the staleness line (Out of scope); the decision log's "21 of Sowel's 31" becomes 20
  (the `vmc` is not in).

## Acceptance criteria

- [ ] A metering plug bound to an `energy_meter` gives `power` and `energy`; its tile shows the power
      only; a second `main_energy_meter` is refused 409 on create, allowed by `PUT`.
- [ ] An awning moves with retract, stop, extend; a door shows the shutter's buttons and its pills; a pool cover shows its three buttons and a
      `cover_state`.
- [ ] A gate on a relay and a contact shows `closed`, then `unknown` after a successful press, then the
      contact's state at the next update; a failed press leaves the state as it was; a gate with a
      relay only is `online`.
- [ ] A zone with two doors, one open, shows `1/2`; awnings and pool covers appear in no shutter count.
- [ ] A pool pump switches its relay; the nine are pinnable on the dashboard.
- [ ] The zone aggregation, the status tracker and the API give the same status for a gate.
- [ ] The contract test passes with the 20 rows; the tiles render the same with `energy` holding a
      cumulative kWh or a Wh delta; the first load stays under 170 KB gzip.

## Edge cases

- A meter with no `power` binding, or a boolean one: the tile shows "–"; `energy` only: the same.
- `main_energy_meter` deleted, then another created: allowed.
- A gate whose contact is `null`: `unknown`. Two contacts: the first boolean decides. A successful
  press on a gate with no data binding: `unknown` stays until a binding updates.
- A gate command on a boolean relay order: the empty value means on (`state_command`).
- A gate order that is not boolean (an enum): no button; a request still gets `400 Invalid value`.
- Sowel's `deriveGateState`: a `contact_door` value `"unknown"` string is not a boolean: skipped.
- A press whose order fails (device unreachable, 400): no mark, no event.
- The finished-orders list full (more than `MAX_ORDERS` between two turns): the oldest dropped.
- An awning or pool cover with no `position` binding: the tile shows "–", buttons still work; with
  no `state` order, no buttons.
- A door with a word Sowel does not know: ignored, the position decides, else `unknown`.
- A cover position outside 0..100: `CLOSED`/`OPEN` outside the 5..95 band.
- The 64-equipment and 8 + 8 binding bounds hold; virtual bindings are built on read.

## Sowel contract

Each requirement names its file. A subset; named deviations: the order of the derived gate events among the raw ones, a recipe's view of the virtual state, the gate detail button's wording, the LoRa `RS*` gate rule, the gate's confirmation, `invertDirection` and
multi-action buttons, `inferBindingCategory`, the energy computed data, the appliance's derived state
and cycle fields, the pool pump's runtime, `powerTotal`, the electrical staleness windows. The
virtual bindings' empty `deviceId`/`deviceDataId` and `type` `enum` are Sowel's own and named in the
subset doc. Nothing is asked of Sowel's side; the `awnings` zone tile waits for the Sowel issue (its route refuses the family; the roadmap inbox line stays).

## Decided in autonomy

- One spec and one pull request in the order A, B, D; ventilation (VMC), with its ordered sending
  and `computedData`, and the metering staleness are out (to the roadmap and its inbox).
- **Energy shown by the power only**: no surface reads `energy`, so this spec does not depend on
  spec 090 or on today's cumulative value; the tile's primary value is the live power instead of
  Sowel's day energy.
- **The awnings zone tile is not ported** (changed before the build of block A): Sowel's own route
  refuses the `awnings` family (`VALID_FAMILIES`, `src/api/routes/dashboard.ts`), so mirroring Sowel
  keeps `tests/dashboard.rs:179` at 400 and no deviation is made. The tile waits for the Sowel
  issue; the roadmap inbox's line stays. The zone orders `allAwnings*` stay as they are.
- A `PUT` to `main_energy_meter` is allowed, as Sowel's.
- The gate's pending mark follows Sowel exactly (set after a successful order, cleared by any
  binding update, a derived `state` event after every update); the runner-to-home route is a
  bounded list read at the home's next turn.
- The virtual bindings have their own serialised struct; `ValueType` is not given an `enum`.
- Doors counted in the zone now (a small exact port of spec 190's rule): the fields exist and the
  pill is Sowel's. The door's end-state word is ported though no Solite device produces one yet.
- No appliance job fields, no gate multi-action buttons, no warning logs (the gate's lines are debug).

## How the user checks it

Mac, host with a scenario, interface in the Hybrid and the Dark themes, a screenshot of each:

1. `scenarios/plug.json` (a metering plug): an `energy_meter`, then a `main_energy_meter` (a second
   one refused), a `pool_pump` and an `appliance` on plugs; the meters' tiles show the power; the
   appliance is bound to `energy` only (as Sowel's: its relevant data has no `power`), so its tile
   reads "Off" with no watts until `power` is bound by hand on its detail page, which then lists
   `power` and `energy` as stored.
2. A new scenario `scenarios/annex-types.json`: two relays, a contact sensor, a shutter, a plug. A
   `gate` on relay + contact (the contact's report closes it, a press shows `unknown`, the next
   report gives its state), an `awning`, a `door` and a `pool_cover` on the shutter (buttons, pills,
   `cover_state`), the zone page with `1/2` doors and no awning in the shutter pill.
3. `npm run check:bundle` and the sizes written in the design system.
4. Box (only with the user's explicit yes to flash): the box's own relay bound once as a `gate` and
   as a `pool_pump`, the definition read back, nothing sent to the relay (it drives something real).
