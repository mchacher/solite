# Spec 100: The link with Sowel, increment 110a: attached, the box stays editable and Sowel's token operates

First box increment of the design [spec 110](../110-sowel-link/spec.md) (approved by the user on
2026-12-01; nothing of it built until this one), as spec 090 built increment 086a of design spec
086. Its R1 and R2 and its living spec delta are copied here and **checked on 2026-12-02 against
today's code** (`crates/core/src/api/users.rs` `standard_refusal`, `crates/core/src/api/mod.rs`
(the gate, line 477), `crates/core/src/home/auth_ops.rs:155`, `crates/core/tests/{sowel_link,users}.rs`,
`ui/src/api/client.ts`, `ui/src/store/useSowel.ts`, `ui/src/components/settings/SowelCard.tsx`,
`ui/src/components/layout/AttachedBanner.tsx`, `ui/src/pages/DashboardPage.tsx`, `ui/src/App.tsx`)
and against Sowel's side for the contract only (Sowel's spec 230, branch `docs/solite-annex-specs`,
read on 2026-12-02 through `git show`: what Sowel calls on the box). Nothing is changed in Sowel.
110b (mDNS) is not in this spec.

## Context

Spec 064 made the box an annex that Sowel masters: while a token exists the box's interface reads
only, enforced in the interface's client, while the API keeps accepting the administrator's session
(D91). The user's decisions of 2026-12-01 (spec 110) turn it round: the box owns its annex and is
edited on the box, attached or not; Sowel shows, orders and uses what the box has. Two things on
the box follow, and they are this spec:

1. **The interface must not read only while attached.** Otherwise "pair a sensor and pick the room,
   it proposes a relevant recipe" (the true north) needs a detach first.
2. **Sowel's token must stop being an administrator's.** Today `standard_refusal` returns `None`
   for `Identity::Sowel`: the token can delete a zone, restore a backup, reset the box. The token
   travels in clear on the local network (no TLS), and Sowel will configure nothing.

The address Sowel needs (the one thing the user would otherwise look for, mDNS being left out)
is shown on the card with the code.

## Goals

1. Attached, every page of the interface behaves as detached: no banner, no refused write.
2. Sowel's token has the rights of a `standard` session plus its own detach, and nothing else.
3. The card says what the link is, and shows the address to type in Sowel with the pairing code.
4. No new route, no new event, no new file: `sowel.json` keeps its shape (spec 110, R3).

## Out of scope

- Sowel's side (spec 230, in Sowel's repository), mDNS (110b), a seat kept for Sowel on `/ws`
  (weighed and left out in spec 110's edge cases), a top-bar link indicator (decided below).
- Any route added to the token's list (a later increment that needs one, as spec 086's tariff,
  adds it by name in its own spec).
- A change to the box's own accounts, roles, sessions or the pairing code, token, `sowel.json`.
- Making Sowel's modes switch the box's modes (spec 110, decision 4; roadmap inbox).

## Requirements

### R1: attached, the interface is unchanged

- Removed from the interface: the refusal of writes of the API client (`readOnly`, `setReadOnly`,
  `WRITABLE_WHILE_ATTACHED`, the `AttachedError` class, and its case in `lib/api-error.ts`), the
  banner under the top bar (`AttachedBanner.tsx` and its use in `App.tsx`), the store's call that
  sets the flag (`useSowel`), and the dashboard's `canEdit` dependence on the link (it is `isAdmin`
  alone). Every page behaves attached as it does detached, for both roles.
- The i18n keys `attached.title`, `attached.readOnly`, `attached.banner`, `attached.manage` are
  removed (English and French); the card's keys change (R2).
- `useSowel` keeps `link`, `fetch` and `detach` (the card's state); `useLive` still refetches it on
  `system.sowel.changed`, so the card follows an attach made from Sowel's side.
- The API is unchanged for the box's own accounts (the interface never was the boundary).

### R2: the card says what the link is and gives the address

- Texts (English as written here, to approve; the French is translated in the build, same meaning): not attached, "Sowel shows and operates this box's
  equipments. They are set here. Ask for a code, then type the code and this address in your
  Sowel." Attached, the same first sentences, then the Sowel's name, its address and the date as
  today, and "Detach" with its confirmation, whose text no longer says that the page "can be edited
  again" (it always can): "Sowel's access is revoked. Sowel must be attached again with a new code."
  The address's label (one new key): "Address to type in Sowel".
- While a code is shown (with its remaining time), the card shows the address under it:
  `window.location.origin` of the page (`http://<host>` or `http://<host>:<port>`), as the browser
  has it, selectable text. By construction one the box's `Host` rule accepted (the page passed it).
  Nothing is asked of the box for it; the box's `GET /system/sowel` is unchanged.
- Attached, the address shown is the one Sowel recorded (`url`, as today), unchanged.

### R3: Sowel's token is a standard session plus its own detach

- In `standard_refusal` (`crates/core/src/api/users.rs`), `Identity::Sowel` no longer returns at
  once. It goes through the standard allow-list as a `standard` account does: a write passes only
  for an equipment's order, a zone's order, a mode switched on or off or applied to a zone, a
  recipe action, the `/me` routes and the logout; any other write is 403 `Admin access required`
  before any body is read. **Plus** `DELETE /api/v1/system/sowel` for Sowel's token only: a
  standard account's and an administrator's detach are as before (the administrator's passes
  everywhere; the standard account's stays refused).
- The reads a standard session is refused stay refused for the token: `/users`, `/backup`,
  `GET /settings`, `GET /system/resources`, `GET /system/supervisor`, the pairing window's `GET`.
  Every other read passes. `GET /system/sowel` and `GET /api/v1/health` (public, richer with a live
  token) and `/ws` are as before.
- The `/me` routes answer the token as today (401 `Not authenticated`: no account behind it); the
  allow-list lets the request reach them, the handler refuses.
- Nothing else moves: the token's check, its closing on a detach (close 4001), the rate limit, the
  4 requests and 2 orders at once, the safe-mode answers (reads yes, orders 503).
- The comment of `standard_refusal` is rewritten ("An administrator is never refused here; Sowel's
  token is a standard session plus its detach").

### R4: what Sowel calls (contract check, no new route)

Sowel's spec 230 calls: `POST /system/sowel/pair`, `GET /health`, `GET /devices`, `/zones`,
`/equipments`, `/recipes`, `/recipe-instances`, `/modes`, `/ws`, `POST /equipments/:id/orders/:alias`,
`DELETE /system/sowel` (read 2026-12-02). Every one passes the token after R3, and the box guards
that with a test of its own (plan.md). A route Sowel turns out to need that R3 refuses is a spec of
the box, never assumed (spec 110, R3).

## Decided in autonomy

The user is asleep: each choice below is recorded; the demo confirms it.

1. **The banner goes, with no replacement.** Spec 110's open question 1 offered a discreet mark in
   the top bar; its proposal was the card alone. Chosen: the card alone. Why: fewer parts, nothing
   to maintain, the card is where the link is managed; a mark costs a store read on every page for
   a fact that no longer changes what the page does. Reversible by a later increment.
2. **Sowel's detach is one extra arm in the gate, not a role.** `Identity::Sowel` stays one
   identity; the gate treats it as a standard account except for `DELETE /system/sowel`. Why: no
   third role, no list to keep in step with Sowel's allow-list (spec 110, open question 2).
3. **Mode switches stay allowed to the token** (the standard list as it is, spec 110's open
   question 2): Sowel does not use them; the token is exactly a standard session so there is no
   list of its own.
4. **The address is the page's origin, computed in the browser**, not served by the box. Why: it is
   the address that works for the person reading (the box can know its IP but not the name or port
   the person used), it needs no route, and the box's `Host` rule accepted it. On the Mac host it
   reads `http://localhost:8080`, which is for the demo and is not a private IPv4: a real Sowel
   would be given the Mac's address; the card shows what the page was opened with, and says so
   nowhere (no special case for the host).
5. **No confirmation or warning on the card about editing while attached.** The box is the owner;
   Sowel reads again on its structure events.
6. **The decision is D125**, which replaces (as a replacement, the records are not edited) D91's
   "Attached" bullet (the interface reads only, the API keeps the administrator's writes by
   convention) and its "Sowel is the master by convention", D104's "Attached to Sowel" bullet (the
   guard stays in the client) and D105's "Attached to Sowel" bullet (the client lets `/me`
   through). The pairing, the token's shape, `sowel.json`, the revocation and the event stand.
   D121 to D124 belong to specs 096 to 099 built in parallel (the file ends at D120 today): the build checks the next free number at the merge and, if D125 is taken, renumbers it in `decisions.md`, the living spec, `docs/sowel-subset.md` and this spec together.
7. **Old tests are turned, not deleted**: the two that assert the token's old rights
   (`sowel_link.rs` `the_right_code_gives_a_token_that_opens_the_api_and_is_spent`, which makes a
   zone with the token; `users.rs` `sowels_token_keeps_its_rights_and_has_no_account`, which reads
   `/users` and makes a zone) are rewritten to the new rights.
8. **`docs/roadmap.html` is not edited by this spec** (it is edited on `main`, alone; the row
   "Attach to Sowel", "the box's pages then read only", is a past row that the roadmap review after
   the merge reads again).

## Living spec delta

Applied first in the build. `docs/living-spec/README.md` throughout (line numbers of `518137f`).

### docs/living-spec/README.md

- Changed, "Attaches to Sowel" (line 737): "Sowel is then its master and the box's own interface
  reads only (decision D91)" → the box stays the owner of its annex and its interface is unchanged
  while attached; Sowel shows and operates it (decision D125, which replaces D91's read-only part).
  "The box needs to know nothing of Sowel but the pairing" stays.
- Changed, same section, "The token opens the API and `/ws` as an access token does" (line 751):
  the token opens `/ws` and the API with the rights of a `standard` session (Sowel's own allow-list
  of spec 077) plus its own detach (`DELETE /system/sowel`); every other write is 403 `Admin access
  required`, and the reads a standard session is refused stay refused.
  "which turns an open page read-only or editable without a reload" (line 755) → "which makes an
  open page's card follow an attach made from Sowel's side".
- Changed, same section, "The box's own admin keeps its writes through the API" (lines 766-767:
  "only the interface reads only, so a box whose Sowel is gone stays recoverable by a script") →
  removed: nothing reads only; the administrator's writes are the API's as ever.
- Changed, same section, "The interface" (lines 768-774): the banner, the refusal of every write but
  the orders and the text "This box is attached to Sowel: change it there, or detach it first"
  removed; the card's text and the address shown with the code (R2).
- Changed, "What a standard user may do" (lines 678-679): "`GET /system/sowel` stays open, so
  everyone sees the link's banner. Sowel's own token keeps its rights." → "so everyone sees the
  link's card. Sowel's own token has this list too, plus the detach of its own link."
- Changed, the dashboard (line 1816): "Attached to Sowel the page has no edit button; its tiles
  still act." → removed.
- Changed, the specs table's row 075 (line 3001): "the zone orders allowed while attached" is the
  past change's own summary; kept as a record of spec 075, a new row 100 added to the table.
  (The table is a record by spec, not a statement of today; the sentence is left and row 100 says
  the change.)
- New, the specs table: a row 100 for this spec.
- Changed, "Attaches to Sowel", the last bullet "mDNS is not announced: Sowel is given the box's
  address" → "...: the card shows the address to type in Sowel with the code".

### No longer true

Found by searching `attached`, `read-only`, `reads only`, `read only`, `master`, `banner` in `docs/`,
`CLAUDE.md`, `README.md`, `.claude/`, `crates/` and `ui/src/` on 2026-12-02 (line numbers of
`518137f`):

- `docs/living-spec/README.md`: the sentences above (lines 678, 737, 751, 755, 766-774, 1816).
- `docs/sowel-subset.md`: line 412 "`PUT /me`, `/me/preferences` and `/me/password` are accepted
  while attached to Sowel (an account is not the home's configuration)" → "...are open to every
  account"; line 461 "The API keeps the administrator's writes while attached to Sowel (D91): the
  interface's client refuses them." → removed. Lines 104 and 191 (the event and the route) stand;
  no name changes.
- `docs/decisions.md`: D125 added; D91, D104 and D105 get no edit (records); the index of decisions,
  if the file has one, lists D125 as superseding their attached bullets.
- `docs/specs-index.md`, row 064 ("a read-only interface" if it says so): it records spec 064 as
  built; left as it is. A row for 100 is added.
- `crates/core/src/api/users.rs`: the comment of `standard_refusal` ("Sowel's token are never
  refused here"), the module's header line if it names the token's rights.
- `ui/src/store/useSowel.ts` header comment ("While it is, the interface reads only"),
  `ui/src/api/client.ts` (the `readOnly` block and its comment), `ui/src/pages/DashboardPage.tsx`
  header (line 5) and its `canEdit` comment (line 45), `ui/src/components/layout/AttachedBanner.tsx`
  (removed), `ui/src/lib/api-error.ts` header: rewritten or removed by the build.
- `docs/roadmap.html`, the row "Attach to Sowel" ("the box's pages then read only"): left to the
  roadmap review on `main` (Decided in autonomy, 8). `docs/release-notes.md` line 60: a past
  release's note, left as it is; this change's release says it.
- `docs/architecture.md` line 59 (Interface row): it names the banners under the top bar,
  `AttachedBanner` of `store/useSowel.ts` among them → rewritten without it (`SafeModeBanner` stays).
  `scripts/check-docs.sh` does not catch it.
- `docs/design-system.md`: searched, nothing about the attached state (the matches are the boot
  line's banner and the safe-mode banner).

## Acceptance criteria

- [ ] Attached, an administrator opens the pairing window, makes an equipment and a zone, and
      installs a recipe from the interface; no banner is shown on any page.
- [ ] Attached, an administrator edits the dashboard's tiles (the Edit button is there).
- [ ] With Sowel's token: the lists are read (devices, zones, equipments, recipes,
      recipe-instances, modes, health), a light is ordered, a zone order is accepted; a zone's
      deletion, a creation, a setting, a backup restore, the factory reset and the pairing window
      answer 403 `Admin access required`; `GET /users`, `/backup` and `/settings` answer 403.
- [ ] With Sowel's token, `DELETE /system/sowel` answers 204 and the token is refused (401) at
      once after.
- [ ] A session of the local administrator is unchanged while attached; a session of a standard
      account is unchanged (its own `DELETE /system/sowel` is still 403).
- [ ] The card shows the page's address with the code, and the new text; the detach works.
- [ ] A detached box refuses the old token (401).
- [ ] `sh scripts/validate.sh --pre-merge` is green.

## Edge cases

- **A box attached before this build, then updated**: `sowel.json` is read as before; the token's
  rights narrow at the update (reads and orders still pass, a zone deletion is 403).
- **A rollback to a build before 110a**: the token is an administrator's again and the interface
  reads only again (spec 064's build). Nothing is lost; recorded in D125.
- **A token that is a stolen copy**: it can read the home, operate equipments (a light, a shutter,
  a gate if the home has one), run a recipe action, switch a mode, and detach the box's link. It
  cannot configure, delete, restore, reset, read the users or the backup (security review below).
- **Two writers at once** (a person on the box editing, Sowel ordering): the box's 2 orders at once
  and 4 requests at once are shared as before (503 `Busy`); Sowel sends the request again once.
- **A zone or equipment deleted on the box while attached**: Sowel's mirror is Sowel's spec; the box
  sends its structure events as it does detached (no new event).
- **Sowel's own detach while a page is open**: `system.sowel.changed` makes the card show "not
  attached"; nothing else on the page moves (no flag to turn).
- **The page opened by the box's name or an address other than its own** (a hostname the `Host`
  rule accepts): the card shows what the page was opened with.
- **A standard account that opens the card**: it sees the card as before (`GET /system/sowel` is
  open to every role); its "Attach" and "Detach" are refused by the gate (403), shown as the card's
  error text, as today.
- **A recipe action, a mode, an order from the token in safe mode**: 503 as for any session (D58).

## Security review points

The token's rights are narrowed from today's code (an administrator's) and widened from "read-only
Sowel" that spec 064's text implied. Points for the review, to be checked in `code-reviewer` (Opus,
the change is critical for isolation):

1. **Orders reach physical things.** The token can order any equipment: a light, a heater, a
   water valve, a gate or a door's motor if the home has one. A stolen token (sniffed in clear on
   the LAN, leaked from Sowel's database) does that from the network. Bound: the same-network
   exposure of the box, the box's own rules per equipment (a ventilation's relays never together),
   the 2 orders at once; revocation by the card's Detach. TLS stays out of scope (spec 110).
2. **Recipe actions and modes.** `POST /recipe-instances/:id/actions` and the mode routes run code
   already installed on the box and change its automation state. They cannot install, edit or
   delete a recipe or a mode. A mode switch can change what the box's recipes do (an "Away" mode):
   kept, Sowel does not call it (Decided in autonomy 3).
3. **The self-detach is a denial of service by a stolen token.** It ends the link, and Sowel gets
   401. Accepted: the administrator attaches again; nothing is lost. In safe mode the detach is
   503 `Safe mode: the engine is stopped` (`safe_mode_refusal` runs after the gate and refuses every
   non-GET, as for the administrator today): the link is kept, a stolen token cannot detach then.
4. **The gate's order.** The refusal happens after the token check and before any body is read, as
   for a standard session. The new arm must not skip it: a test sends a body on a refused route and
   expects 403 without a 400/413/415 first.
5. **No new identity, no widening by path trick.** The match is on the segments after
   `/api/v1`, query and fragment cut (as for a standard account); `DELETE /system/sowel/` with a
   trailing slash, `POST /system/sowel/pairing-code` and `DELETE` of another `system` path are
   refused (403). `POST /system/sowel/pair` is public and answered before the gate (409 while
   attached): the token gains nothing there.
6. **A standard account never gets the detach.** The extra arm is for `Identity::Sowel` only; a
   test with a standard session keeps the 403.
7. **The interface no longer says "attached".** The interface was never a boundary; removing its
   refusal changes nothing a script could not do. The risk is a person editing what Sowel mirrors:
   Sowel reads again on structure events (spec 110); no risk to the box.
8. **Rollback.** An older build gives the token administrator rights again: noted, as a release
   note line for 110a.

## Sowel contract

No type, field, event or route is added: the link uses Sowel's own API as the box serves it
(`docs/sowel-subset.md`), and the four routes and the event of D91, which are Solite's. 110a
narrows a right. The standard allow-list mirrors Sowel's `STANDARD_WRITE_ALLOWLIST` as spec 077
did (`src/api/` of the Sowel repository); the token's detach is Solite's own route
(`DELETE /system/sowel`, deviation of D91). Sowel's spec 230 calls only the routes in R4.

## How the user will check it

On the Mac: `cargo run -p solite-host -- --sim scenarios/garage.json --serve --speed 10`, then
`cd ui && npm run dev`.

0. For the address, serve the built interface from the host (`cargo run ... --serve`, :8080): under `npm run dev` the page is on :5173 (Vite) and the card would show that port, which is not the box's. The other steps may use either.
1. Log in as the administrator, Settings, "Link with Sowel": "Attach to Sowel" shows the code, its
   remaining time and the page's address (screenshot).
2. `curl` plays Sowel: post the code to `/api/v1/system/sowel/pair` with `{"code", "name"}`, keep
   the token. The card shows "Attached to ..." (screenshot); no banner on the home, the topology,
   the dashboard (screenshots); the dashboard's Edit button is there; a zone is made and a recipe
   proposal accepted from the interface while attached.
3. With the token: `GET` of the lists answer 200, an order on a light 2xx, a zone creation, a
   backup, a factory reset and `GET /users` answer 403, `DELETE /api/v1/system/sowel` answers 204
   and the same token then answers 401; the card goes back to "not attached" without a reload.
4. Sowel's side comes later, slice by slice (Sowel's spec 230), then the same checks on the box in
   a box session (attach with a code, the token's rights, a sensor paired while attached); never
   flashed without the user's own yes.
