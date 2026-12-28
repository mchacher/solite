# Plan: Spec 118

## Steps

- [x] 1. Living spec updated
- [x] 2. Core: types of the proposal, relay choices
- [x] 3. Route
- [x] 4. "Set up"
- [x] 5. D150, subset, spec index

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| propose | relay, metering plug | `switch` |
| propose | irrigation order or flow key | `water_valve` |
| propose | dimmer, colour bulb | unchanged |
| propose | thermostat or shutter with an on/off order | `thermostat`, `shutter` |
| propose | two outputs | two `switch`; each other relay type binds its own output |
| route | relay, known models, two outputs | `switch`, `otherTypes` in order; none for a sensor or a dimmer |
| route + zone | relay created as proposed / as light | only the light answers "all lights on" |
| recipe proposals | room with a switch / a light | the light recipe only for the light |
| SetupModal | default, choice of light, two outputs | type and bindings posted follow the choice |

## Validation

- [ ] Validate command green (the pull request's CI)
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
