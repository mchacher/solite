# Plan: Spec 102

## Steps

- [ ] 1. Spec written (this folder), row in `docs/specs-index.md`
- [ ] 2. The radio image built without the component, its size kept (`validate.sh`'s size line)
- [ ] 3. The component added to `firmware/Cargo.toml`; `firmware/src/mdns.rs`; the serving loop and the worker wired
- [ ] 4. The radio image built with the component, its size written in `docs/memory-budget.md`
- [ ] 5. Living spec updated
- [ ] 6. `sh scripts/validate.sh --pre-merge` green, the code review done
- [ ] 7. The box session: the runtime measure and the user's go/no-go (after this change)

## Test plan

The firmware has no tests (its logic is in the core); the announce is all adapter. What is
checked:

| Where | Scenario | Expected |
| ----- | -------- | -------- |
| build | the radio image with the component | builds, the ELF names `mdns_init` |
| build | the box's, sim and measuring images | build as before (the component is linked only where the radio feature calls it) |
| box (next session) | `dns-sd -B _solite._tcp` | the box listed by its name |
| box | `dns-sd -L` | TXT `name`, `version`, `attached=0` |
| box | attach, then detach | `attached=1`, then `attached=0`, within 10 s each |
| box | `ping solite-<6 hex>.local` | answers |
| box | `heap:` line after 10 minutes | internal RAM minimum within the 64 KB floor; written in the budget |

## Validation

- [ ] Validate command green (`--pre-merge`: the five firmware images)
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user (the box session)
