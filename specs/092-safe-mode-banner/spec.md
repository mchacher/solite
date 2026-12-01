# Spec 092: Safe mode shown everywhere

## Context

When the box restarts too often it enters the safe mode (spec 036, D58): the engine is stopped,
every write is refused with 503, the interface and the updates still work. Today the only sign is
the **Health** card on the Resources page (spec 065), an administration page nobody opens by
chance. A person who taps a light on the dashboard gets a 503 and no reason. The roadmap row
"Safe mode shown everywhere" asks for a banner on every page.

## Goals

1. While the box is in safe mode (or bare safe mode), a banner under the top bar, on every page of
   the home, says: the automations are stopped, the interface and the updates still work, the box
   tries again by itself.
2. It shows for administrators, the ones who can act, with a link to the Health card.
3. It disappears by itself once the box is back to normal.

## Out of scope

- Any change to the supervisor, its route or the 503 (spec 036 stands).
- A push of the mode on the live stream (the mode only changes with a restart, see R2).
- Showing the banner to a standard user: the route is administrators' only (D105, `api/users.rs`
  `admin_read`), and no core change is made. A standard user's unexplained 503 goes to the roadmap
  inbox (one line in the work notes of `docs/roadmap.html`).
- A notification outside the interface (Telegram, web push): roadmap inbox, spec 036.
- A countdown to the next retry (the status does not carry it).
- A button to restart from the banner (the Restart card of the Version page stays the way).

## Requirements

### R1: The banner

`SafeModeBanner`, Solite's own, in the shape of `AttachedBanner` (spec 064): a `role="status"`
line under the top bar, above the Attached banner when both show. Sowel's tokens only: `bg-error`
with `text-on-status` (the solid error colour in both themes: `--red-500` with white text in
Hybrid, the Dark values of the same tokens; `AttachedBanner` is `bg-primary-light`, a pale strip,
so the two stack as a strong line above a soft one, both with `border-b border-border-light`), an icon from `lucide-react` (`AlertTriangle`), `text-small`.

Text, English (the French version in `messages.ts`, starting "Mode sûr : "):

- `safe`: "Safe mode: the box restarted too often, so its automations are stopped. The interface and
  the updates still work, and the box tries again by itself. Restarting it or installing an update
  also ends it."
- `safe-bare`: the same, with "and the home is not loaded" after "stopped".
- At the right: "Health" (`#/resources`), the card that says why.

Nothing is shown when `mode` is `normal`, when the status has not been read, or when it could not
be read.

### R2: The state

A store `useSupervisor` (`store/useSupervisor.ts`, the shape of `useSowel`): `status: Supervisor |
null` and `fetch()`, which calls `getSupervisor()` (`api/supervisor.ts`, already there). An error
(401, 403, 404 on an older image, a network error) keeps the last status and
shows nothing new: the banner is a hint, never an error screen.

Only an administrator's session reads it (`useAuth` role `admin`), when the home starts (`Home`'s
start-up effect, with `useSowel`) and with the other stores on every open of the live socket (`refetchAll` in `useLive.ts`). The mode only changes with
a restart of the box, which closes the socket; the reopening reads it again, so the banner
appears or goes away without a page reload. No timer. At first load the route is read twice (the
start-up read, then the socket's first opening), as `/settings` and `/system/sowel` already are:
no dedupe. A read that fails right after a reboot leaves the previous banner until the next
opening: accepted (a hint, and a restart closes the socket again).

### R3: Who and when

- Administrators only: the route is `GET`-open only to them (D105). A standard session never reads
  it, so the existing assertions "not read" of `useLive.test.ts` and `App.test.tsx` stay as they are.
- Not on the login screen, the first-password setup or the "box unreachable" screen: the route
  needs a token and those screens are outside `Home`. A box in safe mode lets one log in (spec 036),
  and the banner shows right after.
- It stays while the session lasts and the mode is not `normal`; the update overlay (restart of
  the box) covers it as it covers the page.
- Phone: the text wraps on two or three lines; the link goes under it.

### R4: Mac check without a radio

The host takes `--force-safe-mode safe|safe-bare` with `--serve` only; the value is mandatory (a
bare flag at the end of the line, a wrong value, or no `--serve` is a usage error); it is added to
the host's `USAGE`: it sets the supervisor's status of the served home to the mode named, `bootCause` and
`lastIncident` `panic`, 3 restarts in the hour and the day, as the Mac test of spec 036 does
(`crates/core/tests/supervisor_api.rs`, `set_mode`). The core already refuses the writes in that
mode. The flag exists for the demo; the firmware has no such flag.

### R5: Budget

The banner, its store, 3 messages in two languages and the `AlertTriangle` icon: about 1 KB gzip,
against 131.7 KB after spec 078 (the budget is 170 KB). `npm run check:bundle` stays green; no lazy
chunk.

## Living spec delta

### docs/living-spec/README.md

- New, in "Supervises its engine" (after the Health card sentence, in the interface part of the
  same page where the Health card is described, line "The **Health** card (Resources page,
  spec 065)..."): "**The banner** (spec 092): while the mode is `safe` or `safe-bare`, a line
  under the top bar of every page of the home says that the box restarted too often, its
  automations are stopped, the interface and the updates still work and the box tries again by
  itself (restarting it or installing an update also ends it); in the bare safe mode it adds that
  the home is not loaded. An administrator also sees a "Health" link to the Resources page. It is
  shown to administrators (a standard user's session does not read the route, D105), not on the login, setup or unreachable screens. The interface
  reads `GET /api/v1/system/supervisor` when the home starts and each time the live socket opens,
  so a restart of the box shows or removes the banner; a read that fails shows nothing. French
  and English."
- Changed (about line 2374, the supervisor route's sentence): "The host program answers the default (`normal`, `power-on`, `null`, 0, 0)" gains ", or the mode `--force-safe-mode` names (then `panic`, `panic`, 3, 3)".
- New, in the host's command-line part: "`--serve` also takes `--force-safe-mode safe|safe-bare`,
  which serves the home as if the supervisor held that mode (the demo of the banner on the Mac):
  `GET /api/v1/system/supervisor` answers it with `bootCause` and `lastIncident` `panic` and 3
  restarts, and the writes are refused with 503 as in the safe mode. Without `--serve`: usage
  error."

### No longer true

Searched in docs/, README.md, CLAUDE.md, the skills: `supervisor`, `safe mode`, `Health`, `only on`,
`standard user`, `default (normal`.

- docs/living-spec/README.md (about line 2374): "The host program answers the default (`normal`, `power-on`, `null`, 0, 0)" -> with the flag's case, as in the delta. About lines 611 and 1660 (the supervisor is an administrator's read): still true.
- docs/living-spec/README.md (about line 1941, the Health card): the card stays; nothing false.
- docs/roadmap.html: the row "Safe mode shown everywhere" moves from Next to the done rows (by
  the session at the merge, D101's rule for the roadmap file); its sentence "today shown only on
  the Health card" stops being the state.
- docs/architecture.md, the Supervisor row: says what serves the route; add "and the interface's
  `SafeModeBanner` reads it"; the table of the interface's blocks: add the banner and the store.
- docs/sowel-subset.md: no change (no route).
- None found elsewhere: `docs/design-system.md` lists ported Sowel files; the banner is Solite's
  own and gets no row there (as `AttachedBanner`, to be confirmed by grep at build time).

## Acceptance criteria

- [x] With `--force-safe-mode safe`, every page (dashboard, a room, Equipments, Resources, Settings)
      shows the banner under the top bar, in Hybrid and Dark, on a phone width too.
- [x] With `safe-bare` the text adds that the home is not loaded.
- [x] An administrator sees the banner with the "Health" link; a standard user's session never reads the route and sees no banner.
- [x] Without the flag, no banner and no extra visible change.
- [x] No banner on the login and setup screens; it shows once logged in.
- [x] After a restart of the box out of the safe mode (socket reopens), the banner is gone with no
      reload.
- [x] A failing `GET /system/supervisor` shows nothing and no error.
- [x] `npm run check:bundle` green, first load under 170 KB gzip.

## Edge cases

- The status cannot be read (401, 403, 404, network): no banner, the last known status stays.
- A box on an older image without the route: 404, no banner.
- Attached to a Sowel and in safe mode: both banners, safe mode on top.
- The socket never opens: the start-up read still shows the banner.
- A standard session: no read, no banner (the unexplained 503 is a roadmap inbox line).
- A failed read right after a reboot keeps the previous banner until the next socket opening: accepted.
- A mode value the interface does not know: treated as not normal, the `safe` text.
- Session ended (401 on a later read): the login screen replaces the home, the banner goes with it.

## Sowel contract

None. `GET /api/v1/system/supervisor` is Solite's own (D58, `docs/sowel-subset.md`), unchanged.
Sowel's header has banners (`ShadowBanner`, `TakeoverBanner`, `OfflineBanner` in
`ui/src/components/layout/`) for its own modes; none fits (they are Sowel's engine modes), so
this one follows `AttachedBanner`, Solite's own banner of the same place.

## How the user will check it

On the Mac: `cargo run -p solite-host -- --sim scenarios/garage.json --serve --speed 10
--force-safe-mode safe`, interface on :8080 (or `npm run dev` on :5173): log in, the banner is under
the top bar; open the dashboard, a room, Resources; try a switch (503 as before). Screenshots in
Hybrid and Dark, desktop and phone width, with `safe-bare`, and without the flag (no banner).
Vitest covers the rest. Nothing on the box: the radio image changes only in the interface it
serves.

## Decided in autonomy

- **Where**: under the top bar, every page of `Home`, above the Attached banner.
- **Who**: administrators only (the route is theirs, D105; they are the ones who can act); the standard user's unexplained 503 is one roadmap inbox line.
- **When it goes**: when a read after a socket opening says `normal`. No timer, no push: a decision, numbered at merge,
  records that the mode only changes with a restart, which closes the socket.
- **Text**: names the cause (restarted too often), the effect (automations stopped), what still
  works, the way out (by itself, a restart, an update).
- **Mac demo**: a host flag `--force-safe-mode`, because no way existed (spec 036's tests use
  `set_supervision` in the core only).
- **Budget**: about 1 KB, no lazy chunk.
- **Decision**: one is written with the build if the reviewer wants it (the read-at-open rule, the host-only demo flag), numbered at merge.
