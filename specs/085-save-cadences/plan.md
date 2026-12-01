# Plan: Spec 085

## Steps

- [ ] 1. Living spec updated
- [ ] 2. Core: two flags, the due rule, recipe state at 60 min
- [ ] 3. Tests
- [ ] 4. Box: one hour at rest, `flash:` lines counted
- [ ] 5. D113, roadmap (the save plan's rows), the study as `inputs/note-sauvegardes.md`

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| saver | Only numeric reports for 59 min after a readings write | No readings write |
| saver | Only numeric reports, 60 min | One readings write |
| saver | A boolean value changes, 10 min after the last write | Written at that tick |
| saver | A boolean value changes 3 min after a write | Written 10 min after the last write |
| saver | A status goes offline by silence | Written at max(last write + 10 min, the tick after it went offline) |
| saver | A status back offline → online | A state: the 10-minute rule |
| saver | A `color` (json) changes | A state: the 10-minute rule |
| saver | An `action` received again with the same value | Measures only: 60 min |
| saver | A failed readings write (measures only) | Its flags back: next try by the backoff, then 60-min rule, never 10 |
| saver | A failed readings write (states) | States back: retried by the backoff |
| saver | The gate opens (clock set), only measures | Written 60 min after the clock was set |
| saver | The gate opens, a state changes | Written 10 min after the clock was set |
| WritePolicy::due | The single-file path, measures only / a state | 60 / 10 min |
| saver | The same boolean value received again | No state flag (only measures via lastSeen) |
| saver | A definition write | Clears both flags, restarts both intervals |
| saver | Stop / flush with only measures unsaved | Written |
| saver | recipe-state.json changed, 59 / 60 min | Not written / written |
| saver | A clock jump | Marks measures: written 60 min after the last write |
| Existing behaviour | saves.rs, devices.rs, device_values.rs, engine.rs | Pass (interval expectations moved to the new constants where they concern readings) |

## Validation

- [ ] Validate command green
- [ ] Agent review done
- [ ] Demo on the box
