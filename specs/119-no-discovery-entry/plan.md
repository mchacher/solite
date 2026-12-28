# Plan: Spec 119

## Steps

- [x] 1. Living spec updated
- [x] 2. Core, host, firmware, API: not applicable
- [x] 3. Interface
- [x] 4. Docs, D151

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| Sidebar, MobileDrawer | administrator | no Discovery entry; groups and order |
| adminPageFromHash | `#/discovery`, `#/discovery/solite` | dashboard |
| App | `#/discovery`, `/solite`, `/unknown` | dashboard, no pairing |
| DevicesPage | "Allow pairing" (existing tests) | unchanged |

## Validation

- [ ] Validate command green
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
