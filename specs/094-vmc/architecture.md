# Architecture: Spec 094

## Overview

```
UI VmcControl (Off / V1 / V2)
  -> POST /equipments/:id/orders/speed {value}
    -> orders::prepare(home, id, "speed", value)             (also a mode impact's order)
         kind == Vmc && alias == "speed"?
           yes -> vmc::plan(normalise(value), has_high)       pure: [(role, on)] break before make
                  each step -> commands_for(bindings of the role)   one command per binding
                  OrderRequest { alias "speed", value "v1", commands: [..], ordered: Some(steps) }
           no  -> as today, ordered: None
    -> OrderQueue (one request, one slot) -> OrderRunner
         ordered: send command 1, wait its answer, then 2 ...; a failure ends it
         each step: executed (partOf "speed"), or failed + composite summaries of the done steps
         done only if every command Ok  -> summary executed (alias "speed", composite)
                                        -> on success: equipment.data.changed (alias "speed")
UI store: a `speed` event with no binding -> computedData ; vmcSpeedOf reads low/high states first
```

The interlock lives in one place, `prepare`'s speed branch, which the API and a mode's impact go
through. A recipe orders by binding id (`recipes/native.rs:155-188`) and never reaches it; an order
on `low` or `high` themselves is the ordinary parallel order (Sowel's behaviour: a recipe, a mode
or a client can still switch both on).

## Data

| Name | Type | Where |
| ---- | ---- | ----- |
| `OrderRequest.ordered` | `Option<OrderedSteps>` (`None` by default); `OrderedSteps` = the steps in order: role alias (`low`/`high`), `bool` value, number of commands (at most 8 in all) | `orders/mod.rs`, in RAM only |
| `Active.ordered` | the same, plus the index of the step in progress | the runner's current order |
| `EngineEvent::EquipmentOrderExecuted` | gains `part_of: Option<String>`, `composite: bool` (JSON `partOf`, `composite: true`, omitted when absent) | `live/events.rs` |
| `EquipmentType::Vmc` | exists | `has_rules` now true |
| bindings `low`, `high` | order and data bindings, ordinary aliases | the stored bindings, nothing new saved |

No new stored data, no new collection: a speed order is one request of at most 8 commands (the
bound of order bindings), in the existing queue (bounds `MAX_ORDERS` 2, `MAX_UNATTENDED` 32 count
requests). The speed event is emitted by the runner through the queue's live handle (as outcomes).

## Rules of the runner for an ordered request

- Send: `in_flight` empty, no failure yet and a command pending: send the next. Unordered
  requests keep `in_flight < MAX_COMMANDS`.
- An outcome `Err`, or `send_command` failing at once: the pending commands are dropped (the order
  stops); a deadline or a gone waiter drops them too.
- Events: when the last command of a step is answered Ok, `executed` with `partOf` for its role
  (none for a step with no command); on a failure, `failed` for the step, then `executed` with
  `composite` for each step already complete; on full success, the `speed` summary (`composite`),
  then the data event. Dropped before start: today's `failed` on `speed`.
- Result: ordered is `Ok` only when every command has an `Ok` outcome (a command never sent is a
  failure, `device did not answer`); else the first failure's reason. No command at all is `Ok`.
  Unordered is unchanged (done when at least one device took it).
- One request at a time, so a second order's commands never start before the first's last answer;
  an API order waiting is taken before a waiting order of the core.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/orders/mod.rs` | `OrderRequest.ordered` and `OrderedSteps`; docs |
| `crates/core/src/orders/runner.rs` | `Active.ordered`; sequential sending; the ordered `result()`; the step, composite and summary events; after success on an ordered `speed` request, `queue.speed_reached(equipment, value)` |
| `crates/core/src/orders/queue.rs` | `report` takes `partOf` and `composite`; `speed_reached`: emits `equipment.data.changed` (`alias` `speed`, no `previous`) on `Topic::Equipments` through the live handle; the doc of `OrderResult` (line 62: "unless the request is ordered") |
| `crates/core/src/live/events.rs` | `EquipmentOrderExecuted` gains `part_of`, `composite` |
| `crates/core/src/orders/vmc.rs` (new) | `normalize_speed`, `plan(target, has_high)` (pure, returns the role steps or the 400 reason), the resolution into commands; unit tests of the pure part |
| `crates/core/src/orders/resolve.rs` | `prepare`: the speed branch; the existing request sets `ordered: None` |
| `crates/core/src/recipes/native.rs:178` | `ordered: None` |
| `crates/core/src/equipments/rules.rs` | `has_rules(Vmc)` true; **no** `relevant_data`/`relevant_order` entry (as Sowel); header |
| `crates/core/src/home/equipment_ops.rs` | create from `deviceIds`: Sowel's per-device `low`/`high` roles of a `vmc` (R1, keys sorted case-insensitively) |
| `crates/core/tests/{orders,memory_worst_case}.rs` | `ordered: None` in the builders; the new tests |
| `crates/core/tests/{rules,equipments,dashboard,mode_impacts,sowel_contract}.rs` | the new rows (plan.md) |
| `crates/sim`, `scenarios/vmc.json` | the demo scenario (two relays) |
| `ui/src/components/equipments/{VmcControl.tsx,vmcSpeed.ts}` (new, Sowel's) | ported unchanged |
| `ui/src/components/equipments/{bindingUtils.ts,equipment-running.ts,equipment-type-meta.tsx,EquipmentForm.tsx,EquipmentDetailPage.tsx,useEquipmentState.ts}` | the `vmc` rule and the roles; running; icon and label; the 21st type; the control |
| `ui/src/lib/binding-candidates.ts` | `case "vmc"`, `CANDIDATE_BASED_TYPES` |
| `ui/src/components/dashboard/widget-zone.ts` | `DASHBOARD_EQUIPMENT_TYPES` gains `vmc`; the header and comment count |
| `ui/src/components/dashboard/{EquipmentWidget,MobileWidgetCard,WidgetDetailSheet,mobile-click-action,widget-icons,widget-utils}.ts(x)` | `VmcEquipmentWidget`, the mobile branch, the sheet, `needsDetailSheet`, the icon |
| `ui/src/components/home/CompactEquipmentCard.tsx` (or its place in Solite) | the `isVmc` control |
| `ui/src/i18n/messages.ts` | `equipments.type.vmc`, `equipments.vmc.*` in `en` and `fr`; header |
| `docs/{living-spec/README.md,sowel-subset.md,design-system.md,architecture.md,decisions.md,roadmap.html,specs-index.md}` | spec.md's delta, D120 |

## Reused (1.3)

- `OrderRunner`/`OrderQueue` and `commands_for` (one binding per call), `prepare` and its errors:
  nothing new in the radio path, the same bounds and deadline.
- Spec 091's list-in-the-queue pattern for the gate was not needed: the speed has no home state, so
  the event is emitted directly, like the outcome events.
- Sowel's `vmc-controller.ts` is ported function for function (`normalizeVmcSpeed`,
  `planSpeedTransition`); `deriveVmcSpeed` and the tracker are the interface's `vmcSpeedOf`.
- The interface's `VmcControl` and `vmcSpeed.ts` come over unchanged; the tile and the cards follow
  the patterns of spec 091's tiles.
