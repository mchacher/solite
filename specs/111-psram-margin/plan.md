# Plan: Spec 111

## Steps

- [x] 1. Living spec: the three places that state the limit
- [x] 2. Core: `SHARED_MEMORY_LIMIT` 732 KB, comments
- [x] 3. Tests and fixtures that name the figure
- [x] 4. Docs: memory budget, D139, index
- [x] 5. Validate (`--changed`, QEMU script phase)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `memory_worst_case` (core) | Worst case with 8 scripts on the Mac | Green, the engine's ceiling unchanged |
| script recipe tests (`--features script-recipes`) | Eight scripts in one runtime, admission, limits | Green under the new limit |
| `box_session_script` (host) | The script phase's check with a runtime over 749,568 B | Refused, reason names 732 KB |
| QEMU script phase | 8 scripts loaded, admission criterion | Passes under 732 KB |
| Existing behaviour | The whole validate | Unchanged, green |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
