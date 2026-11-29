# Spec 065: monitoring finishes (health, update events, a supervisor card)

Written on 2026-11-29 from the roadmap's milestone 6 and three lines of its inbox (specs 032 and 036).
The user was away: the session decided, each point with its reason in "Decisions". Sowel files
read: `src/api/routes/health.ts`, `docs/technical/api-reference.md` (Health), `src/shared/types.ts`
(`EngineEvent`, `system.update.*`), `src/core/update-manager.ts`, `src/core/version-checker.ts`,
`src/api/websocket.ts` (the redaction of the free strings).

## Context
The box has `GET /system/supervisor` (D58) but no card for it, no `GET /health` (Sowel's liveness
route, polled by uptime monitors and by Sowel's `install.sh`), and its update path reports only by
the answer of the request (D65: "Sowel answers at once and reports its progress by events").

## Goals
- `GET /api/v1/health` as Sowel's, with its two answers.
- Sowel's three `system.update.*` events sent on the live stream by the update path.
- A Supervisor card in Settings; the Firmware update card reads the events.

## Out of scope
- Sowel's `operation: "restart"` error (the box's restart has no failure to report), the
  redaction of free strings for non-admin clients (one account, no non-admin), Sowel's
  `/health` fields of integrations the box does not have.
- Notifications (a Telegram or push message on safe mode): still the roadmap's last row.
- The box run of the events (the user runs a box update).

## Requirements
### R1: `GET /api/v1/health`
- Public, never 401, whatever the token. Anonymous (no token, a wrong or expired one, or no account
  yet): 200 `{"status": "ok", "uptime": {"ms", "human"}}`, `human` as Sowel's `formatUptime`.
- With a live token (a session's or Sowel's own): also `integrations` (`{"solite": {"status":
  "connected"}}`, `error` while the safe mode holds the engine stopped), `devices` (`total`,
  `online`, `offline`, `unknown`), `version`.
- Another method 405. Served in safe mode. Listed in `ROUTES`, in `docs/sowel-subset.md` (a Sowel
  name: no new deviation).

### R2: the update events
- `EngineEvent` gains `system.update.available {current, latest, releaseUrl}`,
  `system.update.progress {step, message}`, `system.update.error {error, operation}`; topic
  `system`; the names are Sowel's (`sowel_contract.rs`).
- `available`: a check that finds a release the box can install (newer, `minVersion` not above).
- `progress`: the installation of an update, upload or pull: `writing` at each 10 % (ten at most),
  `verifying`, `installed`.
- `error`: once per attempt that fails after it was accepted (a check or download failure, a
  refused or truncated file, no key). Not for a busy job (409), the pace (429), an up-to-date box.
- Emitted by the core's update path; the host and the firmware change nothing.

### R3: the interface
- A Supervisor card (after the Restart card): mode, last start, last incident, restarts; a line in
  the error colour in safe mode. French and English.
- The Firmware update card shows the box's last progress message beside the elapsed count, its
  failure text, and reads the version again on `available`.

## Living spec delta
- `docs/living-spec/README.md`: the routes table, "Answers a health check", "Update events", the
  live events list, the Supervisor card and the Firmware update card.
- `docs/sowel-subset.md`: the route and the three events; the updates paragraph.
- `docs/decisions.md`: D92. `docs/architecture.md`, `docs/roadmap.md`, `docs/roadmap.html`.

## Acceptance criteria
- [ ] Anonymous, bad-token and no-account health answers are liveness only; a token adds the three
      fields; 405 for another method.
- [ ] A check finding a release sends `available`; an up-to-date check sends nothing.
- [ ] An upload and a pull send `progress` at most about every 10 %, then `verifying` and
      `installed`; a failed one sends one `error`; a busy or up-to-date one none.
- [ ] The Supervisor card shows each mode, a reason it does not know as written, an error text.
- [ ] `sowel_contract.rs` green, the Deviations table unchanged; `validate.sh` green.

## Edge cases
- No client listening: no event is built (`LiveHub::emit`).
- A host without an update key: an upload answers 503 and sends one `error`.
- A box older than this spec: the card reads `GET /system/supervisor` as before; no event arrives.

## How the user will check it
Settings shows the Supervisor card. `curl http://<box>/api/v1/health` answers `{"status":"ok",...}`
with no token; with `-H "Authorization: Bearer ..."` the counts too. Updating from the Firmware
update card shows "Writing the update: 40 %" beside the count.

## Decisions (2026-11-29)
- The session: see D92 for each point and its reason (the one integration `solite`, `error` in
  safe mode; uptime from an `Instant`; events from the core, not the host or the firmware; about
  twelve progress events an update; `restart` operation never sent).

Box (2026-11-29, release 0.8.0 over the air from 0.7.0): `GET /health` without a token answers 200
`{status: "ok", uptime}` only; with a token, the devices (2 online), the integration, the version;
`GET /system/supervisor` answers normal mode, the boot asked, no restart in the hour or the day.
The update events are covered by the tests (the box's run had no WebSocket client). Spec 065 is
done.
