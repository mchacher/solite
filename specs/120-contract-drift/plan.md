# Plan: Spec 120

## Steps

- [x] 1. Living spec updated
- [x] 2. Types of the core: not applicable (no new type)
- [x] 3. Contract test: table reader, checks, strict mode; snapshot rewritten
- [x] 4. Host, firmware, API, UI: not applicable
- [x] 5. CI job, docs, decision D152

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| sowel_contract | the table with constants and spreads | read |
| sowel_contract | a unit or type changed, a missing unit, a `generic` one | fails |
| sowel_contract | Sowel changes a direction or a way of counting | fails |
| sowel_contract | a meaning deviation no longer differing | stale |
| sowel_contract | a type left out, listed or not, without reason, stale | as R1 |
| sowel_contract | a difference, strict or not | fails only in strict, named |
| sowel_contract | Sowel's main with one invented category, `SOWEL_STRICT=1` (by hand) | fails naming it |
| equipments | a type left out by POST, PUT, filter; left-out fields | 400, `[]`, ignored |
| repo_security | the `contract` job | night and by hand only, read-only, strict |

## Validation

- [ ] Validate command green
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
