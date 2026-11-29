# Architecture: Spec 077

## Overview

```
login ── auth.json's account (RAM) ── else users.json (read on demand, dropped) ── hash outside the lock
   └─> Session {tokens, account id, role}  (8, shared)

request ── gate: token → Identity {account id, role | Sowel link}
        ── standard + write not on the allow-list → 403 Admin access required
        ── standard + admin read (users, backup, settings, resources, supervisor, permit-join) → 403
        ── dispatch: /users, /me (new) and the existing routes

/users writes, /me of another account ── users.json through the impacts' Storage handle
/me of the first account ── auth.json through the saver (as today)
```

## Data

| Name | Type | Where |
| --- | --- | --- |
| `Role` | `admin`, `standard` (Sowel's `UserRole`) | `crates/core/src/auth/mod.rs` |
| `LocalUser` | Sowel's `User` fields but `lastLoginAt`, plus `password: PasswordHash` | `crates/core/src/auth/users.rs` (new), serde camelCase |
| `users.json` | `{version: 1, owner, users: [...]}`, ≤ 7 entries, ≤ 4 KiB | data partition; `engine::storage::USERS_FILE`; not in the backup |
| `Session` | gains `account: Id`, `role: Role` | `auth/sessions.rs` |
| `last_logins` | `(Id, u64)` for up to 8 accounts, RAM | `home/auth_ops.rs` (replaces `last_login`) |
| Bounds | `MAX_ACCOUNTS = 8`, `MAX_USERS_FILE_BYTES = 4 * 1024` | `auth/users.rs` |

## Files changed

| File | Change |
| --- | --- |
| `crates/core/src/auth/{mod,users,sessions,file}.rs` | `Role`; `LocalUser` and `users.json`'s text, its owner check, its bounds; sessions with account and role, `close_account(id)`; display name refuses control characters |
| `crates/core/src/home/auth_ops.rs`, `home/users_ops.rs` (new) | Login over both files in three phases with the phase-3 recheck; `/users` and `/me` operations; revocation; `last_logins`; factory reset removes `users.json`; the load drops a `users.json` of another owner |
| `crates/core/src/api/{auth,mod}.rs`, `api/users.rs` (new) | The gate returns an `Identity`; Sowel's allow-list and the admin reads; `/users` and `/me` routes; safe mode's 503 list; `ROUTES` |
| `crates/core/tests/{users,auth,memory_worst_case,sowel_contract,api}.rs` | New `users.rs`; the rest extended |
| `contract/sowel-snapshot.json`, `docs/sowel-subset.md` | `User`, `UserRole`, the routes, D105 |
| `ui/src/api/{client,auth,users}.ts` | `/me` writes in `WRITABLE_WHILE_ATTACHED`; the calls |
| `ui/src/store/useAuth.ts` | The session's `User` from login and refresh; `isAdmin` |
| `ui/src/pages/{UsersPage,SettingsPage}.tsx`, `ui/src/components/settings/UserManagementSection.tsx`, `components/auth/AdminRoute.tsx` | Ported from Sowel v1.92.0 (`e706a146`) |
| `ui/src/components/layout/{Sidebar,admin-nav-items,TopBar}.tsx`, `App.tsx` | Users item, Settings entry, `adminOnly`, `AdminRoute`, `legacySettingsTarget`, no dots or pill for a standard user |
| `ui/src/pages/DashboardPage.tsx`, `components/home/{ZonePage,ZoneModesSection}.tsx`, `components/recipes/{ZoneRecipesSection,RecipeInstanceRow}.tsx`, `modes/ModesPage.tsx`, `zones/{ZonesPage,ZoneTree}.tsx`, `equipments/*` | Controls hidden for a standard user, as Sowel's `role === "admin"` |
| `ui/src/store/useLive.ts`, `App.tsx` | Admin reads skipped for a standard user |
| `ui/src/i18n/messages.ts` | Sowel's `users.*`, `account.*`, `settings.*` keys used |
| Docs | Living spec, architecture, memory budget, design system, decision D105 |

## Reused

- D98/D104's file-on-demand pattern (`home/impact_ops.rs`, `home/dashboard_ops.rs`) and the
  storage handle on the host and the box: no new wiring in `crates/host` or `firmware/`.
- Spec 029's three-phase hash (`api/auth.rs`), its dummy hash and attempts.
- `sowel.json`'s owner binding (D91) for `users.json`'s `owner`.
- Specs 073 and 075's way of porting Sowel's pages (header with the Sowel file and commit, cuts).
