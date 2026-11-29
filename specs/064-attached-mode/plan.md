# Plan: Spec 064

One pull request.

## Steps
- [x] 1. Living spec: the section, the routes table, `docs/sowel-subset.md`, D91.
- [x] 2. Core: `auth/sowel.rs`, `sowel.json`, the saver, the home's operations, the gate, the four routes.
- [x] 3. Interface: the card, the banner, the read-only client, the messages, the tests.
- [x] 4. Docs: architecture, roadmap, specs index.
- [ ] 5. `sh scripts/validate.sh` (QEMU included, once, by the session).
- [ ] 6. On the box (the user): attach through the interface and a script (`curl`), detach, restart
      while attached.

## Test plan
| Module | Scenario | Expected |
| --- | --- | --- |
| core pairing | the admin asks for a code | 201, 6 digits, `expiresAt` 5 minutes on; 401 without a token |
| core pairing | a second code | replaces the first (the first is 401) |
| core pairing | the right code | 201 `swl_` + 64 hex; the token opens the API, writes; the code is spent |
| core pairing | wrong, ended, absent code | the same 401; the last millisecond is still valid |
| core pairing | bad body, wrong content type, wrong method | 400, 415, 405; the code is not spent |
| core rate limit | 11 attempts in a minute | 429; the login still works; answers again a minute later |
| core attached | status, detach, detach when free, attach again | as R3; the token is 401 after the detach |
| core attached | a second code or pairing, no account | 409, 403 |
| core attached | the admin's session keeps writing | 201 on a zone |
| core file | the link written in `sowel.json`, hashed, read back after a restart; a detach writes again | the token never in a file; `auth.json` has no link; the token opens the restarted home |
| core file | an `auth.json` from before 064; a missing, corrupt, bad-hash, empty-name, unknown-field or accountless `sowel.json` | loads; not attached; the start never fails |
| core reset | factory reset | no link, `sowel.json` written empty; the token is 403 `Setup required` |
| ui card | ask, show, count down, end; poll until Sowel used it | as R4 |
| ui card | detach with Cancel and with confirm | one DELETE; the card flips |
| ui client | writes while attached | refused with the interface's text; orders, actions, restart pass; detached passes |
| ui banner | free, attached | nothing, the name and address |
| host ws | a socket opened with Sowel's token, then a detach | closed 4001 `Invalid token`; the admin's page stays; the token opens no new socket |
| core live | attach, detach | `system.sowel.changed` to a `system` client; Sowel's clients asked to close, others not |
| core file | a link of another account | dropped, `sowel.json` emptied |
| ui live | the event, an open page | read-only on attach, editable on detach |
| contract | `sowel_contract.rs` | four Deviations rows with D91 |
| memory | `memory_worst_case_checks.rs` | the two new bounds are listed in the header |
