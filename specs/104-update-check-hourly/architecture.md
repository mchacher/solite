# Architecture: Spec 104

## Overview

```
watch loop (host serve.rs / firmware radio_engine.rs pair-watch), once a minute
  └─ lock(home).auto_check_ticket(wall, mono) -> Option<AutoCheck>      (under the lock)
       enabled = setting != "false"; due on mono; begin(Kind::Auto) holds the one-job mark
       catalogue = Some(url, wall) when the recipe key is set
  └─ host: std::thread per check (no leak on the Mac)
     box: handed to the permanent `recipe` thread with try_send (FETCH_STACK_BYTES, internal,
          core 0, D128); full or absent channel -> auto_check_postpone; no recipe thread at
          all (boot failure) -> job_thread "update-check" as before, logged
       AutoCheck::run(home, fetcher, pacing, Limits::CHECK)
         1. manifest: ReleaseTicket::refresh (cache, event)               (no lock held)
         2. catalogue: lock -> internal_refusal? -> unlock -> fetch + parse -> lock -> keep / failed
       drop -> mark released
```

The automatic check stays one job under one mark (`Kind::Auto`), so nothing else can start
between the manifest and the catalogue. The decision of what runs lives in the core; the two
callers only change the call (`check_auto(...)` → `run(&home, ...)`) and pass the home's `Arc`.

## Data

- `AUTO_EVERY_MS`: 86 400 000 → 3 600 000 (ms, monotonic). `AUTO_FIRST_AFTER_MS` and
  `AUTO_RETRY_MS` unchanged.
- No new stored data. The catalogue (at most 32 KB, `MAX_CATALOGUE_BYTES`, 32 entries) is now held
  after the first automatic check instead of only after a refresh; `memory_worst_case.rs` already
  counts it as held, so the worst case does not move.
- `last_catalogue_ms` (the refresh route's pace) is not noted by the automatic read.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/update/release.rs` | `AUTO_EVERY_MS` one hour; comments; `ReleaseTicket::check_auto` kept as the manifest step (or made `pub(crate)` for `AutoCheck`) |
| `crates/core/src/home/release_ops.rs` | `auto_check_ticket` returns `Option<AutoCheck>`: enabled unless `"false"`; `AutoCheck { ticket, catalogue: Option<(url, wall)> }` and `AutoCheck::run(self, home: &Mutex<Home>, fetcher, pacing, limits)` |
| `crates/core/src/recipes/install/job.rs` | The body of `read_catalogue` moved to a `pub(crate)` function taking the url, wall, fetcher, pacing, limits and the probe, used by the refresh and by `AutoCheck` |
| `crates/core/src/home/install_ops.rs` or `script_install.rs` | A `pub(crate)` accessor for the internal-RAM refusal and the key presence, if not reachable |
| `crates/host/src/serve.rs` (~844) | Passes `Arc::clone(&home)` into the thread, calls `run` |
| `firmware/src/http_server.rs` (~180-290) | `RecipeWork` becomes an enum: the request's job (as today) or the automatic check (`AutoCheck` and the home, nobody waits); `recipe_loop` runs either; a `pub fn` hands an `AutoCheck` over with `try_send`, giving it back when the channel is full or absent |
| `firmware/src/radio_engine.rs` (~636) | Hands the check to the `recipe` thread; postpones on a full channel; falls back to the `update-check` thread only when no `recipe` thread runs |
| `docs/sowel-subset.md`, `docs/memory-budget.md`, `docs/roadmap.html` | The sentences of "No longer true" |
| ui budget | A label and one condition: a few bytes of the 170 KB gzip |
| `ui/src/components/version/UpdatesCard.tsx` (77) | `checked={settings["update.autoCheck"] !== "false"}` |
| `ui/src/i18n/messages.ts` (458, 1180) | The label, EN and FR |
| `crates/core/tests/release.rs` | Default-on, interval, failure tests (plan) |
| `crates/core/tests/recipe_install.rs` | Catalogue-by-auto-check tests (plan) |
| `ui/src/components/version/VersionPage.test.tsx` | Toggle tests |
| `docs/living-spec/README.md`, `README.md`, `docs/decisions.md` (D133) | Delta |

## Reused

- `Releases::auto_ticket` / `begin(Kind::Auto)` / the ticket's `Drop` for the mark (spec 039 R6).
- `Home::recipe_ticket`'s checks for a refresh (key, internal RAM), without its pace and without a
  second mark (the auto mark already holds the session).
- `read_catalogue`'s fetch, parse, `keep_catalogue`, `catalogue_failed` and RAM steps (spec 042,
  056).
- Tests: `auto_world` / `auto` helpers (`crates/core/tests/release.rs:2214`), `FakeFetcher`
  (`crates/core/tests/recipe_install.rs:174`), the `latestVersion` tests (`:1267`, `:1290`).

## Memory and threads (box)

The whole automatic check runs on the permanent `recipe` thread (FETCH_STACK_BYTES, internal RAM,
core 0), the thread that already reads the catalogue for a refresh: no thread is started per
check, so D128's 176-byte loss does not repeat hourly. The one-job mark keeps a recipe job or a
refresh from being queued meanwhile (the core answers 409 before the worker sends). Two TLS
sessions follow each other each hour (each ended before the next). `internal_refusal` is reused
unchanged: with the `recipe` thread kept, it asks only the TLS margin. The catalogue step is
`cfg(feature = "script-recipes")`. The box pass reads the internal RAM at the catalogue steps and
the `heap:` line after two automatic checks.
