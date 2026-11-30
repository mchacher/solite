# Spec 081: Every thread watched

## Context

Milestone K, increment K3 (docs/roadmap.html, work notes). Spec 036 (D58) supervises the engine
thread: it is on ESP-IDF's task watchdog (20 s), and its errors restart the box with a reason kept
in RTC memory. The other permanent threads of the radio image are not watched: if the HTTP
workers, the `live` thread, the `script` or `recipe` thread, or ESP-IDF's HTTP server task hang
while the radio still runs, the box keeps listening to its devices but the interface, the API or
the recipes stop, silently, until someone pulls the plug. For a box left a month in an annex (the
goal row), that is the failure nobody sees.

`inputs/note-trois-points-solite.md` (point 3) and step 4 of
`inputs/note-architecture-taches-messages.md` give the approach: no task watchdog per thread (a
thread idle on its queue would trip it), but a liveness counter per thread, read by the
supervisor, which restarts the box when a thread has work waiting and makes no progress.

## Goals

1. Each watched thread has a liveness counter, bumped when it finishes a job or turns its loop, and
   a count of the work waiting for it.
2. The supervisor's one-second tick declares a thread stuck when its counter has not moved for its
   limit while work waits, logs it, writes a new reason and restarts the box (D58's path).
3. The HTTP server as a whole is checked by a periodic call of its own `GET /api/v1/health` over
   the loopback interface.
4. The new reasons are shown where the old ones are (the boot line, `GET /system/supervisor`, the
   Health card in the interface) and count toward the safe mode.

## Out of scope

- The `ota` thread, which hosts the supervisor's tick: it is not watched by this spec (a stuck
  tick watches nothing). Inbox line: watch the tick from the engine thread, or move the tick to a
  thread of its own (K6's task note).
- The console and `pair-watch` threads: the console waits on its UART by design; `pair-watch` only
  opens pairing and starts the update check, both visible when they fail.
- Short-lived job threads (backup, update, update check): scoped and joined by their caller.
- A thread that dies (a panic): panics abort and restart the box already (`panic`, D58).
- Saving the home before the restart: a stuck thread may hold the home lock, so the restart does
  not wait on it (R4).

## Requirements

### R1: The watch (core)

`crates/core/src/supervisor/watch.rs` (the supervisor becomes `supervisor/mod.rs` if it is a
single file today): an enum `Watched { Script, Recipe, Live, Workers, Server }`, **in this order**
(the root causes first: a hung script thread blocks the workers waiting on it, which must read
`script-stuck`, not `workers-stuck`), and a `Watch` check, pure and tested on the Mac:

- input at each tick: for each thread but `Server`, a snapshot `{ beats: u32, waiting: u32 }`;
- state: per thread, the last `beats` seen and the consecutive ticks it stayed the same while
  "work waits" (below); a tick where no work waits, or where `beats` changed, resets it to 0;
- output: the first thread, in the enum's order, whose count reaches its limit, with its reason.

"Work waits" is `waiting > 0`, except for `Workers`: `waiting == MAX_WORKERS` (every slot taken;
with fewer, a request still finds a worker, and a hung pool shows as all its slots taken, since
the slots refuse with 503 before anything waits in the queue).

Limits are counted in **ticks**, not in wall time: a late tick (the `ota` thread writes an update
chunk on the same thread as the tick, ota.rs:386) counts once, so a slow supervisor never declares
a thread stuck. Limits, in ticks of one second, each above the longest legitimate job:

| Thread | Limit | Why that long |
| ------ | ----- | ------------- |
| `Script` | 300 | every write of the API runs on it (http_server.rs:991), a restore or a script install included |
| `Recipe` | 900 | a recipe download may take 600 s (`Limits::DOWNLOAD`) |
| `Live` | 120 | one turn may wait 5 s per send, batch and ping, for 4 clients (about 40 s) |
| `Workers` | 120 | an upload of an update holds one slot for long; all four held and none finishing for 2 minutes is a hang |

`Server` has its own rule (R3). Once a thread is returned, the watch is **latched**: it returns
nothing more until the restart (no repeated log when a stop pending delays the restart, R4).
Fixed memory: 5 entries of a few words; nothing grows.

### R2: The counters (firmware)

`firmware/src/liveness.rs`: one `AtomicU32` beat and one `AtomicU32` waiting per watched thread,
statics (no allocation, readable from any thread).

| Thread | Beat | Waiting |
| ------ | ---- | ------- |
| `script` | a job finishes on the script thread | requesters of the script thread: incremented **before** taking `SCRIPT_THREAD`'s lock in `run_on_script_thread` / `on_script_thread`, decremented after the answer is received (or the send failed) |
| `recipe` | a job finishes on the recipe thread | the same around `RECIPE_THREAD` in `run_on_recipe_thread` |
| `live` | each turn of `live_loop` | the number of connected live clients (no client, no work) |
| `http-worker-0..3` | a worker finishes a job (`answer` returns) | the slots taken (a getter `Slots::taken()` added in `crates/core/src/api/slots.rs`) |

### R3: The health call over loopback

A thread of its own, `health` (spawned in `http_server::start` once the server runs, in safe mode
as in normal mode; its stack 6 KB in PSRAM through the job threads' spawn, no flash access from
it, D83), calls the box's own `GET /api/v1/health` every 30 seconds: a TCP connection to
`127.0.0.1:80`, `GET /api/v1/health HTTP/1.0` with `Host: 127.0.0.1` (the core takes it as a
local-network host, `Reach::Lan`), connect, write and read timeouts of 5 s each, the socket closed
after each call (HTTP/1.0, `Connection: close`).

- **Success**: any HTTP status line (200, 401, 503 of the safe mode or of full slots: the server
  answered).
- **Failure**: a refused connection, a timeout, no status line.
- **Neither**: a socket that cannot be made (`EMFILE`, `ENFILE`, `ENOMEM`: the sockets are shared,
  16 for 14 of the server and the TLS fetches): logged at debug, not counted.

The tick reads the consecutive failures and the ticks since the last call ended. The `Server` rule
is **off until one call has succeeded since boot** (a loopback that never worked logs `health:
loopback unreachable` once and restarts nothing). Once on, the server is stuck (`server-stuck`)
after 4 consecutive failures (about 2 minutes), or when no call has ended for 120 ticks (the
`health` thread itself hung).

### R4: The restart

When the watch returns a thread, the firmware logs `supervisor: <thread> stuck: no progress for
<n> s with <w> waiting` (warn), then calls the existing
`supervisor::last_rung_restart(reason, &detail, &mut || Ok(()))` (no save, as main.rs:231-235
already does): the reason in the RTC record, `supervisor: restarting the box after <reason>:
<detail>`, `esp_restart`. No save first (the stuck thread may hold the home lock; at most the last
2 seconds of unsaved definitions are lost, as with a power cut). A stop already asked (an update,
the console) wins: `last_rung_restart` returns, and the latch (R1) keeps the watch quiet.

### R5: The reasons

Five new reasons in the core, codes 11 to 15, counted toward the safe mode (`counts()` true):
`script-stuck` (11), `recipe-stuck` (12), `live-stuck` (13), `workers-stuck` (14), `server-stuck`
(15). They appear in the boot line, in `GET /api/v1/system/supervisor` (`bootCause`,
`lastIncident`), in the interface's texts (English and French, `supervisor.reason.<text>`), and a
`*-stuck` restart during an update's probation rolls the image back like any restart.

### R6: The test hooks (a build feature, never in a release)

A Cargo feature `watch-hooks`, in the core and the firmware, never in `default`, never in a
release build (`scripts/release.sh`, `.github/workflows/release.yml`: a check in
`scripts/check-docs.sh` or the release script's own test refuses it):

- a core route `POST /api/v1/test/hang/<thread>`, admin only, behind the core's gate, compiled only
  with the feature, answering 202 and returning a `Reply::Hang(Watched)` that the firmware acts on
  after the answer is sent (as `Reply::Restart`);
- the firmware sets a static `HANG` flag for that thread; the thread parks (sleeps forever) at its
  next job: `script` and `recipe` at their next job, each worker at its next job before releasing
  its slot, `live` at its next turn; `server`: the health call aimed at a closed port.

What makes the work wait is then the demo's: one write request for `script`, a catalogue request
for `recipe`, four requests for `workers`, a live client for `live`; nothing for `server`. Without
the feature the route does not exist (404). The hook image is installed by USB only
(`box.sh flash --image radio --keep-storage`), never as a signed update.

## Living spec delta

### docs/living-spec/README.md, "Supervises its engine"

- New: the box also watches its other threads (the `script` and `recipe` threads, the `live`
  thread, the HTTP workers, the HTTP server): a thread with work waiting that makes no progress
  for its limit (5 minutes for `script`, 15 for `recipe`, 2 for `live` and the workers; the
  server: its own health call failing for two minutes) restarts the box with the reason
  `script-stuck`, `recipe-stuck`, `live-stuck`, `workers-stuck` or `server-stuck`, counted toward
  the safe mode like the others; the log line `supervisor: <thread> stuck: ...`.
- New: a `health` thread calls the box's own `GET /api/v1/health` over `127.0.0.1` every 30
  seconds, in normal and safe mode; a loopback that never answered logs `health: loopback
  unreachable` once.
- Changed: the list of reasons gains the five above.

### No longer true

- docs/living-spec/README.md "The radio image watches its own engine" → "its engine and its other
  permanent threads".
- README.md:2143: a restart before an update's confirmation rolls the image back: the list (a
  panic, a watchdog, the last rung) gains "a stuck thread".
- README.md:2226 "The watchdog": stays true for the engine; a sentence points to the threads'
  watch.
- README.md:2235 `/system/supervisor`: its `bootCause` and `lastIncident` take the new texts.
- `ui/src/api/supervisor.ts:10`: the reason type gains the five texts.
- docs/architecture.md:54: the supervisor's description, if it says only the engine is watched.
- Searched for `supervisor`, `watchdog`, `Reason`, `stuck` in docs/ (roadmap and decisions
  excepted), README.md, CLAUDE.md, .claude/: to be completed at the build with what is found.

## Acceptance criteria

- [x] A thread with work waiting and no progress for its limit restarts the box with its reason
      (Mac tests of the watch, each thread).
- [x] An idle thread (no work waiting) is never declared stuck, however long it waits.
- [x] A late tick does not count missed seconds.
- [x] On the box, with the `watch-hooks` image, three hangs (script, server, then workers) each
      end in a restart whose next boot line reads `supervisor: boot after <reason>` (the third
      with `, safe mode`: 3 restarts in the hour), and `GET /system/supervisor` shows it.
- [x] The release image has no `/test/hang` route.

## Edge cases

- No live client: `live` is never stuck; slow live clients: a turn of up to 40 s is under 120.
- A long upload on one worker while the others answer: not stuck (3 slots taken at most).
- All four slots taken by legitimate long requests for more than 2 minutes with none finishing:
  declared stuck (accepted: four uploads at once do not happen on a box; the update is one).
- A recipe download of up to 600 s: under the 900 ticks.
- A script thread busy with a restore: under 300 ticks.
- The server not started (no Wi-Fi): no `health` thread, nothing checked; Wi-Fi lost after the
  start: if the loopback stops answering, the rule needs one success first, then 4 failures (to be
  read on the box: the spike of the demo).
- No socket free for the health call: neither success nor failure.
- A health call answered 503 (safe mode, full slots): the server answered, not a failure.
- Safe mode: the engine is stopped, the watched threads still run; a stuck one still restarts the
  box (a restart that counts; the safe mode's budget handles a loop).
- A stop asked (update, console restart) while a thread is declared stuck: the asked restart wins.
- Counters wrap at `u32::MAX`: compared for equality only, so a wrap is a change.

## Sowel contract

None: `GET /api/v1/system/supervisor` is Solite's own route (docs/sowel-subset.md); the new
reasons extend its `bootCause` and `lastIncident` texts.

## Decided in autonomy

- Liveness counters with a count of waiting work, read by the supervisor, rather than a task
  watchdog per thread (the note's point 3: an idle thread would trip a watchdog).
- Limits in ticks, not in time (a late tick counts once).
- One reason per thread (five codes), not one `thread-stuck` with a detail: the boot line and the
  interface say which part hung with no new field in the RTC record.
- The health call on a `health` thread of its own (6 KB in PSRAM): `pair-watch` runs only with
  the radio engine, not in safe mode; a plain TCP request, no HTTP client library.
- The limits of the table in R1 (each above the longest legitimate job), the `Server` rule off
  until a first success.
- No save before the restart (the stuck thread may hold the home lock).
- The proof on the box, not in QEMU: the QEMU image has none of the radio image's threads, nor its
  supervisor, nor a network (they are `cfg(feature = "radio")`); the watch's logic is tested on the
  Mac, the wiring on the box with a hook image (R6, USB only): three hangs, the third entering the
  safe mode (3 restarts in the hour), shown as such; then the normal image flashed back. The user
  allowed the flashes of this autonomous run (2026-11-30). A replacement of the roadmap's "done when" ("in QEMU"), recorded in D109.
- The `ota` thread left out (it hosts the tick): an inbox line.

## How the user will check it

On the box: the hook image flashed by USB with the storage kept; `POST /api/v1/test/hang/script`
then one write request; 5 minutes later the box restarts by itself, the next boot's line reads
`supervisor: boot after script-stuck, 1 restarts in the last hour...`; then `server` (about 2
minutes), then `workers` with four requests (2 minutes, the boot line ending `, safe mode`); the
Health card shows the reason. Then the normal image flashed back (a power-on clears the record).

Result, 2026-11-30, the Dongle Max, the radio image of this branch with `watch-hooks` (built with
both public keys, flashed by USB with `--keep-storage`), one serial capture across the three boots:

- `script`: hang, then one write request (`POST /integrations/solite/permit-join`): `supervisor:
  script stuck: no progress for 300 s with 1 waiting`, restart 313 s after the hook; next boot
  `supervisor: boot after script-stuck, 1 restarts in the last hour, 1 in the last day`;
  `/system/supervisor` `{"bootCause":"script-stuck","lastIncident":"script-stuck",...}`.
- `server`: hang: `supervisor: server stuck: 4 health calls failed, 0 s of silence`, restart 105 s
  after the hook (the loopback had answered before: the rule was on); `bootCause` `server-stuck`,
  2 restarts in the hour.
- `workers`: hang, then four `GET /zones`: `supervisor: workers stuck: no progress for 120 s with 4
  waiting`; next boot `supervisor: boot after workers-stuck, 3 restarts in the last hour, 3 in the
  last day, safe mode`, as expected.
- **Found by this run, not part of this spec**: the safe mode then crashed at once (`A stack
  overflow in task main`), on every boot, bare safe mode included: `safe_home` builds the home on
  the main task's 8 KB stack (the engine thread, 32 KB, builds it in normal mode). A pre-existing
  bug, fixed right after this spec (its own fix). The box was put back with the normal image of
  this branch by USB: `boot after power-on`, serving.
- The code-review fixes (the workers not counted behind a stuck script or recipe, the live flag,
  the `try_lock` refresh, the health call reading to the end, the recipe limit 900) came after this
  run; they are covered by the Mac tests, and the normal image flashed afterwards has them.

