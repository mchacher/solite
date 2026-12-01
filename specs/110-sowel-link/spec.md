# Spec 110: The link with Sowel: the box owns its annex, Sowel mirrors it

A design kept for a later build, nothing built (as spec 086). It gathers what was scattered (the
roadmap's "G. Link with Sowel: the design" of 2026-11-28, spec 064, decision D91, spec 086's R7),
records the user's decisions of 2026-12-01, which replace part of that design, and cuts the work
in increments on both sides. The box's increments are **110a** and **110b**, each built by a spec
of its own that cites this one. Sowel's side is Sowel's spec **230** (`specs/230-solite-annexes/`
in the Sowel repository, branch `docs/solite-annex-specs`), written the same day at the user's
request, by Sowel's own rules.

Read for it, on 2026-12-01: this repository at `6ffa6db` (spec 064 and its code:
`crates/core/src/auth/sowel.rs`, `crates/core/src/api/sowel.rs`, `crates/core/src/api/users.rs`,
`crates/core/src/live/mod.rs`, `ui/src/api/client.ts`; `docs/sowel-subset.md`; the living spec's
"Attaches to Sowel"); Sowel at `origin/main` `cb595679` (`src/shared/types.ts`,
`src/integrations/integration-registry.ts`, `src/plugins/scoped-deps.ts`,
`src/devices/device-manager.ts`, `src/equipments/equipment-manager.ts`, `src/api/websocket.ts`,
`src/auth/auth-service.ts`, `docker-compose.yml`).

## Context

**Where things stand.** The box's side of the pairing is built (spec 064, D91): an administrator
asks the box for a 6-digit code, Sowel exchanges it once for a token (`swl_` and 64 hexadecimal
characters) that the box keeps hashed and can revoke, and while a token exists the box's interface
reads only. Sowel's side has nothing: no code, no issue, no mention of Solite; Sowel has no client
of another server's API and no mDNS (searched in `src/` and `package.json`).

**What the design of 2026-11-28 said.** Sowel is the master: it edits the annex's zones,
equipments and recipes and pushes them to the box, decides where each recipe runs, installs
recipes on the box on demand; the box's interface reads only; after a link loss Sowel's
configuration wins.

**What is wrong with it.** It is the costly path, and it contradicts the true north:

- "Pair a sensor and pick the room, it proposes a relevant recipe, and its equipments appear in
  Sowel" is done **on the box**. While attached, the box's interface refuses the pairing window,
  the equipment and the recipe (spec 064, R4): the user has to detach to add a sensor.
- With Sowel as the master, every edit screen of Sowel has to speak to the box, the Zigbee pairing
  has to be driven from Sowel, and two configurations have to be reconciled after a link loss.
- Placing recipes from Sowel adds an engine of its own (compatibility of versions, installs on
  demand, the 8 places of the box, moving an instance when an equipment leaves).

**The decisions of 2026-12-01 (the user), asked to keep the link "as simple as possible".**

| # | Decision | Replaces |
| - | -------- | -------- |
| 1 | **The box owns its annex.** Devices, equipments, rooms and recipes are made and changed on the box, attached or not. Sowel shows them, orders them and uses them; it changes nothing on the box. | "Sowel is the master", spec 064's read-only interface (R4), "Sowel's configuration wins" |
| 2 | **Each side runs its own recipes.** The box's recipes are installed and set on the box and keep running when the link drops. Sowel's recipes may use the annex's equipments and run on Sowel. Sowel places nothing on the box. | The recipe placement, the installs on demand, "recipes managed from Sowel" |
| 3 | **One grafted zone per box.** At the attach the user picks a parent zone in Sowel; the box becomes a zone under it and its rooms sub-zones. | Unchanged from 2026-11-28 |
| 4 | **Modes are not linked.** The box's modes are its own, Sowel's are Sowel's. | Nothing (it was open) |
| 5 | **Sowel shows what runs on the annex, read-only**: the box's recipes on the grafted zones' pages, the box's active modes on the annex's card. The settings stay on the box. | New |

Kept from 2026-11-28: Sowel connects to the box, as a client of its API, and the box needs to know
nothing of Sowel beyond the pairing; the pairing code and the token of spec 064; the link loss
(the box runs alone, Sowel reads again on return); a Sowel core feature, not a plugin (a plugin's
`PluginDeps` hold no zone, equipment or recipe manager: `src/shared/plugin-api.ts:9`,
`src/plugins/scoped-deps.ts`); the same local network first; plain HTTP.

One Sowel holds one or several boxes; a box is attached to one Sowel at most (spec 064).

## Goals

1. One page that says how the link works, for both repositories, with the decisions above.
2. The box's side reduced to what the decisions need: the box stays editable while attached, and
   Sowel's token is given only what Sowel does (read, order).
3. The list of what Sowel reads and sends, checked against what the box serves today: no new
   route.
4. Increments on both sides, each small enough to be built and shown alone, in an order.

## Out of scope

- Sowel changing anything on the box: zones, equipments, bindings, recipe installs and instances,
  settings, the pairing window (decision 1, decision 2).
- Sowel's modes switching the box's modes (decision 4): a line in the roadmap's inbox.
- Energy: spec 086's R7 and its Sowel issues stand as written. They sit on top of the mirror of
  Sowel's spec 230 (the annex's devices become Sowel devices, so a meter's readings arrive as a
  local meter's); the counter as the cursor, the gap filled from the half hours and the tariff
  pushed to the box are 086's increments, not these.
- TLS: the box serves plain HTTP on the local network, so the token travels in clear. R2 bounds
  what a stolen token can do. HTTPS on the box costs memory that is not measured.
- An annex on another site (the box would have to connect to Sowel): same local network only.
- Several Sowels on one box.
- A box attached to another box.

## How the link works

```
        the box (owner)                                Sowel (mirror)
  devices, equipments, rooms,       REST, Sowel to the box:
  recipes, modes: made and          the snapshot (devices, zones, equipments,
  changed here, attached or not  <--  recipes, modes), the orders
                                 -->  /ws, box to Sowel: Sowel's EngineEvent
  runs alone when the link drops      (data, status, what was added or removed)
```

- **Pairing, once** (spec 064, unchanged): on the box, "Attach to Sowel" shows a code for 5
  minutes. In Sowel, the administrator types the box's address, the code and picks the parent
  zone. Sowel posts the code and keeps the token.
- **Reading**: Sowel opens `/ws` with the token, reads the lists over REST, and makes its mirror:
  the box's devices as Sowel devices, the box's root zone as a zone under the parent picked and
  its rooms as sub-zones, the box's equipments as Sowel equipments bound to those devices. From
  there Sowel's own engine does the rest (zone aggregation, history, dashboards, recipes): for it
  the annex's devices are devices like the others.
- **Following**: data and status events are applied as they come. An event that says the box's
  structure changed (a device, a zone, an equipment added, changed or removed) makes Sowel read
  the lists again: one code path for the attach, the reconnection and a change.
- **Ordering**: an order on a mirrored equipment (a person, a zone order, a recipe or a mode of
  Sowel) is sent to the box's own equipment order route, with the alias and the value as Sowel
  received them. The box applies its own bindings and its own rules (a ventilation's safe change
  of speed, a gate): it stays the single place where its equipments are ordered.
- **Read-only in Sowel**: what the box brings cannot be renamed, moved, bound or deleted in Sowel.
  Sowel shows whose it is and a link that opens the box's interface.
- **Link loss**: the box runs alone, recipes included. Sowel tries again every 10 s; after a
  minute without the box it marks the annex's devices offline (so its equipments); on return it
  reads the lists then follows the stream. The events of the gap are missing from Sowel's history; the current state is right.
- **Detach**: from the box (the card's Detach, spec 064) or from Sowel (removing the annex, which
  revokes its own token on the box then deletes its mirror). A box detached from its own side
  stays in Sowel, offline and named as detached, until the administrator attaches it again or
  removes it.

## Requirements

### R1 (110a): attached, the box stays editable

- The interface no longer reads only while attached. Removed: the refusal of writes in the
  interface's API client (`WRITABLE_WHILE_ATTACHED`, `AttachedError`, the text "This box is
  attached to Sowel: change it there, or detach it first"), the banner under the top bar, and the
  store flag that set them. Every page behaves attached as it does detached.
- The "Link with Sowel" card stays (spec 064): not attached, "Attach to Sowel" and the code;
  attached, the Sowel's name, its address and the date, and "Detach" with its confirmation. Its
  text says what the link is: "Sowel shows and operates this box's equipments. They are set here."
- With the code, the card shows the address to type in Sowel: the address the page was opened
  with (`http://<host>` of the browser's location). It is by construction one the box accepts
  (its `Host` rule takes private IPv4 addresses and its own name, and the page passed it). Why:
  mDNS is not announced (R4), and the address is the one thing the user would otherwise have to
  look for.
- The live event `system.sowel.changed` stays (the card follows an attach made from Sowel's side).
- The API is unchanged for the box's own accounts.

### R2 (110a): Sowel's token reads and operates

Today the gate never refuses Sowel's token (`standard_refusal` in `crates/core/src/api/users.rs`
answers as for an administrator): it can delete a zone, restore a backup, reset the box. With
decision 1 Sowel configures nothing.

- Sowel's token has the rights of a `standard` session (Sowel's own allow-list, spec 077, D105):
  every read a standard user has, an equipment's order, a zone's order, a mode switched on or off,
  a recipe action. Plus one route of its own: `DELETE /api/v1/system/sowel` (Sowel detaches
  itself). Everything else answers 403 `Admin access required`, before any body is read.
- The reads a standard session is refused stay refused (`/users`, `/backup`, `GET /settings`, the
  resources, the supervisor, the pairing window): Sowel's mirror needs none of them.
- The `/me` routes answer Sowel's token as today (no account behind it).
- Why now: the token travels in clear on the local network (no TLS). With these rights a stolen
  token switches lights; it does not erase the home or read its backup.
- A later increment that needs one more route (spec 086's tariff, pushed by Sowel) adds that route
  to the token's list, by name, in its own spec.

### R3: what Sowel reads and sends (no new route, no new event)

Checked against `docs/sowel-subset.md` on 2026-12-01: every name below is served today, and is
Sowel's own.

| Sowel does | With | Notes |
| ---------- | ---- | ----- |
| Pairs | `POST /api/v1/system/sowel/pair` `{code, name, url?}` → `{token, name, version}` | The box's `name` (`solite-<6 hex>`, from its radio address) is how Sowel recognises a box it already holds |
| Knows the box and its version | `GET /api/v1/health` with the token | `version` and the device counts are present only with a live token; the route itself never answers 401 |
| Reads the structure | `GET /api/v1/devices`, `/zones`, `/equipments` | Chunked lists; a binding names its `deviceId` and its `key` |
| Follows it | `/ws`, topics `devices`, `equipments`, `zones`, `system` | `device.data.updated`, `device.status_changed`, and the created, updated, removed events; the box pings every 30 s and drops a client silent for 60 s; a revoked token closes the socket with 4001 |
| Orders | `POST /api/v1/equipments/:id/orders/:alias` `{value}` | 502 when no device took it; at most 2 orders from the API at once (503 `Busy`) |
| Shows what runs | `GET /api/v1/recipes`, `/recipe-instances`, `/modes`; topics `recipes`, `modes` | Read-only (decision 5) |
| Detaches | `DELETE /api/v1/system/sowel` | 204 |

- The box guarantees it with a test of its own: with Sowel's token, each read above answers 200,
  the order and the detach pass, and a write of each other family (a zone, an equipment, a
  binding, a recipe instance, a setting, a backup restore, the factory reset, the pairing window)
  answers 403.
- The limits Sowel's client lives with, already the box's and shared with the box's own pages: 4
  requests at once and 2 orders at once (503 `Busy` beyond), 4 live clients (a 5th is refused:
  close 1013 on the box, 503 before the upgrade on the Mac's host). Sowel sends one request at a
  time to a box, queues its orders, and tries a `Busy` again (Sowel's spec 230).
- The address Sowel uses has to pass the box's `Host` rule: a private IPv4 address, or the box's
  name. The box listens on port 80.
- The box's root zone is always named `Maison`: Sowel names the grafted zone itself, at the
  attach (Sowel's spec 230).
- A route Sowel turns out to need and the box lacks is added by a spec of the box, never assumed.

### R4 (110b): the box announces itself on the network

Optional, last, and decided on a measure.

- The box announces `_solite._tcp` on port 80 (mDNS), with its name (`solite-<6 hex>`), its
  version and whether it is attached, so that Sowel's attach form lists the boxes it sees instead
  of asking for an address.
- **Measured first** (spec 064's R5): ESP-IDF's `mdns` is a managed component; its flash, its
  internal RAM and the 1 MiB engine ceiling are unknown. The increment starts with the measure on
  the box and the user decides on its figures.
- **Its value is limited on Sowel's side**: Sowel's container publishes its ports on a bridge
  network (`docker-compose.yml`), where multicast does not arrive; discovery works only for a
  Sowel run with the host's network. R1's address on the card covers the need without it. This
  increment can be dropped without touching the others.

## Increments

In this order. Each is shown alone.

| # | Where | Increment | What the user sees | Needs |
| - | ----- | --------- | ------------------ | ----- |
| 1 | Box | **110a** Attached and still editable (R1, R2) | Attached, a sensor is paired and an equipment made on the box as before; the card gives the address to type | Spec 064 |
| 2 | Sowel | **230-A** Attach a box | An "Annexes" page: add a box by address and code, see it connected, lost, back; remove it | A box with spec 064 |
| 3 | Sowel | **230-B** The annex mirrored | The box's rooms under the chosen zone, its equipments with live values, read-only, with a link to the box | 230-A; 110a to be useful |
| 4 | Sowel | **230-C** Orders to an annex | A light of the annex switched from Sowel, by hand, by a zone order, by a recipe of Sowel | 230-B |
| 5 | Sowel | **230-D** What runs on the annex | The box's recipes on the zone's page, its active modes on the annex's card, read-only | 230-B |
| 6 | Box, Sowel | **110b** and **230-E** Discovery (optional) | The attach form lists the boxes seen on the network | 230-A; the measure |

Then energy, by spec 086's own increments and Sowel issues.

## Living spec delta

Applied by 110a, not by this design (the living spec says what is true today).

### docs/living-spec/README.md

- Changed, "Attaches to Sowel": "Sowel is then its master and the box's own interface reads only"
  → the box stays the owner of its annex and its interface is unchanged while attached; Sowel
  reads and orders.
- Changed, same section, "The token opens the API and `/ws` as an access token does" → with the
  rights of a standard session, plus its own detach.
- Changed, same section, the interface paragraph: the banner and the refusal of writes removed;
  the card's text and the address shown with the code.

### No longer true

Found by searching `attached`, `read-only`, `reads only`, `read only`, `master` and `Sowel's
configuration` in `docs/`, `CLAUDE.md`, `README.md`, `.claude/`, `crates/` and `ui/src/` on
2026-12-01 (line numbers of `6ffa6db`). To correct with 110a; the roadmap at once (see "Roadmap
delta").

- `docs/living-spec/README.md`, "Attaches to Sowel": the sentences of the delta above, and
  "turns an open page read-only or editable" (line 736), "only the interface reads only, so a box
  whose Sowel is gone stays recoverable by a script" (line 747), "the dashboard's tiles are edited
  on Sowel's side then, not here".
- `docs/living-spec/README.md`, the dashboard: "Attached to Sowel the page has no edit button"
  (line 1770); the specs table's row 075, "the zone orders allowed while attached" (line 2951).
- `docs/sowel-subset.md`: "accepted while attached" (line 380) and "The API keeps the
  administrator's writes while attached" (line 429). No name changes: the four routes and the
  event stay.
- `docs/decisions.md`: D91's "interface that reads only" part, and the two later decisions that
  rely on the attached guard (lines 2279 and 2328), superseded by 110a's decision. The pairing,
  the token's shape and `sowel.json` stand.
- `docs/release-notes.md`, line 60 ("the box's pages read only"): a past release's note, left as
  it is; 110a's release says the change.
- `docs/specs-index.md`, row 064, and `docs/roadmap.html`, the row "Attach to Sowel" ("the box's
  pages then read only").
- `crates/core/src/api/users.rs`, the comment of `standard_refusal` ("Sowel's token are never
  refused here").
- `specs/086-energy/spec.md`, R7: "Its counters and energy page stay, read-only" is about the
  energy page, not the link: unchanged.

## Acceptance criteria

For this design:

- [ ] The user has read the decisions table, "How the link works" and the increments, and agrees.
- [ ] Sowel's spec 230 says the same thing from Sowel's side.

For 110a (copied into its own spec):

- [ ] Attached, the pairing window opens, an equipment is made and a recipe installed from the
      box's interface.
- [ ] Attached, an administrator edits the dashboard's tiles.
- [ ] With Sowel's token: the lists are read, a light is ordered, a zone's deletion answers 403.
- [ ] `sh scripts/validate.sh --pre-merge` is green.

For 110b (copied into its own spec, if the increment is kept):

- [ ] The measure of the image with `mdns` (flash, lowest internal RAM, the engine ceiling) is
      written and the user decided on it.
- [ ] From a computer of the network, the box is listed under `_solite._tcp` with its name, its
      version and whether it is attached; an attach changes that record within a minute.

## Edge cases

- **A box attached by a build before 110a, then updated**: the link stays (`sowel.json` keeps its
  shape); the token's rights narrow at the update. A Sowel that only reads and orders sees no
  difference.
- **A rollback to a build before 110a**: the token is an administrator's again and the interface
  reads only again, as spec 064 built them. Nothing is lost.
- **A factory reset of the box**: the link is gone (spec 064); Sowel gets 401, names the annex as
  detached and keeps its mirror offline. Attached again, the box has the same `name`: Sowel takes
  it as the same annex and its mirror follows the box's new content.
- **A backup restored on the box**: the link is not in the archive (spec 064); the box keeps its
  own. Its zones and equipments change: Sowel sees the structure events and reads again.
- **Two people change the box while Sowel reads**: Sowel's snapshot is three reads, not one. A
  change between two reads sends an event, so Sowel reads again; the mirror settles.
- **Four pages of the box open while Sowel connects**: the box has 4 live seats for everyone;
  Sowel is refused, shows "The box has no live connection free" and tries again every 10 s. A
  seat kept for Sowel was weighed and left out: it changes the admission in the host and the
  firmware (the token is read after the seat is taken today) for a case that needs four open
  tabs on a box whose user looks at Sowel. A line in the roadmap's inbox if it ever bites.
- **A device renamed on the box**: the box sends no event for it (as Sowel's own API). Sowel
  takes the new name at its next reading of the lists.
- **The box in safe mode**: reads answer, orders answer 503 (D58); Sowel shows the failure of the
  order, the mirror stays.
- **Sowel orders or reads while the box's places are taken** (by its own pages): 503 `Busy`;
  Sowel sends that request again once (Sowel's spec 230, FR3 and FR11).
- **The box's address changes** (a new DHCP lease): Sowel shows the annex unreachable; the
  administrator corrects the address on the annex's page. The token stays valid.

## Sowel contract

No type, field, event or route is added on the box: the link uses Sowel's own API as the box
serves it (`docs/sowel-subset.md`), and the four routes and the event of D91, which are Solite's.
110a narrows a right; it adds no name. 110b adds no API name (an mDNS service is not Sowel's API).

What Sowel adds on its side (an `annexes` table, routes under `/api/v1/annexes`, events, an
`annexId` on its zones and equipments) is Sowel's and is not mirrored by the box.

## Roadmap delta

`docs/roadmap.html` is the roadmap; it is edited on `main`, alone. After the user's approval of
this design:

- The row "G. Link with Sowel" and the section "Link with Sowel: the design": replaced by a
  pointer to this spec and the six increments; the paragraphs on Sowel as the master and on the
  recipe placement removed.
- The three Sowel issues of 2026-11-28 in the issues table (annexes as a core feature, where a
  recipe runs, the box's live stream and orders in Sowel): replaced by one line, Sowel's spec 230.
  "Where a recipe runs" is dropped (decision 2).
- The inbox: one line, "Sowel's modes switch the box's modes" (decision 4).
- "Next": 110a placed by the user.
- This spec's number in the Specs cell of the row (`scripts/check-docs.sh` asks for it).

## Open questions for the user

1. **The banner**: R1 removes it. A discreet mark that the box is attached (the link indicator of
   the top bar) is the alternative; the card alone is the proposal.
2. **Mode switches by Sowel's token**: R2 gives the standard allow-list as it is, which includes
   switching a mode on or off. Sowel does not use it (decision 4); it is kept so the token is
   exactly a standard session, with no list of its own to maintain.
3. **110b**: build the measure at all, given Sowel's Docker network, or drop the increment.
4. **A device's rename without an event**: accepted above. An event would be a name Sowel's API
   does not have.

## How the user will check it

This design: by reading it, with Sowel's spec 230 beside it.

110a: on the Mac, `cargo run -p solite-host -- --sim scenarios/garage.json --serve --speed 10`,
the box attached with a code and `curl` playing Sowel; the interface edits as before; the token
reads and orders and is refused a deletion. Then on the box, in a box session.

The link end to end: Sowel's spec 230, slice by slice, against the Mac's host first, then against
the box. Two annexes at once are shown with the host and a real box: the host's name is always
`solite`, so two hosts are the same box for Sowel.
