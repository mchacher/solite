# Plan: Spec 106

## Steps

- [x] 1. Living spec: not applicable (no behaviour change)
- [x] 2. `sort.rs` and its tests
- [x] 3. The 19 calls, the two `BTreeMap`s, the error bodies
- [x] 4. API, interface: not applicable
- [x] 5. Docs: memory budget, D135, roadmap
- [x] 6. Validate `--pre-merge`; the size measured
- [x] 7. Box pass: list answers compared, stacks

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `sort` | Empty list, one element, `order(0)` | Unchanged, no comparison |
| `sort` | Sorted, reversed, all equal (50, 17 items) | Ascending |
| `sort` | 200 items, 5 keys | Equal keys keep their first order |
| `sort` | 200 generated lists of 0 to 96 items, descending comparator | Same as `std`'s `sort_by` |
| `sort` | 1,000 strings | Same as `std`'s `sort` |
| Every sorted list (existing tests) | Devices, equipments, zones, dashboard, users, modes, Wi-Fi networks, file names | Unchanged, green |
| Firmware | Radio image | At least 50,000 bytes less code run from flash |
| Box | List answers before and after | Identical |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Box pass done, result in the spec
