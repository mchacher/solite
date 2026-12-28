# Plan: spec 127

- [x] 1. The plans of today written with the new form of the fixture, on the old code.
- [x] 2. The table in the core, the interface on its file; the plans compared.
- [x] 3. The readings gained, on both sides; the energy places.
- [x] 4. `opening_state` read by the interface.
- [x] 5. The contract test on Sowel's contracts; the tables of `docs/sowel-subset.md`.
- [x] 6. The figures, the docs, the checks.

## Figures

| | Before | After |
| - | ------ | ----- |
| Radio firmware image | 3,328,192 bytes | 3,329,440 bytes, 63 % of the slot, ceiling 90 % |
| Static RAM (`bss`) | 22,233 bytes | 22,233 bytes |
| Interface, first load | 159.4 KB gzip | 159.5 KB, budget 200 |

The table is in the flash. An equipment still holds 8 bindings of each kind at most, so the worst case
of the engine's memory does not move.

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| binding_plans | The 600 plans of the example devices, before and after the table | Equal but for the three of R2 |
| binding_plans | The same before and after R3 | None loses a binding |
| binding_plans | The table and the interface's file | Equal |
| propose, bindingUtils | A metering relay with two outputs, each type | No power on one output; the ventilation has it |
| propose, bindingUtils | A device that measures and takes no command | Nothing for a plug or a shutter |
| propose | A door's word by the category `opening_state` | Bound as `state` |
| energy_counters | Five places taken, a meter made; then a plug | The last light gives its place; the plug has none |
| gate-state | `opening_state`, any case | The state of `gate_state` |
| sowel_contract | A role moved, added, or a stale or silent row | A failure that names the type and the role |

Each rule above was broken once in the code, and its test failed.
