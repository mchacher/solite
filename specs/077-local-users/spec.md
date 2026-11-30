# Spec 077: local-users

## Context

The box has one account, its administrator (spec 029). A family needs more than one: a parent
who sets the box up, and the others who switch the lights, move the shutters and pick a mode
without changing a setting. Roadmap milestone U, placed by the user right after the dashboard
(2026-11-29), "strictly Sowel's".

Sowel reference: v1.92.0, commit `e706a146` (`origin/main` of the Sowel repository, read with
`git show origin/main:<path>`): `src/shared/types.ts:1547-1567` (`UserRole`, `User`,
`UserPreferences`), `src/auth/auth-middleware.ts` (`STANDARD_WRITE_ALLOWLIST`,
`isMutationDeniedForStandard`, `requireAdmin`), `src/auth/auth-service.ts`,
`src/api/routes/users.ts`, `src/api/routes/me.ts`, `docs/technical/api-reference.md` (Users, Me),
`ui/src/pages/UsersPage.tsx`, `ui/src/components/settings/UserManagementSection.tsx`,
`ui/src/pages/SettingsPage.tsx` (My account: `ProfileSection`, `ChangePasswordSection`,
`legacySettingsTarget`), `ui/src/components/auth/AdminRoute.tsx`,
`ui/src/components/layout/{Sidebar.tsx,admin-nav-items.ts}`, and every UI control gated by
`role === "admin"`.

Memory: the engine's worst case is 1,233 bytes under the 1 MiB ceiling after spec 075 (D23); the
seven more accounts (about 450 to 1,000 bytes each) do not fit in RAM, so they are never held, as
the impacts and the widgets (D98, D105).

## Goals

1. Up to 8 accounts on the box: the first one (today's account) and up to 7 more, each `admin`
   or `standard` (Sowel's two roles).
2. A `standard` user sees the whole home and operates it (orders, zone orders, modes on and off,
   recipe actions), changes their own name and password, and changes nothing else; the API
   refuses it, the interface hides it, as Sowel does.
3. The administrator manages the accounts on Sowel's Users page; everyone has Sowel's My account
   page (profile, password).

## Out of scope

- A password reset by an administrator (Sowel has none): an administrator deletes the account
  and makes it again; the factory reset stays the last resort for the first account.
- The language and theme picker (`PreferencesSection`): the next feature; this spec serves
  `PUT /me/preferences` already, as Sowel's allow-list has it.
- Sowel's notifications tab, two-factor authentication, API tokens, shared access.
- The accounts in the backup (the account is not in it today, D56's reasoning: a restore keeps
  the box's own accounts).
- More than 8 sessions (memory): the 8 are shared by every account.

## Requirements

### R1: Accounts

The first account stays in `auth.json`, unchanged in shape (a rollback reads it as before); it
is always `admin` and `enabled`. The other accounts live in `users.json`: `{"version":1,
"owner": <the first account's id>, "users": [...]}`, each entry Sowel's `User` fields but
`lastLoginAt`, plus a `password` record as `auth.json`'s. A `users.json` whose `owner` is not the
first account's id is ignored and removed at load (a factory reset by an older release, then a
new setup, must not bring old accounts back; as `sowel.json`, D91).

`users.json` is never held in RAM: a route or a login reads it (its size first, `read_capped`),
works and drops it; it goes through the program's `Storage` handle of D98 and D105 (`read_capped`,
`write`, `remove`; on the box, the job thread whose stack is in internal RAM), is written in the
request's own call (not by the saver), and a write is refused (409, as the impacts') while a
backup reads the files.

A `User` answer is Sowel's: `id`, `username`, `displayName`, `role` (`admin` or `standard`),
`preferences` (`{language}`), `enabled`, `lastLoginAt` (ISO or `null`; kept in RAM since the
start for every account, as the first account's today, never written: D47's flash budget; about
200 bytes for 8), `createdAt`.

Bounds (beside the code): 8 accounts in all; username and display name 1 to 64 characters, no
control character (the display name's rule gains this); password 8 to 128 characters (spec
029); `users.json` at most 4 KiB. A create whose file would pass 4 KiB answers 409 `Too many
users`, as a ninth account: 7 accounts of ordinary names fit (about 450 bytes each); 7 at the
longest names may not (decision D105). Usernames are unique across the two files
(case-sensitive, as the login).

A `users.json` that cannot be parsed, or past 4 KiB: logged once, no other account logs in (the
first still does), and every `/users` write answers 500 `Users file unreadable` so the file is
never overwritten; only the factory reset removes it. A file past the read cap (8 KiB) is not
read at all and is treated the same way, never taken for a missing one. The parser of `users.json`
ignores the fields it does not know (the file object, an entry, its preferences), so that a
rollback from a later release keeps the accounts; the next write drops them (`auth.json`'s parser
stays strict).

### R2: Sessions carry the account

A session holds its account's id and role (about 24 bytes more each, 8 sessions: under 200
bytes). The 8 sessions are shared by every account: a ninth login closes the oldest session,
whoever's it is (today's rule).

Login looks for the username in `auth.json`'s account, then in `users.json`; the password is
checked first (an unknown username still pays the dummy hash), then a disabled account answers
403 `Account disabled` (after the password, unlike Sowel's, so the answer does not tell a
stranger the name exists; D105); every login counts toward the 10 attempts a minute. After the
hash (phase 3), the account is looked up again: gone, with another role or another password
record than the one checked (a password changed meanwhile), the login answers 401 `Invalid
credentials`; disabled, 403 as it now stands.

A change of an account's role or `enabled`, its deletion, and its password change close every
session of that account and every live connection (`/ws`) opened with one of its tokens, which is
closed with 4001 within a second (Sowel's revocation, v1.92.0's `onSessionsRevoked`; `PUT
/me/password` keeps the new session it answers). A password change whose account was disabled or
deleted while it hashed is 401 and writes nothing. A refresh reads `users.json` only for its answer's `User`. Login, setup and refresh answer the
session's own `User` (`AuthTokens.user`), which is how the interface learns the role after a
reload. `GET /auth/status` is unchanged (`{setupRequired}`, as Sowel's).

### R3: The gate, Sowel's rule

After the token check, a `POST`, `PUT`, `PATCH` or `DELETE` of a `standard` session passes only
when it is on Sowel's allow-list, cut to the routes the box serves:
`POST /equipments/:id/orders/:alias`, `POST /zones/:id/orders/:orderKey`,
`POST /modes/:id/activate`, `/deactivate`, `/apply-to-zone/:zoneId`,
`POST /recipe-instances/:id/actions`, `PUT /me`, `PUT /me/preferences`, `PUT /me/password`,
`POST /auth/logout`; any other write answers 403 `{"error":"Admin access required"}`, before the
body is read. Reads are open to both roles, except:

- Sowel's admin-only reads the box serves: `/users` (every method), `/backup` (every method),
  `GET /settings`;
- Solite's own administration reads, admin-only by decision D105 (Sowel has no such routes):
  `GET /system/resources`, `GET /system/supervisor`, `GET /integrations/solite/permit-join`.

`GET /system/sowel` stays open, so everyone sees the "attached to Sowel" banner. Sowel's token
(the link, D91) keeps its rights. In safe mode, `/me` and `/users` writes answer 503 as every
other write but the account's (`/auth/*`) and the existing exceptions.

### R4: Routes

Sowel's, with Sowel's JSON and texts; unknown body fields are ignored (as Sowel's, and as spec
075's routes):

- `GET /api/v1/users` (admin): every account, the first one first, then by `createdAt`.
- `POST /api/v1/users` (admin): `{username, password, displayName, role?}` (`standard` by
  default); 201 the `User`; 409 `Username already exists`; 409 `Too many users`; 400 `Invalid
  field: <name>` past a bound. The hash runs outside the home's lock (spec 029's three phases);
  phase 3 checks the name's uniqueness and the count again.
- `PUT /api/v1/users/:id` (admin): `{displayName?, role?, enabled?}`; 200 the `User`; 404 `User
  not found`; 400 `Cannot disable your own account` (Sowel's, after the 404 and before the
  first account's rule: the first account disabling itself gets this text); 400 `Cannot remove the last admin` (Sowel's rule; never met on the box while the
  first account is an admin, kept for the contract); 400 `Cannot change the first account` when
  the first account's role or `enabled` would actually change (the same value is accepted).
- `DELETE /api/v1/users/:id` (admin): 204; 404 `User not found`; 400 `Cannot delete your own
  account` (checked first, as Sowel's); 400 `Cannot change the first account`.
- `GET /api/v1/me`: the session's `User`. `PUT /api/v1/me` `{displayName}`: the `User`.
  `PUT /api/v1/me/preferences` `{preferences: {language}}` (`fr` or `en`, else 400; other keys
  dropped): the `User`. `PUT /api/v1/me/password` `{currentPassword, newPassword}`: Sowel's
  `{success, accessToken, refreshToken, expiresIn, user}`; 401 `Current password is incorrect`;
  two hashes (about 2 to 2.8 s on the box), outside the lock; counts toward the attempts.

For the first account, `/me` and `PUT /me/password` write `auth.json` through the saver, as its
setup does today; for the others they write `users.json`.

### R5: Factory reset, attached to Sowel

The factory reset deletes `users.json` with the rest. Attached to Sowel (D91): the interface's
client keeps refusing configuration writes for every account, `/users` writes included; `PUT
/me`, `/me/preferences` and `/me/password` join `WRITABLE_WHILE_ATTACHED` (a person's own
account is not the home's configuration); the API keeps every administrator's writes.

### R6: Interface, Sowel's

- **Users page** (`#/users`): Sowel's `UsersPage` with `UserManagementSection`, the System group
  of Administration, `Users` icon, admin only: the inline create form (username, display name,
  password, role), the rows (display name, `@username`, the role select, the enabled pill, the
  trash with `window.confirm`), the own row's controls disabled; cut: the MFA reset and shared
  access; the first account's row has its role and enabled controls disabled and no trash. The
  forms check 8 characters, with Sowel's text and the number 8.
- **My account** (`#/settings`): Sowel's `SettingsPage` reached from Sowel's Settings entry at the
  bottom of the sidebar, with two tabs, Profile (`ProfileSection`: username and role read only,
  the display name editable) and Security (`ChangePasswordSection`); no Notifications tab. The
  redirect of `#/settings` to `#/house` or `#/version` (spec 073) is replaced by Sowel's
  `legacySettingsTarget`: `?tab=` of an old link goes to Sowel's target for an admin, to My
  account for a standard user.
- **A standard user**, mapped to Sowel's gating:
  - Sidebar: on a desktop the whole Administration block is hidden (Sowel's sidebar wraps it in
    `isAdmin`); the phone's drawer lists Topology and Equipments (Sowel's `adminOnly: false`) as
    plain links, with no Administration title or caption, as Sowel's drawer; no Administration or
    Version dot, no update pill in the top bar. The update failure's reason is shown to
    administrators only (Sowel's `showReason`).
  - Sowel's `AdminRoute` sends `#/house`, `#/devices` and a device's page, `#/discovery`,
    `#/plugins`, `#/sowel`, `#/version`, `#/resources`, `#/backup`, `#/users` to `#/dashboard`.
  - Dashboard: no Edit, no "Edit the dashboard", no Add in the empty state, the non-admin empty
    text.
  - Zone page: no "+" in the Equipments panel; no Modes slice (its modes out of the count); no
    recipe "+" or "Add a recipe"; a recipe row without its Settings button and enable switch; the
    journal and the pills stay; the Global commands stay.
  - Modes page: no "Add mode", no pencil; the switches stay.
  - Topology: nothing hidden (Sowel's zones page has no admin gate: the server refuses the
    writes).
  - Equipments: no create button; on an equipment's page no Edit and no Configuration card
    (enabled, bindings, delete); its controls stay.
  - The interface stops the admin reads it makes at start and on every reconnection for a
    standard user (the pairing state, the resources, the supervisor, the plugins' updates), as
    Sowel's `usePluginUpdates(isAdmin)`.
  - The top bar's home name: `GET /settings` is admin-only, so a standard user sees Sowel's
    fallback (`nav.maison`, "Maison"), as Sowel.
- Budget: the Users page and My account in the first load if they add under 8 KB gzip together,
  else in a lazy chunk; measured and written in `docs/design-system.md`.

## Living spec delta

### docs/living-spec/README.md

- Changed, the account: one account → up to 8, the first in `auth.json`, the others in
  `users.json`, two roles, sessions carrying the account, `Account disabled`.
- New: the standard user's rights (R3), the `/users` and `/me` routes (R4), safe mode's answer.
- New: the Users page, My account, what a standard user sees (R6).
- Changed: the sidebar (Users in System; Settings at the bottom), the `#/settings` redirect, the
  factory reset (`users.json`), attached to Sowel (`/me` writes allowed), the backup (the accounts
  are not in it) and the restore (keeps the box's accounts).

### Other docs

- `docs/sowel-subset.md`: the routes, `User` and `UserRole`; the sentences "no `/me`, no
  `/users`" and "the admin / standard split has no meaning" rewritten; the D105 deviations.
- `docs/architecture.md` (Authentication block), `docs/memory-budget.md` (accounts, sessions).

### No longer true

Search: `one account`, `the box has one account`, `no Settings or My account entry`,
`everyone is an administrator`, `adminOnly`, `role`, `/me`, `/users`, `standard` in `docs/`,
`README.md`, `CLAUDE.md`, `.claude/`, `ui/src` comments.

## Acceptance criteria

- [x] The administrator creates a standard user and a second administrator on the Users page.
- [x] The standard user logs in, switches a light, moves a shutter, turns a mode on, runs a
      recipe action.
- [x] Each control of R6's standard-user list is hidden (one test each); an admin address sends
      them to the dashboard.
- [x] Any other write of the standard user is 403 `Admin access required`; the admin reads of R3
      are 403.
- [x] A disabled user cannot log in (403 `Account disabled`) and their next request is 401; a role
      change ends their sessions; a refresh answers the session's own `User`.
- [x] The first account cannot be demoted, disabled or deleted; deleting one's own account is 400;
      a ninth account is refused.
- [x] Everyone changes their own name and password on My account.
- [x] A corrupt `users.json` refuses the `/users` writes and keeps the first account working.
- [x] The worst case passes under the unchanged ceiling with 8 accounts (the file at its cap) and
      8 sessions.
- [x] The factory reset removes every account; a `users.json` of another first account is dropped.

## Edge cases

- `users.json` missing: only the first account.
- A username of the first account reused: 409 `Username already exists`.
- Two creates at once: phase 3 checks again; the second may answer 409.
- A user deleted while logged in: their sessions closed, next request 401.
- A ninth login: the oldest session closes, the first account's included.
- Two hashes at once: the second waits as today (one hash at a time on the box).

## Sowel contract

Mirrors `User`, `UserRole`, `UserPreferences` (language only), the `/users` and `/me` routes, the
allow-list and `Admin access required`. Divergences (decision D105): 8 accounts and 409 `Too many
users`, the 4 KiB file, the first account fixed, `Account disabled` after the password, the
password bounds (8 to 128, Sowel's 6), preferences limited to `language`, Solite's own admin
reads, `/me` writes allowed while attached.

## Decided in autonomy

- Sowel's role names on the wire (`admin`, `standard`); the roadmap's "user" is `standard`.
- No admin password reset (Sowel has none): delete and make again.
- Users in a file, not in RAM (1.2 KB left); `lastLoginAt` in RAM since the start.
- The first account fixed as the way back, rather than Sowel's last-admin rule alone.
- 8 sessions kept for all accounts (memory).
- `GET /system/sowel` open, so the banner shows for everyone.

## How the user will check it

On the Mac (`cargo run -p solite-host -- --sim scenarios/dashboard.json --serve`, after
`scripts/demo-dashboard.sh`): the administrator makes "Léa", standard; in another browser Léa
logs in, switches a light from the dashboard, turns night mode on, finds no Edit and no
Administration block (as Sowel's desktop sidebar), changes her password; the administrator
disables her and her next request logs her out. Screenshots of the Users page and My account,
Hybrid and Dark.

### Result (2026-11-30, on the Mac, the user away: run in autonomy)

The host served spec 075's demo data (`--sim scenarios/dashboard.json --serve 8091`). Through the
API: the administrator made "Léa" (201, `standard`) and "Paul" (201, `admin`); Léa logged in (200,
her `User` with `standard`), switched the relay light off (200), was refused a zone (403 `Admin
access required`), `GET /users` and `GET /settings` (403), read `GET /system/sowel` (200) and
renamed herself (`PUT /me`, 200); deleting one's own account answered 400 `Cannot delete your own
account`, disabling it 400 `Cannot disable your own account`. Disabled by the administrator (200),
Léa's next request and her refresh answered 401; her login answered 403 `Account disabled` with
her password, 401 with a wrong one; enabled again (200). Playwright screenshots: the Users page
(Hybrid, Dark: the three accounts, the first account's controls off), My account (Profile,
Security), Léa's dashboard, her room (no "+", no Behaviours editing, the Global commands there,
the light off), her phone, and `#/house` sending her to `#/dashboard`. Nine logins in a row closed
the oldest session (the shared bound of 8), and the eleventh login in a minute answered 429, as
specified. The box was not flashed (no explicit yes).
