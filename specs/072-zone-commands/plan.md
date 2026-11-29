# Plan: Spec 072

## Steps

- [x] 1. Living spec, sowel-subset, D99
- [x] 2. Core: the table and `execute_zone_order`
- [x] 3. The route and its errors
- [x] 4. UI: ZoneCommands (port) under the pills
- [x] 5. Docs
- [x] 6. Box: the garage's toolbar on the ZBMINIR2

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| zone orders | allLightsOff in a room with two lights | both sent `OFF`; `{executed: 2, errors: 0}` |
| zone orders | a light in a sub-room | sent too |
| zone orders | a disabled light; a light with no `light_toggle` | skipped, not counted |
| zone orders | everyChannel: a light with two `light_toggle` bindings | both sent |
| zone orders | allShuttersClose | the first `shutter_move` of each shutter, `CLOSE` |
| zone orders | allLightsBrightness with and without a value | sent; 400, nothing sent |
| zone orders | allThermostatsSetpoint 21 | `set_setpoint` 21 on each thermostat |
| zone orders | a refused order (wrong value, the radio's failure) | counted in `errors`, the others sent |
| zone orders | four lights | sent one after the other; `{executed: 4, errors: 0}`, never `Busy` |
| zone orders | 33 targets | 32 sent, 1 in `errors` |
| zone orders | the deadline passed (a fake radio that never answers) | the rest in `errors`, the answer within the deadline |
| zone orders | the home's lock | not held while an answer is awaited (another request served meanwhile) |
| zone orders | allHeatersMode, allAwningsOpen, allThermostatsPowerOn | 200 `{executed: 0, errors: 0}`; a non-mode heater value 400 |
| route | unknown zone; unknown key; missing value (allLightsBrightness, allThermostatsSetpoint); allHeatersMode "warm" | 404; 400; 400; 400, in that order of checks |
| route | the answer | Sowel's `{executed, errors}` |
| sowel_contract | the route | listed |
| ZoneCommands | a room with lights only | the lights' two icon buttons with their titles, no shutter buttons |
| ZoneCommands | shutters that can all stop / one that cannot | Stop shown / hidden |
| ZoneCommands | neither lights nor shutters | no toolbar |
| ZoneCommands | a click | posts the key; busy while it runs |
| ZoneCommands | errors > 0 or a refusal | nothing shown (Sowel's silence); the buttons enabled again |
| ZoneCommands | while a command runs | the pressed button spins, all disabled |
| messages | the toolbar's keys | no U+00B7, no U+2014 |

## Validation

- [x] Validate command green (`--pre-merge`)
- [x] Agent review (Sonnet: the orders sent, the descendants, the counts), blocking findings fixed
- [x] Box run with the batch's release
