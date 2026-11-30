# Plan: Spec 081

## Steps

- [x] 1. Living spec updated ("Supervises its engine": the threads and the five reasons)
- [x] 2. Core: reasons 11-15; `Watched`, `Snapshot`, `Watch` (check, server rule) and tests
- [x] 3. Firmware: `liveness.rs`; beats and waiting in http_server.rs (workers, script, recipe),
      live_ws.rs; the `health` thread; `supervisor::tick` runs the watch and restarts
- [x] 4. API: the `watch-hooks` core route and `Reply::Hang` (feature only)
- [x] 5. Interface: the en/fr texts of the five reasons
- [x] 6. Release check: `watch-hooks` never in a release build
- [x] 7. Box: the hook image (update key, `--keep-storage`), three hangs, the normal image back
- [x] 8. D109, roadmap, inbox line for the `ota` thread

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core watch | Script: waiting 1, beats still for 299 ticks, then the 300th | `None` at 299, `Some(Script, script-stuck)` at 300 |
| core watch | Recipe at 899 / 900, Live at 119 / 120 | `None`, then each its reason |
| core watch | Workers: 4 slots taken, beats still 119 / 120 ticks | `None`, then `workers-stuck` |
| core watch | Workers: 3 slots taken, beats still 10,000 ticks | Never stuck |
| core watch | Idle: waiting 0 for 10,000 ticks, beats still | Never stuck |
| core watch | Beats move every tick while waiting > 0 | Never stuck |
| core watch | 299 still ticks, one tick with waiting 0, 299 more | Not stuck (the count restarts) |
| core watch | Beats wrap from `u32::MAX` to 0 | Counted as a change |
| core watch | Script and Workers reach their limits at the same tick | `Script` returned (root cause first) |
| core watch | Late tick: one call to `check` after a 90 s gap | Counts one tick, not 90 |
| core watch | After a thread is returned, more stuck ticks | Nothing more returned (latched) |
| core watch, server | No success yet since boot, 100 failures | Not stuck |
| core watch, server | One success, then 3 consecutive failures; then a 4th | Not stuck; then `server-stuck` |
| core watch, server | One success, 3 failures, a success | Count reset, not stuck |
| core watch, server | One success, then no call ended for 119 / 120 ticks | Not stuck / `server-stuck` |
| core watch, server | A call that could not make a socket (neither) | Changes neither count; resets the "no call ended" count |
| core slots | `Slots::taken()` after 2 takes and 1 release | 1 |
| core reasons | Codes 11-15 round trip `code`/`from_code`; `text`; `counts()` true | As R5 |
| core supervisor | An incident with `script-stuck` through the Fake adapter, then boot | Boot line `supervisor: boot after script-stuck, 1 restarts in the last hour, 1 in the last day`; `/system/supervisor` `bootCause` `script-stuck` |
| core supervisor | Four `*-stuck` incidents in an hour | Safe mode, as the other counted reasons |
| core api | `GET /system/supervisor` JSON with a new reason | `bootCause` and `lastIncident.reason` texts as R5 |
| ui | The Health card with `bootCause: "server-stuck"` in English and French | The two new texts shown |
| release check | `watch-hooks` in release.sh / release.yml | Absent (the check fails if present) |
| core api (feature `watch-hooks`) | `POST /api/v1/test/hang/script` as admin / as a user / unknown thread | 202 and `Reply::Hang(Script)` / 403 / 404 |
| core api (no feature) | `POST /api/v1/test/hang/script` | 404 |
| Existing behaviour | The supervisor's tests (crates/core/tests/supervisor.rs) | Pass unchanged |
| Existing behaviour | Reasons 1-10 codes and texts | Unchanged |

The firmware wiring (statics, the health call, the hook route) has no Mac test (the firmware has
no tests): it is proved on the box (step 7).

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Demo on the box done, written in the spec
