# Plan: Spec 094

## Steps

- [x] 0. Measure the interface's first load (`npm run check:bundle`) and note it.
- [x] 1. Living spec updated (spec.md's delta), `docs/sowel-subset.md`, D120 in `docs/decisions.md`.
- [x] 2. Code, in the order of the feature skill:
  1. types of the core: `OrderRequest.ordered` (`None` in the four builders); not applicable
     for the equipment type (`Vmc` exists);
  2. logic in `crates/core`: `orders/vmc.rs` (normalise, plan, resolve), the runner's ordered
     sending and result, `speed_reached`, `prepare`'s speed branch, `rules.rs`, `equipment_ops.rs`'s
     roles;
  3. adapters: not applicable (no new radio call; the simulator is unchanged; `scenarios/vmc.json`);
  4. API or WebSocket: no new route (`POST .../orders/speed` is the existing one); the events are
     Sowel's;
  5. interface: the port, the candidate rule and roles, the tile, the cards, the detail page,
     the form, the texts; screenshots (Hybrid, Dark).
- [x] 3. Tests (one per row below), then break the code on purpose once for the safety ones (make
  before break; "done if any") and restore.
- [x] 4. Docs: the corrections of spec.md's "No longer true", the roadmap row (done, 094), the
  inbox lines, the budget in `docs/design-system.md`.
- [ ] 5. `sh scripts/validate.sh --pre-merge` green; review by `code-reviewer` (Opus).

## Test plan

Rust tests are in `crates/core/tests/` (`orders.rs` for the runner and `prepare`, with the
simulated radio and the ready-made rig of the file), unit tests of the pure plan in
`orders/vmc.rs`. UI tests are Vitest beside the component.

| # | Module | Scenario | Expected |
| - | ------ | -------- | -------- |
| 1 | `vmc::plan` | Every pair of present and target speed with two relays (off, V1, V2 each, 9 pairs): apply the steps to a model of the two relays starting from the present state | After every step not both on; at the end the relays match the target; the break step precedes the make step |
| 2 | `vmc::plan` | The same 9 pairs starting from both on (an external fault) | After the first step at most one is on and the end matches the target (`v2`: `low` off then `high` on) |
| 3 | `vmc::plan` | One relay (no `high`): off and v1, from on and from off | `low` off / `low` on; v2 refused with `This VMC has no high-speed relay: V2 is unavailable` |
| 4 | `vmc::normalize_speed` | `false`, `0`, `true`, `1`, `2`, `"OFF"`, `" v1 "`, `"on"`, `"low"`, `"high"`, `"2"` | off, off, v1, v1, v2, off, v1, v1, v1, v2, v2 |
| 5 | `vmc::normalize_speed` | `null`, no value, `3`, `"fast"`, `{}` | 400 `Invalid VMC speed: ... (expected off, v1 or v2)` |
| 6 | `prepare` (speed) | A VMC with two bound relays, `v2` | One ordered request, alias `speed`, value `"v2"`, two commands: `low` off then `high` on |
| 7 | `prepare` (speed) | Two relays, `off`; then `v1` | `high` off then `low` off; `high` off then `low` on |
| 8 | `prepare` (speed) | A role bound to two devices (two order bindings under `low`) | Steps: the other role's break first, then the `low` step holding two commands in the bindings' order |
| 9 | `prepare` (speed) | A binding whose device was removed; a make role whose devices are all gone | The removed one's command is skipped, the others kept; the all-gone role is a step with no command (no event), the order is answered done (Sowel's, named) |
| 10 | `prepare` (speed) | `v2` with no `high` binding | 400 `This VMC has no high-speed relay: V2 is unavailable`, nothing queued |
| 11 | `prepare` (speed) | No `low` binding (only `high`) | 404 `Order alias not found: low`, nothing queued (not even the break step) |
| 12 | `prepare` (speed) | A bound relay order that is not boolean | 400 `Invalid value for low`, nothing queued |
| 13 | `prepare` (speed) | Disabled equipment; unknown equipment | 400 `Equipment is disabled`; 404 `Equipment not found` |
| 14 | `prepare` (existing) | An order on `low` (or `high`), and every other alias of every type | The same request as before: `ordered` `None`, all the alias's devices as one parallel set |
| 15 | Runner, ordered | Two steps of one command each, both acknowledged | The second is not sent before the first is answered; the order is done (`{"success":true}`); events in order: step 1 `executed` (`partOf` `speed`, alias the role, bool value), step 2 the same, then the summary `executed` on `speed` with the value `"v1"` and `composite` true |
| 16 | Runner, ordered | Failure at step 1 (first device silent or refuses) | Step 2 is never sent; answer 502 with the reason; one `equipment.order.failed` on the step's role alias; **no** `failed` on `speed`, no summary, no `equipment.data.changed` |
| 17 | Runner, ordered | Failure at step 2 (the first acknowledged) | The answer is the failure (not done, though one device took it); step 1's `executed` with `partOf`, step 2's `failed`, then step 1 summed up as `executed` with `composite` true (the role's alias and value); no `failed` on `speed`; no data event |
| 18 | Runner, ordered | The 12 s deadline passes between the two steps | The second is not sent; `device did not answer`; the make step was never sent without its break having succeeded |
| 19 | Runner, ordered | The wait is dropped after the first step (`waiter_gone`, at the runner: the HTTP handler does not drop it on a closed connection) | The second is not sent; the order ends |
| 20 | Runner, ordered | An ordered request with no command | Done, as an unordered one; the summary `executed` on `speed` is sent |
| 21 | Runner, ordered | The data event, and the JSON of the events | After a success `equipment.data.changed`, `alias` `speed`, `value` the speed, no `previous` field; none after a failure; `executed` carries `partOf` / `composite` only when set (the contract test's event fields) |
| 22 | Runner, unordered (unchanged) | An order of two devices (existing tests of `orders.rs`) | Sent in parallel; done when one took it; the existing tests pass unchanged but for `ordered: None` in their builders |
| 23 | Queue bounds | A speed order is one request | It counts once against `MAX_ORDERS` (API) and `MAX_UNATTENDED` (mode impact); 2 API orders in the system then a third is 503 |
| 24 | Mode impact | An impact whose order is `speed` `v2` | Goes through `prepare`: ordered, break first |
| 25 | Recipe, mode impact | Orders on `low` and `high` both `on`: a mode's impacts, and a recipe's native `order` by binding id | Both relays commanded on, no refusal (Sowel's rule, stated); a recipe order never goes through `prepare`; the `speed` order is the only protected path |
| 26 | API | `POST /equipments/:id/orders/speed` success and failure | 200 `{"success":true}` / 502 `{"error": reason}` |
| 27 | Bound | A VMC with 8 order bindings, all under `low` and `high`, `off` | One ordered request of at most 8 commands, sent in turn, done |
| 28 | Bindings (core create) | `POST /equipments` type `vmc` with two plain relay devices | As Sowel's: the first device's order and data `low`; the second device's `low` is taken, so it falls back to its key (a `state` binding, or skipped if taken); no `high` |
| 29 | Bindings (core create) | One relay device; one device with two on/off orders `state_l1`, `state_l2` (built in the test, no 093 code); keys `State_L2`, `state_l1` mixed case | `low` only; `state_l1` `low`, `state_l2` `high` (data too), sorted case-insensitively |
| 30 | Bindings (core create) | A third on/off order, or a role already taken | The third keeps its key as alias; a taken alias falls back to the key then is skipped (no error) |
| 31 | `rules` | `has_rules(Vmc)`; `relevant_data(Vmc, c)` and `relevant_order(Vmc, k)` | `has_rules` true (21 types counted); both `relevant_*` false for every category and key (candidate-based, as Sowel) |
| 32 | Recognition | A paired relay, a plug, a contact sensor | Proposals unchanged: never `vmc` |
| 33 | Dashboard | `POST /dashboard/widgets` for a `vmc` equipment; the other ten types; the interface's `DASHBOARD_EQUIPMENT_TYPES` | 201 for the `vmc`; the ten refused as before; the list has the 21 types |
| 34 | Sowel contract | `tests/sowel_contract.rs` with the 21 rows in `docs/sowel-subset.md`, the new deviation rows | Green; a `vmc` equipment's JSON has no `computedData` and Sowel's other fields |
| 35 | Plan (interface) | `computeBindingCandidates("vmc")` for a two-channel relay, a single relay, a device with no on/off order, three on/off orders | One candidate with two keys; one with one; none; one candidate with the first two keys |
| 36 | Plan (interface) | `computeBindingPlan` for two plain relays; a second device added when `low` is bound; a two-output device; keys of mixed case | `low` then `low_2`; `low_2` again for the added one; `state_l1` `low`, `state_l2` `high`, data aliased the same; sorted case-insensitively |
| 37 | `vmcSpeedOf` | Live states (low on, high on, none on, both on); a `low` binding with a null value; no `low`/`high` binding but a computed `speed`; nothing | v1, v2, off, **v2**; **off** (the binding wins over the computed value); the computed value; null |
| 38 | `VmcControl` | Two relays; one relay (no `high` order binding) | Off, V1, V2; Off, On |
| 39 | `VmcControl` | A click | One `speed` order with the speed; the pill lit at once; the buttons disabled while it is out; the pill follows the observed speed, or is released after 6 s (fake timers); a V1 to V2 change shows no transient Off |
| 40 | Tile | `EquipmentWidget` of a `vmc`: running, off, no data, disabled, offline | Fan icon and the speed pill; the control only when enabled; the existing "type not served" test moves to `display` |
| 41 | Cards | Mobile card (speed word, tap opens the sheet), the sheet, the compact card, the detail page | Each shows the control; `needsDetailSheet("vmc")` true; `equipment-running`: V1 and V2 running, off not |
| 42 | Form and meta | The equipment form's type list, `equipment-type-meta` | `vmc` listed (21 types) with the fan icon and its label; the Add window's equipment tab lists a `vmc` |
| 43 | Store | A `speed` data event on an equipment with no `speed` binding | Becomes `computedData` (`useEquipments`); a `low` event updates the binding |
| 44 | Texts | `messages.ts` | `equipments.type.vmc`, `equipments.vmc.*` in `en` and `fr`; the parity and text tests green |
| 45 | Budget | `npm run check:bundle` | First load under 170 KB gzip; the figure written in `docs/design-system.md` |
| 46 | Runner, ordered | A role bound to two devices: the first command acknowledged, the second refused | The sequence stops (stricter than Sowel's "at least one"); the next role's make is never sent; 502; `failed` on the role |
| 47 | Queue, concurrency | A `speed` `v2` by the API active, a mode's `low` on waiting (unattended), then a second `speed` `off` by the API | No command of order 2 before order 1's last answer; the API order overtakes the waiting mode order, so the commands go: order 1's steps, order 2's steps, then the mode's `low` on |
| 48 | Documentation | `OrderResult`'s doc, `widget-zone.ts` header, the roadmap row 156, the living spec :876-878 | The sentences say what the code does (checked by the review; `check-docs.sh` green) |

## Validation

- [ ] `sh scripts/validate.sh --pre-merge` green (the 48 scenarios, the contract test with 21 rows)
- [ ] The two safety tests (1, 16 and 17) checked once by breaking the code on purpose (make before break;
      "done if any"), then restored
- [ ] Agent review (`code-reviewer`, Opus) done, blocking findings fixed
- [ ] Screenshots of the tile and the detail page, Hybrid and Dark, taken for the demo
- [ ] Demo seen and approved by the user
