# Plan: Spec 100

Built by `/solite-feature` after the user's approval. A critical change for isolation and security
(the token's rights): a Sonnet implementer with a precise brief, an Opus `code-reviewer` aimed at
the security review points of `spec.md` (docs/agents.md, effort by risk).

## Steps

- [x] 1. Living spec updated (the delta of `spec.md`), `docs/sowel-subset.md` lines 412 and 461,
      D125 in `docs/decisions.md`
- [x] 2. Types of the core: not applicable (no type)
- [x] 3. Logic in `crates/core`: `standard_refusal` and its helper, the comment
- [x] 4. Adapters in `crates/host` and `firmware/`: not applicable (the gate is in the core, shared)
- [x] 5. API and WebSocket: not applicable (no route, no event); the tests of the gate
- [x] 6. Interface: the guard, `AttachedError`, the banner and the store flag removed; `canEdit`;
      the card's text and address; the i18n keys; screenshots (the card with a code, the card
      attached, the home attached, the dashboard attached)
- [x] 7. Tests (below); `docs/specs-index.md` row set to done at the end
- [x] 8. Checks: `sh scripts/validate.sh --changed`, then `--pre-merge`
- [ ] 9. Box session (the user's own `--yes-flash`; attach with a code, the token's rights, a
      sensor paired while attached); a line in the next release's notes (the rollback case)

## Test plan

### Core: the gate (`crates/core/tests/sowel_link.rs`, `users.rs`)

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| api (gate) | Sowel's token, `GET` of `/devices`, `/zones`, `/equipments`, `/recipes`, `/recipe-instances`, `/modes`, `/system/sowel`, `/health` | 200 each |
| api (gate) | Sowel's token, an equipment's order, a zone's order | Not 403; on the garage scenario's light, 200 (or 502 `No device took it` when the simulated device is silent): the test names the one status the scenario gives and asserts it |
| api (gate) | Sowel's token, a mode `activate` and `deactivate`, a recipe action | A mode of the scenario: `activate` then `deactivate` answer 200 (an unknown id: 404); a recipe action on an unknown instance: 404. The test asserts the exact status and that it is not 403 |
| api (gate) | Sowel's token, `DELETE /system/sowel` | 204; the same token on `GET /zones` then 401; the status says not attached |
| api (gate) | Sowel's token, `POST /zones`, `PUT` and `DELETE /zones/:id`, `POST /equipments`, a binding, `POST /recipe-instances`, `PUT /settings`, `POST /backup` (restore), the factory reset, `POST /integrations/solite/permit-join`, `POST /system/sowel/pairing-code`, `DELETE /system/sowel/`, `DELETE` of another `system` path | 403 `Admin access required` each |
| api (gate) | The refused writes above with a body that is not JSON, too large, or a wrong Content-Type | 403 first (body not read), not 400, 413 or 415 |
| api (gate) | Sowel's token, `GET /users`, `/backup`, `/settings`, `/system/resources`, `/system/supervisor`, the pairing window's `GET` | 403 each |
| api (gate) | Sowel's token, `GET /me`, `PUT /me` | 401 `Not authenticated` (no account), as before |
| api (gate) | Sowel's token in safe mode | Reads 200, an order 503 (D58), a refused write still 403 (the gate first) |
| api (gate) | Sowel's token, `DELETE /system/sowel` in safe mode | 503 `Safe mode: the engine is stopped`, the link kept (as the administrator's today) |
| api (gate) | A standard session, `DELETE /system/sowel` | 403 (the extra arm is Sowel's only) |
| api (gate) | An administrator's session while attached: the same writes as the token's refused list | Accepted (unchanged) |
| api (gate) | A `sowel.json` fixture of spec 064's shape written to disk and loaded (a link made before 110a) | The token reads and orders; a zone's deletion is 403 |
| api (gate) | A detached box, the old token | 401 on every route (unchanged) |
| live | The token on `/ws`, then its own detach | Accepted; closed 4001 (unchanged, spec 064) |
| api (R4 contract) | Each call of Sowel's spec 230 (pair, health, the three lists, recipes, instances, modes, the order, detach) | The pair is 201, the others pass the gate as listed; one test named for the contract |
| Existing behaviour | The pairing code, the pairing, the rate limit, `sowel.json`, the factory reset, the rollback load | Spec 064's tests pass unchanged, but the two old token tests, turned (Decided in autonomy 7) |

### Interface (Vitest)

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| api client | Attached (the store says so), a `PUT` on a zone, a `POST` on a zone, a dashboard widget write | Sent, no refusal; no `AttachedError` export |
| App | Attached | No banner, no `role="status"` line for it; the pages as detached; safe mode's banner alone when both |
| Dashboard | Attached, an administrator | The Edit and customize buttons are there |
| Dashboard | Attached, a standard account | No edit (the role rule of spec 077, unchanged) |
| SowelCard | Not attached, a code shown | The code, its time left, the new text, the page's address (`window.location.origin` stubbed to `http://192.168.1.20`, shown exactly) |
| SowelCard | Not attached, no code yet | The text, the "Attach to Sowel" button, no address |
| SowelCard | Attached | The Sowel's name, address and date; the new text; "Detach" and its confirmation, whose text is the new one |
| SowelCard | A standard account, `POST /pairing-code` answers 403 | The card shows the error text, no code |
| SowelCard | Detach, and an attach seen through `system.sowel.changed` | The card follows; no flag to turn |
| i18n | English and French keys | The four `attached.*` keys are in neither; the card's keys exist in both (the existing key-parity test) |
| Existing behaviour | The pairing, the poll, the errors of the card | `SowelCard.test.tsx`'s other cases pass unchanged |

## Validation

- [x] Validate command green (`--pre-merge`)
- [x] Agent review done (Opus, on the security review points), blocking findings fixed (none blocking; five fixed)
- [ ] Demo seen and approved by the user (the Mac demo of `spec.md`, then the box session): the Mac demo ran on 2026-12-02 in the night run the user delegated (merge granted); the user sees it and the box session at their next box session
