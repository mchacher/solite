# Plan: Spec 077

## Steps

- [x] 1. Living spec updated (the delta of `spec.md`)
- [x] 2. Core types: `Role`, `LocalUser`, `users.json`'s text and bounds, sessions with account and role
- [x] 3. Core operations: login over both files, revocation, `/users` and `/me`, factory reset, owner check at load
- [x] 4. Adapters: not applicable (the impacts' storage handle is reused)
- [x] 5. API: the gate's `Identity`, the allow-list, the admin reads, the routes, safe mode; contract, snapshot, `docs/sowel-subset.md`
- [x] 6. Memory worst case: 8 accounts (the file at its cap), 8 sessions with their account; `docs/memory-budget.md`
- [x] 7. Interface: `useAuth`'s user and role, the Users page, My account, `AdminRoute`, the sidebar, the controls hidden, the admin reads skipped
- [x] 8. Docs: architecture, design system (budget), decision D105, "No longer true" search
- [x] 9. Screenshots: Users page, My account, the dashboard and a room for a standard user, Hybrid and Dark

## Test plan

| Module | Scenario | Expected |
| --- | --- | --- |
| `auth::users` (unit) | `users.json` round trip; another owner; past 4 KiB; corrupt | Same accounts; dropped; refused; refused |
| `tests/users.rs` | Admin creates a standard user and an admin | 201 each, Sowel's `User` JSON |
| `tests/users.rs` | Duplicate username (also the first account's) | 409 `Username already exists` |
| `tests/users.rs` | Eighth other account; a create past 4 KiB | 409 `Too many users` each |
| `tests/users.rs` | Username 65 characters, control character in a display name, password of 7 | 400 each |
| `tests/users.rs` | `PUT` role, `enabled`, display name; unknown id | 200; 404 `User not found` |
| `tests/users.rs` | `PUT` the first account's role or enabled to another value; to the same value | 400 `Cannot change the first account`; 200 |
| `tests/users.rs` | `DELETE` own account; the first account; another | 400 `Cannot delete your own account`; 400 `Cannot change the first account`; 204 |
| `tests/users.rs` | Login of a standard user; wrong password; disabled with the right password; unknown name | 200 with its `User`; 401; 403 `Account disabled`; 401 after the dummy hash |
| `tests/users.rs` | Role change, disable, delete, password change of a logged-in user | Their sessions closed (next request 401), but the new one of `PUT /me/password` |
| `tests/users.rs` | Refresh of a standard session | Its own `User` |
| `tests/users.rs` | Standard session: each allow-listed write | Passes the gate |
| `tests/users.rs` | Standard session: `POST /zones`, `PUT /settings`, `POST /dashboard/widgets`, `POST /recipe-instances` | 403 `Admin access required` |
| `tests/users.rs` | Standard session: `GET /users`, `/backup`, `/settings`, `/system/resources`, `/system/supervisor`, the permit-join `GET`; `GET /system/sowel`, `GET /zones` | 403 each; 200 |
| `tests/users.rs` | `GET /me`, `PUT /me`, `PUT /me/preferences` (`fr`, `de`, extra key), `PUT /me/password` (right, wrong) | Own `User`; updated; `fr` kept, 400, dropped; tokens, 401 |
| `tests/users.rs` | First account's `PUT /me` | `auth.json` written by the saver |
| `tests/users.rs` | Corrupt `users.json` | First account logs in; other logins 401; `/users` writes 500, the file unchanged |
| `tests/users.rs` | `users.json` of another owner at load | Removed; only the first account |
| `tests/users.rs` | Factory reset | `users.json` removed |
| `tests/users.rs` | A write while a backup reads | 409 |
| `tests/users.rs` | Safe mode: `PUT /me`, `POST /users` | 503 |
| `tests/users.rs` | Two creates of the same name, the second's phase 3 after the first's | 201 then 409 |
| `tests/users.rs` | Nine logins of different accounts | The oldest session closed |
| `tests/auth.rs` | Existing single-account tests | Unchanged and green |
| `tests/memory_worst_case.rs` | 8 accounts, the file at 4 KiB, 8 sessions | Under the unchanged 1 MiB |
| `tests/sowel_contract.rs` | `User` from the API against Sowel's | Fields and casing |
| `client.test.ts` | Attached: `PUT /me`, `/me/password` sent; `POST /users` refused | As said |
| `UsersPage.test.tsx` | List, create (8-character check), role select, enabled pill, delete confirm; own row and first account's row | Calls sent; controls disabled |
| `SettingsPage.test.tsx` | Profile edit; password change (mismatch, 7 characters, success) | `PUT /me`; Sowel's errors; tokens stored |
| `AdminRoute.test.tsx`, `App.test.tsx` | Standard user on each admin address; `#/settings?tab=` legacy links | `#/dashboard`; Sowel's targets |
| `Sidebar.test.tsx` | Standard user | No Administration block on a desktop, Topology and Equipments as plain links in the drawer; no dots; Settings entry |
| `DashboardPage`, `ZonePage`, `ZoneRecipesSection`, `RecipeInstanceRow`, `ModesPage`, `ZonesPage`, `ZoneTree`, equipment page tests | Standard user | Each control of R6 hidden; orders still sent |
| `useLive.test.ts` | Standard user's start and reconnection | No admin read sent |
| Bundle | `npm run check:bundle` | Under 170 KB; figure recorded |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Demo seen and approved by the user
