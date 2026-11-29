# Spec 064: attached to Sowel, the box's side (a pairing code, a Sowel token, a read-only interface)

Written on 2026-11-29 from the roadmap's milestone G ("Link with Sowel: the design", "On the box's
side"). Every decision below was taken without the user (asleep) and is written with its reason;
the session confirms them at the demo. Sowel files read: `src/auth/auth-service.ts` and
`src/auth/auth-middleware.ts` (API tokens: `swl_` and 64 hex characters, a hash stored,
`Authorization: Bearer`), `src/api/routes/me.ts` (`/me/tokens`), `src/shared/types.ts` (`ApiToken`).
Sowel has no mDNS code (no browsing of `_solite._tcp` or anything else): Sowel's part is Sowel's
issues (roadmap), not this spec's.

## Context
Milestone G makes the box an annex of a Sowel: Sowel is the master, reads the box's topology and
orders it through the box's own API, and the box's page reads only. The box needs to know nothing
of Sowel beyond the pairing. Today the box has one account and its sessions (D47), no other way in.

## Goals
- An admin asks the box for a short code; Sowel posts it and gets a dedicated token, long-lived,
  revocable from the box, stored hashed.
- While a token exists the box is "attached to Sowel" (the interface says to which); its interface
  reads only, with a Detach that revokes the token.

## Out of scope
- **mDNS** (decision, R5): not in this spec.
- Sowel's side: the attach form, the graft of zones, the mirrored equipments, the live stream
  client, the recipe placement (Sowel issues in the roadmap).
- Several Sowels on one box; a token with a scope or an end date; TLS (roadmap "Open").
- Making the API refuse the box's own admin while attached (R4).

## Requirements
### R1: the pairing code
- `POST /api/v1/system/sowel/pairing-code` (behind the gate, empty body or `{}`) answers 201
  `{code, expiresAt}`: 6 digits (`000000` to `999999`), valid 5 minutes, kept in RAM. One at a
  time: a new request replaces the code before. 409 `Already attached to Sowel` while attached.
  Why 6 digits: typed once by a person, 10^6 values against 10 attempts a minute for 5 minutes
  (50 guesses: 5 in 100 000).
- `POST /api/v1/system/sowel/pair` (no token) takes `{code, name, url?}`. A right, live code: the
  code is spent and the answer is 201 `{token, name, version}` (`name`: the box's name on the
  network, `version`: the running version). Wrong, ended, spent or absent code: the same 401
  `Invalid pairing code`. 400 for a missing or unknown field, a `name` out of 1 to 64 characters, a
  `url` out of 1 to 128, a control character; 403 `Setup required` without an account; 409 while
  attached; 415 and 413 as the other public routes.
- The attempts are rate limited as the login is: 10 a minute, then 429 `Rate limit exceeded,
  retry in 1 minute`, in a window of their own (a guess never locks the admin out, the login never
  eats the pairing's attempts). Every attempt that reaches the check counts.

### R2: the token
- `swl_` and 64 lowercase hexadecimal characters (256 random bits), Sowel's own API tokens' shape.
  Given once. No end date; revoked by a detach or a factory reset.
- The box keeps its SHA-256 in a file of its own, `sowel.json` (`tokenHash`, `name`, `url`,
  `attachedAt`), written as the other files are. **`auth.json` keeps exactly its previous shape**,
  so an older build never meets the link: after a rollback the box works, simply detached (the
  token is not read, Sowel gets 401). A missing, unreadable or invalid `sowel.json` means "not
  attached", logged, never a failure to start. The file is **not in the `/backup` archive**: a
  restore on another box must not carry the token (a restore leaves the box's own link as it is).
  A factory reset empties it (`{"version":1}`: the saver cannot remove a text file; the link is
  gone). Why not PBKDF2: 256 random bits cannot be guessed, and the check runs on every request.
- It opens the gate as an access token does (the API and `/ws`). One link at most.

### R3: the state and the detach
- `GET /api/v1/system/sowel` (gate) answers `{attached, name, url, attachedAt}`.
  `DELETE /api/v1/system/sowel` (gate; the admin or Sowel's own token) revokes the token and
  forgets the link, 204; 404 `Not attached to Sowel` when it is not. A code not yet used goes too.
- A detach closes at once every live `/ws` connection opened with the token (4001 `Invalid
  token`, within a second, host and box); other connections stay. Attach and detach emit
  `system.sowel.changed` `{attached}` on the `system` topic (Solite's own event), so an open page
  turns read-only or editable. `sowel.json` carries the `accountId` it was made under; a link whose
  account is not the home's is dropped, the file emptied, logged (a reset made by an older build
  after a rollback, then a new setup).
- The four routes and the event are Solite's own: `docs/sowel-subset.md` Deviations, decision D91.

### R4: the interface reads only while attached
- The Settings page gets a "Link with Sowel" card: not attached, "Attach to Sowel" shows the code
  and its remaining time (and "New code"; the card reads the link every 3 s to see that Sowel used
  it); attached, it names the Sowel, its address and date and offers "Detach" with a confirmation.
- A banner under the top bar says "Attached to <name>: this page reads only" with a link to the
  card.
- The interface's API client refuses, with the interface's own text, every request but GET that is
  not: the login routes, an order (`POST /equipments/:id/orders/:alias`), a recipe action, the
  detach, the update, its check and the restart. So create, edit, delete, modes, pairing, recipe
  install and instances, settings, backup restore and the factory reset are refused; orders stay
  (a light is operated, not configured).
- **The API keeps accepting the box's own admin session.** Why: a box whose Sowel was lost or
  reinstalled must stay recoverable by a script and by the detach; the read-only rule serves the
  user ("Sowel is the master"), not a security boundary; Sowel's token can be revoked from the box
  in any case. After a link loss Sowel's configuration wins by Sowel's own reading, not by the
  box's refusal.

### R5: mDNS is left out
- ESP-IDF's `mdns` component is a managed component fetched at build time; its flash, internal RAM
  and the 1 MiB engine ceiling are unmeasured, and this change cannot be built or run on the box
  here. The address path works (the admin gives Sowel the box's address). A later spec adds it
  with its measure; its roadmap line stays.

## Acceptance
- `cargo test -p solite-core --features script-recipes --test sowel_link` and the Vitest file
  `SowelCard.test.tsx` pass; `sh scripts/validate.sh --changed` is green.

## Living spec delta
- New section "Attaches to Sowel"; a row in the routes table; `docs/sowel-subset.md` and D91.

Box (2026-11-29, release 0.7.0 over the air from 0.6.0): a pairing code made (201, its expiry);
a wrong code refused (401); the right one paired (201, the box's name `solite-b5a42c` and version);
the state attached; the Sowel token reads `/equipments` (200); a detach (204) and the same token is
refused at once (401); the state detached. The internal RAM's lowest unchanged (90 KB), the
devices' data arrive. The live stream's closing on a detach is covered by the host's tests (the
box's run had no WebSocket client). Spec 064 is done.
