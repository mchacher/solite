# Spec 104: update-check-hourly

## Context

Sowel shows an attached Solite's updates (software and recipes) on its card, its menu and its top
bar (mchacher/sowel#1377, PR mchacher/sowel#1378). It reads what Solite already knows:
`GET /api/v1/system/version`, `GET /api/v1/plugins` (`latestVersion`) and the
`system.update.available` event. Issue solite#194.

Solite seldom knows:

- **Software**: the automatic check (spec 039 R6) runs only when `update.autoCheck` is `"true"`;
  unset is off (D67). A box nobody looks after never learns of a release.
- **Recipes**: the catalogue (spec 042 R2) is held in RAM only, read when someone presses the
  Store's refresh (`POST /api/v1/plugins/store/refresh`) or before an install, and lost at each
  restart. Until then `GET /api/v1/plugins` names no `latestVersion`, so neither Solite's sidebar
  count nor Sowel sees a recipe update.

D67 kept the check off for two reasons. Privacy ("a box contacts the Internet only when its user
asked"): the user decided in issue 194 that a box checks by default, as Sowel does, and
`"false"` turns it off. Memory ("until the TLS session's memory has been measured on the box"): it
has been since: the check and the pull on the box (spec 039, D68's 20 KB thread), the catalogue read and an
install on the box (spec 042's box check, 2026-11-27), the internal RAM logged at each step
(spec 056). D133 replaces D67.

## Goals

1. A box with `update.autoCheck` unset checks for a release on its own, 10 minutes after the start
   and then every hour.
2. The same automatic check reads the recipe catalogue right after the manifest, so
   `GET /api/v1/plugins` names `latestVersion` without anyone opening the Store, also after a
   restart.
3. The Settings toggle shows the real state (on when unset).

## Out of scope

- An event when a recipe is installed, updated or removed (Sowel has none for its own plugins;
  if one is wanted, on both sides with the same name): a line in the roadmap inbox.
- A live refresh of Solite's sidebar recipe count: it shows at the next page load, as today.
- Installing anything automatically: the check only reports, as before.
- A first check sooner than 10 minutes after the start.

## Requirements

### R1: On by default

The automatic check runs unless `update.autoCheck` is `"false"`. Unset and `""` mean on. The
setting's values are unchanged (`"true"`, `"false"`, `""`; anything else 400
`Invalid value for update.autoCheck`). A factory reset (settings removed) turns it back on.

### R2: Every hour

The first automatic check stays 10 minutes after the start (monotonic clock); the next ones run
every hour (was 24 hours). A check whose ticket was taken waits the hour, whatever its result (a
failed read waits the next hour, was the next day). A busy session or an unset clock asks again a
minute later, as before. Turning it on again (from `"false"`) after the first 10 minutes checks at
the next minute, as before.

### R3: The catalogue read with it

The automatic check reads the recipe catalogue (the address `recipes.catalogue`, spec 042 R2.2)
right after the manifest, in the same job: the session's one-job mark (spec 042 R3.1) is held from
the manifest's start to the catalogue's end. Meanwhile, as during today's automatic check: a check,
a recipe job or a refresh is refused with 409 `Update check already in progress`, a pull with 409
`Update already in progress`, and a restart, a backup or a restore with the 409 of a running check
(`restart_refusal`, spec 043), for the length of both reads.

- The catalogue is read whether the manifest read succeeded or failed, and a failed catalogue read
  does not undo the manifest's result.
- A catalogue read keeps the list and its date (`catalogue.readAt`, the wall clock when the check
  started), exactly as a refresh does; a failed read keeps the last list and its reason
  (`catalogue.error`), as R2.4.
- The catalogue is skipped, with one log line, when the build has no recipe key (the refresh's
  503) or when the internal RAM refuses it exactly as it refuses a refresh (`internal_refusal`,
  spec 042 R4.2: the largest internal block against `RECIPE_INTERNAL_MARGIN`, plus
  `FETCH_STACK_BYTES` when the program keeps no `recipe` thread), read when the catalogue's turn
  comes. A build without script recipes (`script-recipes` off) has no catalogue step.
- It does not count for the refresh route's once-a-minute limit: a refresh right after an
  automatic check is accepted.
- It logs what a refresh logs (`recipes: catalogue read, <n> recipes (<url>)` or
  `recipes: catalogue read failed: <reason>`, and the `catalogue downloaded` and `catalogue read`
  RAM steps on the box).

### R5: No thread per check on the box

On the box, each thread started and ended loses about 176 bytes of internal RAM for good (D128);
once an hour would be about 127 KB a month, past the 64 KB floor. The automatic check (manifest
and catalogue) therefore runs on the permanent `recipe` thread (spec 045 R3), handed to it without
waiting; when that thread is busy or absent, the check is asked again a minute later
(`auto_check_postpone`), and only a box whose `recipe` thread could not start at boot falls back to
a thread started for the check (logged), and then checks once a day, not every hour (D128's
rhythm). D133 removes the automatic check from D128's list of
threads started per job. The Mac (host) keeps its thread per check (no such leak).

### R4: The toggle

The Updates card's checkbox (Settings > Version) is checked unless `update.autoCheck` is
`"false"`; checking writes `"true"`, unchecking `"false"`. Its label says what it does now:
"Check for new versions every hour (software and recipes)" / « Vérifier chaque heure les nouvelles
versions (logiciel et recettes) ». The interface's gzip budget (170 KB) moves by a few bytes.

## Living spec delta

### docs/living-spec/README.md

- Changed (settings list, "`update.autoCheck`"): `"true"` or `"false"`; off when unset → `"true"`
  or `"false"`; on unless `"false"`.
- Changed (Updates card): the checkbox "Check for a new version once a day" is `update.autoCheck`
  → the checkbox "Check for new versions every hour (software and recipes)", checked unless
  `update.autoCheck` is `"false"`.
- Changed ("The automatic check"): on unless `"false"` (unset and `""` mean on, D133); every hour
  (was 24 hours); failures wait for the next hour; it also reads the recipe catalogue right after
  the manifest, under the same one-job mark, skipped without a recipe key or with too little
  internal RAM, not counted for the refresh's once a minute; a failed catalogue read keeps the
  last list.
- Changed (the catalogue, "Runs script recipes"): held in RAM only, read by a refresh, before an
  install when none is held, and by the automatic check every hour → so after a restart it is
  held again after the first automatic check.
- Changed ("One job at a time"): the automatic check holds the session from the manifest to the
  catalogue (the refusals of R3, the restart's included).
- Changed (the box's threads, where the `recipe` thread is described): it also runs the automatic
  check.

### No longer true

- `docs/living-spec/README.md:1371`: "`update.autoCheck` (`"true"` or `"false"`; off when unset)"
  → on unless `"false"`.
- `docs/living-spec/README.md:2421`: "a checkbox "Check for a new version once a day"" → the new
  label, checked unless `"false"`.
- `docs/living-spec/README.md:2721-2726`: "turns it on (`"true"`; off when unset, `""` or
  `"false"`, D67)", "then every 24 hours", "its failures wait for the next day" → rewritten (R1 to
  R3, D133).
- `docs/living-spec/README.md:1865`: "It is held in RAM only, as entries read once per catalogue
  read" → adds who reads it.
- `README.md:95`: "`update.autoCheck` turns on a daily check" → "the box checks every hour for a
  new version and for recipe updates unless `update.autoCheck` is `"false"`".
- `docs/specs-index.md:45` (spec 039's row, "`update.autoCheck` (off)") stays: the index records
  what each spec built.
- `crates/core/src/update/release.rs:797, :809, :906`: "24 hours on", "not 24 hours", "daily when
  automatic" → one hour.
- `docs/sowel-subset.md:122` ("off by default (Solite's own, D67)"), and its D67 citations at
  :356, :386 → on unless `"false"`, D133.
- `docs/memory-budget.md:403-404` ("run at most about once a day … 64 KB in a year for the daily
  automatic check") → the automatic check runs on the `recipe` thread.
- `docs/roadmap.html:377` (inbox: "Revisit the default of update.autoCheck (off, D67)") → closed by
  spec 104; `:405` (`"true"`) checked and corrected if it states the default.
- `ui/src/components/version/VersionPage.test.tsx:141`: the old label → the new one.
- `docs/decisions.md` D67 and D128: not edited; D133 replaces D67 and amends D128's list.

## Acceptance criteria

- [x] A fresh box (setting unset) checks 10 min after start, then every hour; it sends
      `system.update.available` when it finds an installable release, and
      `GET /api/v1/system/version` answers `updateAvailable: true` with `latest`.
- [x] After that first automatic check, `GET /api/v1/plugins` names `latestVersion` for an
      installed recipe the catalogue has newer, without anyone opening the Store, also after a
      restart (next automatic check).
- [x] The Settings toggle shows on for an unset setting; turned off (`"false"`), no automatic check
      and no automatic catalogue read run.
- [x] A failed catalogue read keeps the last catalogue and does not stop the software check; a
      failed manifest read does not stop the catalogue read.
- [x] On the box: the automatic check runs on the `recipe` thread with the catalogue read, the
      internal RAM steps logged; after two automatic checks the internal RAM free is not lower by
      a thread's loss each, and the box keeps running.

## Edge cases

- Setting `""` (a saved empty value): on, as unset.
- No recipe key in the build: manifest only, one log line, no catalogue error recorded.
- Internal RAM too low when the catalogue's turn comes: catalogue skipped, logged; manifest result
  kept.
- Network down: both reads fail, logged; the last catalogue and the last cached manifest stay; the
  next try is one hour later.
- A refresh, a check or a recipe job asked during the automatic check: 409
  `Update check already in progress`; a pull: 409 `Update already in progress`; a restart: refused
  as during a check.
- The `recipe` thread busy when the check is due (box): asked again a minute later.
- A refresh just after the automatic check: accepted (not counted for its minute).
- The automatic check due while a recipe job runs: postponed a minute (unchanged).
- The thread cannot start on the box: postponed a minute (unchanged).

## Sowel contract

Nothing new is exposed: `GET /api/v1/plugins`' `latestVersion` (Sowel's `PluginInfo`,
`src/shared/types.ts`), `GET /api/v1/system/version` and `system.update.available` already exist.
The hourly rhythm is Sowel's own (`src/core/version-checker.ts`, `CHECK_INTERVAL_MS` 1 h). Sowel
has no setting to turn its check off; Solite keeps `update.autoCheck` (D67's Solite setting).

## How the user will check it

- **Mac**: `solite-host --sim … --serve`, with a recipe running at an older version than the
  catalogue's; after the first automatic check (10 minutes), the log shows the manifest and the
  catalogue lines, and `GET /api/v1/plugins` names `latestVersion` without the Store being opened;
  the Version page's toggle shows checked with the setting unset. Screenshots of the Updates card,
  Hybrid and Dark.
- **Box** (before the merge, one pass, `--keep-storage`): the same lines in the serial log after 10
  minutes, the internal RAM of the catalogue steps, `GET /api/v1/plugins` and
  `GET /api/v1/system/version` read once.

**Results.**

- Mac, 2026-12-06: the host built with a throwaway recipe key (outside the repository), a signed
  `motion-light` 1.0.0 uploaded, the catalogue never read (`catalogue.readAt` null, no
  `latestVersion`); 10 minutes after the start the automatic check read the manifest and the real
  catalogue (`readAt` 12:10:32Z), and `GET /api/v1/plugins` named `latestVersion: "1.1.2"` with no
  Store opened; the Plugins page showed the sidebar dots and « 1.1.2 Mettre à jour ». The Version
  page's toggle showed checked with `update.autoCheck` unset (Hybrid and Dark screenshots).
- Box, 2026-12-06 (the debug Dongle Max, radio image flashed once with `--keep-storage`,
  `update.autoCheck` unset on it): at 679 s the serial log showed `update: check: latest 0.12.0`,
  then `recipe install: catalogue downloaded internal 101695/93644`, `catalogue read internal
  95647/93644`, `recipes: catalogue read, 7 recipes`, and `recipe: thread stack 13876 of 20480
  bytes never used` (the check ran on the permanent `recipe` thread: 6.6 KB of its stack used, no
  `update-check` thread). The internal RAM's lowest stayed 91 KB; its free figure went from 95 to
  93 KB once the catalogue was held (its small strings are internal allocations of 512 bytes or
  less, D86). `GET /api/v1/system/version`: `latest` 0.12.0, `updateAvailable` false (the box runs
  the latest); `catalogue.readAt` 12:13:00Z; the box's `motion-light` is 1.1.2, so no
  `latestVersion`, as expected. `flash: 2 writes since boot` at 10 minutes (the boot's own). Internal
  RAM through the API after the first check: free 94,655, lowest 93,520 bytes.
