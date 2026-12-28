# Plan: spec 123

- [x] 1. The examples and the two tests on today's code; the list of the differences. No rule moves.
- [x] 2. The choice for each difference, in the spec's table.
- [x] 3. The core on the channels' path; the tables aligned; both tests green on one file.
- [x] 4. Docs: living spec, subset, architecture, index, roadmap, decision D155.
- [x] 5. Agent review; `--pre-merge`.

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| rules | Every type with rules, every data category, order key and order category | The same alias and the same yes or no on both sides |
| plans | Every example device, type and channel | The same bindings, in the same order, on both sides |
| plans | A two-output relay as switch, heater, valve, ventilation | One output each; `low` and `high` |
| plans | More than 8 data; an alias past 32 characters | 8 kept; left out |
| proposal | Every device of the scenarios | The type of before; the bindings of the file |
| net | One entry changed on one side | A failure that names the device, the type and the key |
