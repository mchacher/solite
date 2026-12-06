# Plan: Spec 105

## Steps

- [x] 1. Living spec: not applicable (no behaviour change)
- [x] 2. Core, adapters, API, interface: not applicable
- [x] 3. `firmware/Cargo.toml` `opt-level = "z"`
- [x] 4. Docs: architecture, memory budget, D134, roadmap inbox
- [x] 5. Validate `--pre-merge` (QEMU included)
- [x] 6. Box pass: flash `--keep-storage`, timings, stack and RAM lines

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| firmware build | Radio image built with `"z"` | About 170 KB smaller than `main`'s, under the 90 % ceiling (`validate.sh` size check) |
| Images | Radio (box), sim (QEMU) built by validate with the release profile | Both under the 90 % ceiling |
| QEMU run | Script phase and engine (`sh scripts/validate.sh --only qemu`) | Green, its stack checks included |
| Box | Login, `GET /devices`, `GET /equipments`, ten each, before (0.13.0) and after | Medians at most 25 % above 0.13.0's; login under 1.5 s |
| Box | Recipe calls 10 to 15 min after a boot, both images | `maxUs` under 200 ms; `averageUs` at most 25 % above 0.13.0's |
| Box | `heap:` after the interface's pages; `recipe: thread stack` after an automatic check | Engine, http, script, api and recipe stacks at least 2 KB unused; internal lowest within 10 KB of 0.13.0's and above 64 KB |
| Existing behaviour | The whole validate | Unchanged, green |

No new automated test: the change is a build setting checked by the existing size, QEMU and box
checks above.

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Box pass done, result in the spec
