# Plan: Spec 117

## Steps

- [x] 1. Living spec
- [x] 2. Core: types, rule, readers, route
- [x] 3. Host, firmware: not applicable
- [x] 4. Interface
- [x] 5. Contract, docs, decision D149

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| measure_categories | `temperature_2`, second thermometer | both counted |
| measure_categories | water heater aliased `temperature`, then changed to sensor | out, then in |
| measure_categories | chip, soil, setpoint | none in the room |
| measure_categories | pool heat pump, EV charger | their type's category |
| users, supervisor_api, live | PATCH: standard account, safe mode, event | 403, 503, `equipment.updated` |
| memory_worst_case | a choice on 32 bindings | under the ceiling |
| measure_categories | choice, restart, type change, back to default | kept, then gone |
| measure_categories | binding or device removed | the choice follows its binding |
| measure_categories | every bad PATCH | refused, file unchanged |
| measure_categories | old file, old backup; backup of a choice | water heater out; choice kept |
| measure_categories | unknown or wrong `userCategory` | ignored |
| measure_categories | history of a water heater | recorded |
| MeasurePanel.test.tsx | which readings, choices, save, refusal | as Sowel's |

## Validation

- [ ] Validate command green (the pull request's CI)
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
