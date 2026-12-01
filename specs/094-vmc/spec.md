# Spec 094: Ventilation (`vmc`), two speeds with a safe change of speed

## Context

Roadmap row "Ventilation" (milestone I2). Spec 091 cut the `vmc` type from its nine because it
needs three things the box does not have: an order whose steps go **one after the other** (the
order runner sends an order's commands in parallel), a relay pair bound as `low` and `high`, and a
computed speed. This spec adds them. A two-speed VMC (mechanical ventilation) is wired so that the
phase reaches either the low-speed or the high-speed winding of the motor, never both: switching
both on at once can damage it. Sowel's spec 153 makes that rule live **in the equipment**, so every
caller (the interface, a mode, the API) gets it. Solite mirrors Sowel's spec 153, as it was merged
(Sowel's origin/main `cb595679`).

A VMC is one equipment with a speed, **off, V1 or V2**, driven by one or two on/off relays: `low`
(required) and `high` (optional). One relay is a plain on/off ventilation; two relays are the two
speeds. The spec 093 (two-output relays, in progress in parallel) makes a Sonoff MINI DUO appear
as one device with two On/Off outputs named `state_l1` and `state_l2`; until it is merged, a VMC
binds **two plain relays** (two devices). Nothing in this spec depends on spec 093's code: the
rules below name its keys and work for both.

Sowel's sources (origin/main of `../sowel`; `src/shared/types.ts` wins over the docs):
`specs/153-vmc-equipment/{spec,architecture,plan}.md`, `src/equipments/vmc-controller.ts`
(`normalizeVmcSpeed`, `planSpeedTransition`, `deriveVmcSpeed`, `VmcSpeedTracker`),
`src/equipments/equipment-manager.ts` (`createWithAutoBindings`' `vmcAlias`, `runOrder` and
`executeVmcSpeed`), `src/shared/binding-candidates.ts` (`case "vmc"`), `src/shared/constants.ts`
(`defaultEnergyClassFor`, the family), and the interface: `ui/src/components/equipments/{VmcControl.tsx,
vmcSpeed.ts,bindingUtils.ts,equipment-running.ts,EquipmentCard.tsx}`, `dashboard/{EquipmentWidget.tsx
(VmcEquipmentWidget),MobileWidgetCard.tsx,WidgetDetailSheet.tsx,widget-utils.ts}`,
`home/CompactEquipmentCard.tsx`, `pages/EquipmentDetailPage.tsx`.

## Goals

1. `vmc` gets Sowel's binding rule (`low` required, `high` optional) and its interface: a three-state
   control (Off, V1, V2; Off and On with one relay), a dashboard tile, the compact card, the
   detail page.
2. A logical order `speed` (`off`, `v1`, `v2`) turns into relay commands **one at a time**, the
   relay to switch off always before the relay to switch on (break before make), and is done only
   when every step succeeded.
3. The order engine can send an order's commands in sequence (an optional list of steps on the
   request).

## Out of scope

- **`computedData` served by the API.** Sowel's tracker adds a `speed` entry to the equipment's
  `computedData` on read. Solite does not serve `computedData` at all; the interface reads the
  live `low` and `high` state bindings first (Sowel's `vmcSpeedOf` does too) and its store already
  turns a `speed` event into computed data (`ui/src/store/useEquipments.ts:178`). Named deviation.
- **The warning when both relays are observed on.** Sowel logs a `warn` in the tracker when it reads
  both on. The box has no tracker; the interface shows V2, as Sowel does. A roadmap inbox line:
  "log a warning when a VMC's two relays are both on".
- Sowel's `ventilation` zone-tile family and `defaultEnergy*` defaults (no zone tile family beyond
  the four; no energy profile in the box).
- Variable speed, a third speed, the `vmc-humidity` recipe, a recipe slot on `vmc`, the zone
  aggregation of ventilation.
- Waiting for the relay's state before the next step, and a pause between the break and the make
  (Sowel does neither: a step is done when its device acknowledged the command).

## Requirements

### R1: Binding rule (core, `equipments/rules.rs`; interface, `lib/binding-candidates.ts`, `bindingUtils.ts`)

- `has_rules` lists 21 types. **`relevant_data` and `relevant_order` have no entry for `vmc`**
  (Sowel's `RELEVANT_DATA` and `RELEVANT_ORDERS` have none: the type is candidate-based, as
  `CANDIDATE_BASED_TYPES` says); the core's create from `deviceIds` and the interface's candidates
  carry the rule. The dashboard accepts a `vmc` (D104's rule: a type with rules, and
  `DASHBOARD_EQUIPMENT_TYPES` in `ui/src/components/dashboard/widget-zone.ts`, 21 types). Recognition
  (`propose.rs`) never proposes a `vmc`: it is picked by hand, an on/off relay stays proposed as
  `light_onoff`.
- **Candidate** (Sowel's `case "vmc"`): the device's on/off orders (an order of type boolean with
  category `light_toggle` or `toggle_power`, or an ON/OFF enum: `isOnOffOrder`) sorted by key
  (case-insensitively, as Sowel's `localeCompare`), the first two become **one** candidate (id
  `vmc`, label "Ventilation") whose `orderKeys` are those keys and whose `dataKeys` are the data of
  the same key. A device with no on/off order gives none. Unlike `switch` (one candidate per
  channel), all channels of a device go to one VMC.
- **Roles, exactly as Sowel's.** Per device: the first order key (sorted) is aliased `low`, the
  second `high`; the data of the same key take the same alias. A third on/off order keeps its key.
  Consequence, as in Sowel: **two separate plain relays** give `low` and then, the alias being
  taken, `low_2` in the interface's plan (the core's create falls back to the key, then skips);
  the user renames the second by hand to `high` on the bindings page (remove it, add it under
  `high`). A **two-output relay** (spec 093's Sonoff MINI DUO, keys `state_l1`, `state_l2`, the
  user's own VMC hardware) gives `low` and `high` at once. The same rule in the core's create from
  `deviceIds` (`equipment_ops.rs`, Sowel's `vmcAlias`) and the interface's plan
  (`computeBindingPlan`).
- Auto-suggestion (Sowel FR1): a two-output relay is suggested as `low` and `high` once spec 093
  gives a device both outputs; until then a VMC is built from two plain relays with the manual
  rename above. A `light_onoff` or `switch` candidate list is unchanged.

### R2: The `speed` order (core, `orders/`)

`POST /equipments/:id/orders/speed {"value": ...}`, a recipe's or a mode's order on the alias
`speed` and every caller of `prepare` go through one place. `speed` is **logical**: it has no
device binding; it is resolved into the commands of the `low` and `high` order bindings.

- **Value** (Sowel's `normalizeVmcSpeed`): `false` or `0` is `off`; `true` or `1` is `v1`; `2` is
  `v2`; a text, trimmed and in any case: `off`, `0` is off; `v1`, `on`, `1`, `low` is v1; `v2`, `2`,
  `high` is v2; anything else, and no value, is `400 Invalid VMC speed: <value> (expected off, v1
  or v2)`.
- **The steps** (Sowel's `planSpeedTransition`), in this order, whatever the present state:

  | Target | Two relays (`high` bound) | One relay (only `low`) |
  | ------ | ------------------------- | ---------------------- |
  | `off`  | `high` off, `low` off     | `low` off              |
  | `v1`   | `high` off, `low` on      | `low` on               |
  | `v2`   | `low` off, `high` on      | `400 This VMC has no high-speed relay: V2 is unavailable` |

  The break (off) step is always before the make (on) step, so **no step leaves both relays
  commanded on**. A `v1` or `v2` request is not skipped when the relay already is in the state:
  the steps are the same every time, as Sowel's (the state is never read to decide).
- **What a step is.** A **step** is a relay role switched to a value (`high` off, `low` on...); it
  is made of the order of **each binding** under that role, one command per binding, sent in the
  bindings' order. A binding whose device is gone is skipped, as any order (Sowel skips a missing
  device); **a role whose devices are all gone is a step with no command, done at once and
  silent, as in Sowel**: a `v1` can then be answered done with `low` not switched. A role with no
  binding at all is `404 Order alias not found: low` (or `high`) **before anything is sent**
  (Sowel finds it at the step, after the break step already left; resolving all steps first is a
  safe refinement). A relay order that does not take a boolean is `400 Invalid value for low`,
  also before anything is sent. A disabled equipment is `400 Equipment is disabled`, an unknown
  one `404 Equipment not found`, as every order.
- **Sending: one at a time.** `OrderRequest` gets `ordered: Option<OrderedSteps>` (`None` for
  every existing request: as today). `OrderedSteps` lists the steps in order (role alias, value,
  number of commands); the request's commands are the steps' commands, flattened. They are sent
  **one after the other**: the next goes out only when the previous was acknowledged. The order is
  **done only when every command succeeded**, and **stops at the first failure**: the commands after
  it are never sent, and the answer is that failure's reason (`device did not answer`, `device
  refused the command`, ...). A command not sent because the 12 s deadline passed or because
  nobody waits any more counts as a failure. An ordered request with no command (all devices
  gone) is done, as an unordered one. The unordered rule (done when at least one device took it;
  devices sent in parallel) is not changed. A make step is never sent unless the break step before
  it succeeded.
- **Deviation from Sowel, for safety (D120).** Sowel's step is done when **at least one** device
  of its binding was dispatched, and the sequence goes on; here **every** binding of a role must
  succeed before the sequence goes on. With a role bound to two devices, Sowel could switch `low`
  on while one of the two `high` relays failed to switch off and may still be on; here the make
  never goes out in that case. A one-device role behaves as Sowel's.
- **Events, as Sowel's** (`equipment-manager.ts` `runOrder` with `partOf`, `executeVmcSpeed` and its
  `summarizeDone`; `src/shared/types.ts` ~1943-1960). `EngineEvent::EquipmentOrderExecuted` gains
  the optional `partOf` and `composite: true` (JSON fields omitted when absent), as Sowel's
  `equipment.order.executed`.
  - Each step that succeeded: `equipment.order.executed`, `orderAlias` the role (`low`, `high`),
    `value` `true`/`false`, `partOf: "speed"`, the order's `source`.
  - A step that failed: its own `equipment.order.failed` (the role's alias, the value, the reason,
    no `partOf`: Sowel's failed event has none). The steps already done are then summed up, one
    `equipment.order.executed` each with `composite: true` (the role's alias and value). **No
    `equipment.order.failed` on `speed`** and no event for the steps not sent.
  - Success: after the steps' events, one summary `equipment.order.executed`, `orderAlias` `speed`,
    `value` the normalised speed (`"v1"`), `composite: true`, the `source`; then
    `equipment.data.changed` with `alias` `speed`, `value` the speed, no `previous` (Sowel's
    optimistic reflection; the interface's store turns it into computed data). A failure emits no
    data event.
  - An order dropped before it started (the 12 s passed in the queue, or its waiter gone) is
    reported as today, `equipment.order.failed` on its alias (`speed`), as any dropped order.
  The runner emits all of them through the queue's live handle, as it reports outcomes today;
  nothing is held in the home. The events of a step are emitted when its last command is answered.
- **Callers.** Only what goes through `prepare` can send `speed`: the API and a mode's impact
  (`home/impact_ops.rs:316`); a zone order does too but has no `speed` key. **A recipe never
  reaches `prepare`**: it orders by binding id (`recipes/native.rs:155-188`) and so drives `low`
  and `high` directly, **unprotected, as in Sowel**: nothing stops a recipe, a mode's impact on
  `low`/`high` or an API client that sends `low` on and `high` on from energising both relays (the
  interlock is in `speed` only). Orders of the API, a mode and a recipe all count one order against
  their bound (`MAX_ORDERS`, `MAX_UNATTENDED`): the speed order is one request, not one per step.
- **Two orders at once.** The queue runs one request at a time and the runner sends nothing of the
  next before the last answer of the current one, so two speed orders never interleave their
  steps. An order of the API overtakes the orders of the core that wait (`OrderQueue::take`): a
  `speed` from the API after a mode's `low` on, both waiting, runs first.
- The four places that build an `OrderRequest` take `ordered: None` (`recipes/native.rs:178`,
  `orders/resolve.rs:257`, `tests/orders.rs`, `tests/memory_worst_case.rs`); only `prepare`'s
  speed branch builds an ordered one. The doc of `OrderResult` (`orders/queue.rs:62`, "done when at
  least one device took it") says "unless the request is ordered".

### R3: The interface (`ui/`)

- **Port, unchanged**: `VmcControl.tsx` and `vmcSpeed.ts` (Sowel's), `Fan` from the icon library
  already loaded. `vmcSpeedOf`, as Sowel's: **when a `low` or a `high` data binding exists**, the speed is read from
  it (high on is V2, even with low on: **both relays observed on read V2**; low on is V1; else
  off, **a binding with a null value reads off**); **only when neither binding exists** the
  computed `speed` (the store's, from the event), else unknown (no pill lit).
- **VmcControl**: Off, V1, V2 (Off, On when no `high` order binding); a click sends one `speed`
  order; the clicked pill stays lit until the observed speed equals it or 6 s pass (V1 to V2 goes
  through Off for a moment: the transient Off is hidden); a spinner and disabled buttons while the
  order is out. Compact (small separate buttons) on the tiles and the card, segmented on the detail
  page.
- **Tile** (`VmcEquipmentWidget`): the `Fan` icon (primary colour when running), a pill with the
  speed word (`V2`, `V1`, `Off`), the compact control under it when the equipment is enabled;
  `MobileWidgetCard` shows the speed word and a tap opens the detail sheet (`needsDetailSheet`
  lists `vmc`); `WidgetDetailSheet` holds the control; `CompactEquipmentCard` and the equipment
  page and detail page show it (`isVmc` branch); `equipment-running.ts`: running when V1 or V2;
  `widget-icons.ts`: `vmc` is `Fan`; `widget-zone.ts`: `DASHBOARD_EQUIPMENT_TYPES` (21, header
  and comment too); `equipment-type-meta.tsx`: the `Fan` icon and the label key
  `equipments.type.vmc`; the equipment form's type list gets `vmc` (21 types).
- **Texts**: Sowel's `equipments.type.vmc` ("Ventilation (VMC)" / "Ventilation (VMC)"),
  `equipments.vmc.speed|on|off|v1|v2` in `en` and `fr` (`ui/src/i18n/messages.ts`); the parity
  test stays green.
- The test that used `vmc` as the example of "a type with no tile" moves to `display`.
- **Interface budget** (`npm run check:bundle`, 170 KB gzip first load): step 1 measures today's
  size; the control is about 2 KB raw (about +1 KB gzip, no new icon), written in
  `docs/design-system.md` with the measure. The control goes in the tile's chunk; if the first
  load passes 150 KB it moves to the detail sheet's lazy chunk before merging.

### R4: Contract

`docs/sowel-subset.md`: the table of types with behaviour gains `vmc`, its "other" counts change;
the **orders** section states the logical `speed` order (an alias with no binding; Sowel's
`speed`), the order events (`partOf`, `composite`), and the named deviations: no `computedData`,
no warning log, `speed` resolved before any step is sent, **every binding of a role must succeed
(Sowel: at least one)**. A decision **D120** replaces D118's "ventilation waits" and D112's
mention of the `vmc` waiting, and records the safety reason of the stricter step rule.

## Living spec delta

### docs/living-spec/README.md

- Changed (Organises the home, "Equipments", line 827): "twenty have Sowel's binding rules
  (`light_onoff`, ..., `pool_cover`)" becomes **twenty-one**, `vmc` added at the end of the list;
  "the other eleven (`vmc` and the ten that come from a network or a cloud) have no rule and no zone
  count (a `display` adds nothing to `displaysTotal`)" becomes "the other ten (the ones that come
  from a network or a cloud) have no rule and no zone count (a `display` adds nothing to
  `displaysTotal`)".
- New (same paragraph): "A `vmc` is a ventilation with two relays bound as `low` (required) and
  `high` (optional): its speed is off, V1 (low on) or V2 (high on); with one relay it is on or
  off. Created from devices, the first two on/off orders of a device are `low` and `high` (a
  two-output relay gives both; two separate relays give `low` and `low_2`, the second renamed
  `high` by hand). Recognition never proposes it."
- Changed (line 876): "The dashboard accepts the equipments of these twenty types" becomes
  "twenty-one".
- New (Orders, line 924 onward): "`POST .../orders/speed` on a `vmc` (`off`, `v1`, `v2`, or
  `true`/`false`, `0`/`1`/`2`, `on`, `low`, `high`) is not bound to a device: it switches the
  relays **one at a time**, the one to switch off before the one to switch on (so the two relays are
  never commanded on together), and answers success only when every step was acknowledged; the
  first failure stops it, the later steps are not sent, and the answer is that failure's reason; a
  role bound to two devices needs both to succeed. The 12 s of the order are shared by the steps:
  a slow step can leave the break done and the make not sent, the ventilation off. `v2`
  without a `high` relay is 400 `This VMC has no high-speed relay: V2 is unavailable`, a value
  that is no speed 400 `Invalid VMC speed: ... (expected off, v1 or v2)`, a missing `low` or `high`
  binding 404 `Order alias not found: low`, all before anything is sent. Each step
  gives `equipment.order.executed` (`partOf` `speed`), a failed one `equipment.order.failed`;
  at the end a summary `equipment.order.executed` on `speed` (`composite`), then
  `equipment.data.changed` on `speed` with the new speed. An order on `low` or `high` themselves
  is an ordinary one: a recipe (which orders by binding), a mode or a request that sends both on
  switches both on, as in Sowel."
- Changed (line 876-878): "`POST /api/v1/equipments {name, type, zoneId, deviceIds}` binds every
  data and order of the given devices under their key as alias" gains ", except a gate's first
  order (`command`) and a `vmc`'s first two on/off orders of a device (`low`, `high`)" (the sentence
  was already false for the gate).
- Changed (Shows the home in the browser, line 1769): "equipments of the twenty types with rules"
  becomes twenty-one; (line 1941): "no binding rules (one of Sowel's eleven others)" becomes "(one
  of Sowel's ten others)".
- New (Shows the home in the browser): "A ventilation's tile shows a fan, its speed (Off, V1, V2)
  and one button per speed (Off and On with one relay); the clicked speed stays lit until the
  relays report it. Both relays reported on read V2."

### No longer true

Found by `grep -rn -i "twenty\|eleven\|vmc\|ventilation\|other 20\|other eleven\|other twelve\|waits\|two-channel"`
over `docs/`, `README.md`, `CLAUDE.md`, `.claude/`, `crates/*/src` headers and `ui/src` headers:

- docs/living-spec/README.md:827-832, :876-878, :1769, :1941 (above); README.md (root): "none found
  naming the types' count" (checked at the build; the grep is repeated and any hit is rewritten).
- docs/sowel-subset.md:224 ("the other eleven are accepted, stored and served, without rules.
  Recognition proposes the first eight; the other twelve are picked by hand (D112, D118)") becomes
  "the other ten ... the other thirteen are picked by hand (D112, D118, D120)"; the table of types
  gains the row `vmc`; line 14 ("Every one of Sowel's 31 equipment types is accepted") is true
  and stays; the Orders section gains the `speed` order; the deviations table gains its rows.
- docs/design-system.md: :57 and :67 and :117 ("the twenty types with rules", "the twenty types the
  box serves") become twenty-one, the row for `binding-candidates.ts` loses "the VMC ... rules cut",
  the rows of `EquipmentWidget`, `MobileWidgetCard`, `WidgetDetailSheet`, `CompactEquipmentCard`,
  `EquipmentDetailPage`, `equipment-type-meta` gain the VMC branch, a row for `VmcControl.tsx` and
  `vmcSpeed.ts` (ported unchanged); the budget line gets this spec's measure.
- docs/architecture.md:41 ("Sowel's binding rules for twenty types") becomes twenty-one; the orders
  line says an order's commands are sent in parallel or, for a flagged request, in sequence.
- docs/decisions.md: D112 (:2462 "`vmc` ... wait for a real device") is already superseded by
  D118; D118's "`vmc`, waiting for a two-channel relay definition and the ordered sending of its
  steps" is superseded by D120 (a note at its end, not a rewrite: decisions keep their date).
- docs/roadmap.html:156 (the done row "More equipment types", spec 084, lists "ventilation" in its
  description and `vmc` in its tech cell, but spec 084 did not build the VMC): both words removed
  from that row, the VMC belongs to the row below; the row "Ventilation" done, 094 (its tech cell: "Sowel's `vmc` (spec 153): two
  speeds, break before make, `speed` order"); the line 227 (I2: "`vmc`, then the others (23 types
  accepted...)") and the decision-log lines 256-257 that say `vmc` is left: updated; the inbox gets
  "log a warning when a VMC's two relays are both on" and "a `ventilation` zone tile when Sowel's
  dashboard route accepts it".
- Code headers and docs: `ui/src/components/dashboard/widget-zone.ts` ("the twenty the box serves"),
  `orders/queue.rs:62` (`OrderResult`: "done when at least one device took it"), `rules.rs` ("twenty", "the other eleven"), `binding-candidates.ts` ("the VMC and
  solar rules" cut: the VMC is now in), `bindingUtils.ts`, `equipment-type-meta.tsx`,
  `EquipmentWidget.tsx`, `WidgetIcons`/`widget-icons.ts`, `orders/runner.rs` (the first lines say
  the devices of an order are sent in parallel: "unless the request is ordered") and
  `orders/mod.rs` (`OrderRequest`).

## Acceptance criteria

- [ ] A VMC of two plain relays shows Off, V1, V2; V1 switches `low` on and `high` off, V2 `low` off
      and `high` on; V1 to V2 never has both commanded on at any instant.
- [ ] A VMC of one relay shows Off and On; `v2` is refused 400.
- [ ] If the first step fails, the second is not sent and the answer is 502 with the reason; if the
      second fails, the answer is 502 too (not success).
- [ ] After a successful `speed` order the interface shows the speed at once (also for relays with no
      state report) and keeps it after the relays report.
- [ ] Both relays reported on show V2 and nothing is commanded.
- [ ] Every existing order test passes with `ordered: None` and no other change.
- [ ] The tile, the compact card, the mobile card and sheet and the detail page show the control; the
      first load stays under 170 KB gzip.
- [ ] The contract test passes with 21 rows; `vmc` is pinnable on the dashboard.

## Edge cases

- `speed` while the relay is offline or silent: the step fails after the order's retry, the
  sequence stops, 502 `device did not answer`.
- The deadline (12 s for the whole order, shared by the steps) reached between two steps: the rest
  is not sent and the answer is `device did not answer`; a make step is never sent unless its
  break succeeded, but a break done and a make not sent leaves the VMC off.
- A client that closes its connection is not detected: the HTTP handler keeps the wait
  (`api/orders.rs:63`) until the order ends, so the order carries on to its end. The runner's
  "waiter gone" rule applies only when the wait is dropped (tested at the runner).
- A make role whose devices are all gone: the order is answered done, the relay not switched
  (Sowel's).
- Two `speed` orders in a row for the same VMC: the queue runs one order at a time, so the second
  starts after the first is over.
- A relay role bound to two devices: two steps, in order; a gone device is skipped.
- A `vmc` with 8 order bindings (the bound): at most 8 commands in one ordered request.
- A VMC with a `high` binding but no `low`: 404 before any step, nothing sent.
- A request with value `"V2 "` (spaces, case): v2. `null`, `3`, `"fast"`: 400.
- A disabled VMC: 400 `Equipment is disabled`.
- A `vmc` with no `low` or `high` data binding: the control lights the last commanded speed from
  the event; after a page reload no pill is lit until the next order. With such a binding whose
  value is null the speed reads Off.
- Relays reported both on (external): V2 shown, no order sent by the box.

## Sowel contract

Mirrors Sowel's spec 153: `EquipmentType` `vmc` (`src/shared/types.ts`), the order alias `speed`
(logical), the aliases `low` and `high` of order and data bindings, the events
`equipment.order.executed|failed` and `equipment.data.changed`. Named deviations (D120,
`docs/sowel-subset.md`): no `computedData` on the equipment; **a role's step needs every one of
its bindings to succeed (Sowel: at least one dispatched), so that a failed switch-off of one
relay of a role bound to two devices never lets the other speed's relay go on**; `speed` resolved
before any step is sent (a missing role is 404 with nothing sent); no warning log when both relays
are on; no `ventilation` family; the events of a step are emitted when its last command is
answered. Mirrored: the per-device `low`/`high` roles, the events with `partOf` and `composite`,
the stopped sequence, the all-devices-gone role done and silent, no pause between break and make.
Nothing is asked of Sowel's side.

## Decided in autonomy

- **Ordered sending is an option on the request**, not a new queue or a new runner:
  `ordered: Option<OrderedSteps>` on `OrderRequest`, `None` in the four builders. The unordered rule (parallel, done when
  one device took it) is untouched; an ordered request is sequential and done only when every step
  succeeded, with the first failure ending it. Why: Spec 091's review: the runner sends commands in
  parallel and `Active::result()` says done if any device took it, which would break the safety rule.
- **A step is a role; its commands are its bindings', every one must succeed** (named deviation,
  safety: see R2 and D120).
- **`speed` is resolved whole before sending** (a missing role is 404 with nothing sent).
- **The roles mirror Sowel exactly** (the coordinator's decision): two separate relays give `low` and
  `low_2`, renamed by hand; a two-output relay (spec 093's MINI DUO, the user's own hardware)
  gives `low`/`high`; keys sorted case-insensitively.
- **No pause between break and make**, as Sowel.
- **The events mirror Sowel's** (steps with `partOf`, composite summaries, no `failed` on `speed`).
- **No `relevant_data`/`relevant_order` entries for `vmc`**, as Sowel (candidate-based).
- **computedData and the both-on warning are cut** (above), and the events are emitted by the
  runner through the live handle (nothing held in the home, no new list).
- **Break before make is on commands acknowledged**, not on the relay's reported state (Sowel's).
- The `ventilation` zone family and energy defaults are not ported.

## How the user checks it

Mac, host with a scenario, interface in the Hybrid and the Dark themes, a screenshot of each:

1. A new scenario `scenarios/vmc.json`: two relays (`relay1`, `relay2`) that join and report their
   state `off` (`light_state`), as `scenarios/annex-types.json` does for its two relays.
2. `cargo run -p solite-host -- --sim scenarios/vmc.json --serve --speed 10`; in the interface,
   create an equipment "Ventilation" of type "Ventilation (VMC)" from the two relays: its bindings
   page shows `low` and `low_2` (as Sowel); rename the second to `high` (remove it, add it under
   `high`; the same for its state data). The tile shows the fan, "Off" and the three
   buttons. Click V1, then V2, then Off: the pill follows; the host's log shows the relays' commands
   one after the other (break first). Screenshots: the tile and the detail page, Hybrid and Dark.
3. A one-relay VMC (only `relay1`): the tile shows Off and On.
4. The failure cases are shown by the tests (a silent relay of the simulator, in `cargo test`: the
   second step is not sent, the answer is 502); they need no demo.
5. `npm run check:bundle` and the size written in the design system.
6. With spec 093 merged: a MINI DUO's two outputs bound as `low` and `high` in one step, with no
   rename. Box: not
   needed (the relays and the order engine are the same code as the box's other orders); no flash.
