# Architecture: Spec 081

## Overview

```
http workers ─┐ beat/waiting (AtomicU32 statics, firmware/src/liveness.rs)
live ─────────┤
script ───────┤
recipe ───────┤
health thread ── GET /api/v1/health over 127.0.0.1:80 every 30 s ─▶ failures, last end, first success
              ▼
ota thread: supervisor::tick() each second
   └─ core Watch::check(snapshots) ─▶ Some((Watched, Reason))
        └─ firmware: log "supervisor: <thread> stuck: ..." ─▶ last_rung_restart(reason, detail, no save) (D58):
             reason in the RTC record, "restarting the box after <reason>", esp_restart
next boot: "supervisor: boot after <reason>, ...", GET /system/supervisor, Health card
```

## Data

| Name | Type | Where |
| ---- | ---- | ----- |
| `Watched` | enum of 5 | core |
| `Snapshot { beats, waiting }` | two `u32` | core, built by the firmware each tick |
| `Watch` state | per thread: last beats, still ticks | core, inside the firmware's supervisor static, fixed size |
| Health figures | first success `bool`, consecutive failures `u32`, calls ended `u32` | firmware statics; checked in core (the watch's server rule) |
| Reasons 11-15 | codes in the RTC record (existing word) | RTC memory, no new word |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/supervisor.rs` → `supervisor/mod.rs` + `supervisor/watch.rs` | `Reason` 11-15 (code, from_code, text, counts); `Watched`, `Snapshot`, `Watch` with `check`, the server rule, the latch; limits as consts |
| `crates/core/src/api/slots.rs` | `Slots::taken()` |
| `crates/core/src/api/` (feature `watch-hooks`) | `POST /api/v1/test/hang/<thread>`, `Reply::Hang(Watched)` |
| `crates/core/tests/watch.rs`, `crates/core/tests/supervisor.rs` | The watch's scenarios; the new reasons through the record and the boot line |
| `firmware/src/liveness.rs` | New: the statics, `beat(Watched)`, `waiting_add/sub`, `snapshot()`, health figures |
| `firmware/src/http_server.rs` | Beats at the workers, the script and recipe threads; waiting around their locks; the `health` thread started in `start`; `Reply::Hang` acted on; the hang flags |
| `firmware/src/live_ws.rs` | Beat per turn of `live_loop`; waiting = connected clients |
| `firmware/src/health.rs` | New: the `health` thread (TCP to 127.0.0.1:80, 5 s timeouts, 30 s period), its statics |
| `firmware/src/supervisor.rs` | `tick()` runs the watch; a stuck thread → log + `last_rung_restart(reason, detail, &mut \|\| Ok(()))` (exists, main.rs:231) |
| `firmware/src/main.rs`, `firmware/Cargo.toml` | `mod liveness`; feature `watch-hooks` |
| `ui/src/i18n/messages.ts` | en/fr keys of the 5 reasons |
| `docs/living-spec/README.md` | "Supervises its engine" (delta) |
| `docs/decisions.md` | D109: threads watched by counters, limits in ticks, proof on the box |
| `docs/architecture.md` | The supervisor's line, if needed |
| release check | a check that `watch-hooks` is in no release build (`scripts/release.sh`, `.github/workflows/release.yml`) |

## Reused

- D58's incident path (`Supervisor::incident`, `last_rung` honouring `STOP`), the RTC record, the
  boot line, `/system/supervisor`, the Health card's reason texts.
- The job threads' PSRAM spawn (job_thread.rs) for the `health` thread.
- `Host: 127.0.0.1` passes the core's host rule as `Reach::Lan` (api/mod.rs:348).
- `Reply::Restart`'s after-the-answer handling for `Reply::Hang`.
