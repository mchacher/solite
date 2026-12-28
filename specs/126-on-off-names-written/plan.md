# Plan: Spec 126

## Steps

- [x] 1. Tests of today's behaviour, on the former code
- [x] 2. Living spec updated
- [x] 3. Core: the names, the translation turned round, the two rules
- [x] 4. Simulator and scenarios
- [x] 5. Interface
- [x] 6. Docs, D158
- [x] 7. After the review: the "Add order" dialog, a thermostat's own reading, `release/min-version`
- [ ] 8. Merge once v0.15.0 is tagged; release with `minVersion` 0.15.0 (`release/min-version`)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| zone_orders | a room with a light, a plug, a valve and a thermostat with a relay | "all lights" reaches the light, heating on / off nothing, the setpoint the thermostat |
| zone_orders | the same room | one light and one valve counted |
| zone_orders | a thermostat's own on/off, under `power` and under `state` | heating reaches the first only |
| on_off_names | a home stored under the former names | same equipments, bindings and aliases |
| on_off_names | that home written | the new names, read back by the previous release's translation as it was |
| on_off_names | the former names against the new ones | same answers; other categories kept |
| bindingUtils.test.ts | a relay and a thermostat on a thermostat | `state` and `power` |
| on_off_names | the core's plan of a relay and of a thermostat's own on/off on a thermostat | `state`, `power` |
| AddBindingModal.test.tsx | the order suggested for a plug's relay and for a thermostat's own on/off | `state`, `power` |
| on_off_names, bindingUtils.test.ts, binding-plans | the reading on a thermostat | from a thermostat device only |
| zone_orders, on_off_names | a home, its backup, modes, recipe, dashboard and history from before | unchanged behaviour |
| ZoneWidget.test.tsx | a relay under `state` on a thermostat | no Turn on |
| release_workflow | the sign step with, without, and with an empty `release/min-version` | passed, not passed, refused |
| sowel_contract | the subset tables | no former name left |

The firmware's build and QEMU run in the CI.
