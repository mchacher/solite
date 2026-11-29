# Spec 068: Settings as Sowel's

## Context

The user (2026-11-29): the Settings page mixes everything on one page and drifts from Sowel's: it
must follow Sowel's strictly (tabs, badges, the update's UX). The Resources card is a good idea
but unreadable: a synthetic view, simple bars in % coloured green, orange or red, the detail one
level down. A mock-up was made as an artifact and approved by the user on 2026-11-29 (two tabs,
General and System; the backup on its own page; the version badge; the update overlay; the
Resources as four bars). No middle dot and no em dash in what the interface shows.

First part of "the interface exactly as Sowel's" (roadmap, Next). The zone page (spec 069) and a
zone's modes (spec 070) follow.

## Goals

1. The Settings page in Sowel's tabs: **General** and **System**, Sowel's tab bar and `?tab=`.
2. Sowel's update UX: the version badge beside the title, the update pill in the top bar, the red
   dot on the Settings icon, the confirmation dialog, the full-screen update overlay.
3. The Resources as four bars in % with a colour, a summary badge, and their detail one click away.
4. The backup on its own page in the Administration block, as Sowel's `/backup`.
5. No middle dot and no em dash in the texts of these pages.

## Out of scope

- Sowel's Account, Energy, Solar and Administration tabs: the box has no account settings (one
  password), no tariffs, no solar, no users. Nothing of them is shown.
- Sowel's local backups (made before each update) and its RestartToast after a location change
  (the box applies the location at once): Sowel features the box lacks.
- Sowel's UpdatesSheet (plugins with updates): the plugins' updates keep their badge on Plugins.
- The middle dots of the other pages: they go with the page they belong to (spec 069 for the zone
  page and the equipments).

## Requirements

### R1: Tabs

- The page title "Réglages" / "Settings" with Sowel's `TOP_LEVEL_H1` class, the version badge (R2)
  on the right of the same row, as Sowel's header row.
- Under it, Sowel's tab bar (its classes, `role="tablist"`, `role="tab"`, `aria-selected`, the bar
  that scrolls on a phone with the active tab shown): **General** then **System**. Ids `general`
  and `system`. The tab opened is read from `?tab=` in the page's hash
  (`#/settings?tab=system`) when the page opens and at each change of the hash (so the top bar's
  pill opens System from Settings too); an unknown value opens General. A click changes the tab
  and does not write the URL (as Sowel's). The login screen keeps the hash, so `?tab=` survives it. Sowel's `lib/settings-tab.ts` is ported, cut to the two ids.
- Content `max-w-[720px]`, each tab `space-y-6`, each card `<section className="card p-5">` with
  Sowel's `h2`.
- **General**: the Home card (unchanged, Sowel's), then the Link with Sowel card (unchanged). The
  "Today" line of the Home card reads "Lever 08:12, coucher 16:58, il fait jour" / "Sunrise 08:12,
  sunset 16:58, day": commas, no middle dot.
- **System**: Resources (R4), Health (the Supervisor card, renamed "Santé" / "Health", its
  content unchanged), Updates (R3), then "Redémarrer et réinitialiser" / "Restart and reset": the
  Restart button (R2.6) and the Factory reset button with their dialogs (Factory reset's
  behaviour unchanged; it moves from the page's foot to this card).

### R2: Version badge, update overlay and pills

1. **Version badge** (Sowel's `VersionBadge`, Settings header): nothing until `GET
   /api/v1/system/version` answers; then the pill `vx.y.z` (`current`), the check button (refresh
   icon, spinner while it runs, `POST /api/v1/system/version/check`, then the version read again)
   and, when `updateAvailable` and `latest`, the red `vx.y.z` button of the new version. Under the
   header row, after a check, one short line for 5 s: "À jour" / "Up to date" when nothing newer is
   found (Solite keeps today's feedback, Sowel shows none), or the server's text for a refusal
   (429, 503, 500, 409).
2. **minVersion** (Solite's, Sowel has none): a release whose `minVersion` is above the running
   version is not "available": no red button, no pill, no dot; the badge's title says "Cette
   version ne s'installe pas directement depuis celle-ci : voir ses notes" with the notes link.
   `GET /system/version` gives no `minVersion`: its `updateAvailable` is already false for such a
   release, so the interface reads "blocked" as `latest` newer than `current` with
   `updateAvailable` false; the box's `system.update.available` event is sent only for an
   installable release.
3. **Confirmation** (Sowel's dialog): its title, what happens (the box downloads, installs,
   restarts in about a minute, goes back by itself if the new version does not start, the user
   logs in again), a "Notes de version" / "Release notes" link (`releaseUrl`, a new tab, absent
   when null or `""`), Cancel and Update.
4. **Update**: the click closes the dialog and opens the update overlay at once (the box's `POST
   /api/v1/system/update` answers only once the image is downloaded and installed, up to about
   10 minutes); the request runs under it. A refusal (400, 409, 413, 429, 503) closes the
   overlay and opens the dialog again with the server's text. A network error during the request
   keeps the overlay (the box may be restarting): its polling decides.
5. **Update overlay** (Sowel's `UpdateOverlay`, mounted once at the root of the app, above every
   page and the login screen): `fixed inset-0 z-[100]`, Sowel's spinner, "Mise à jour en cours" /
   "Update in progress", "Solite se met à jour. La page va se recharger automatiquement dans
   quelques instants." / "Solite is updating. The page will reload by itself in a few moments.";
   under it the box's last `system.update.progress` message; after 3 minutes a "Recharger
   maintenant" / "Reload now" button, the polling going on. It shows while the store's
   `inProgress` is true: set by the click of R2.4, by a `.sup` upload's start (R3), by the
   Restart (R2.6), and by any `system.update.progress` event (so a browser that did not start the
   update shows it too, from the box's first `writing` step; the box sends no event while it
   downloads). It polls `GET /api/v1/health` every 3 s and once at each reconnection of the live
   stream, never two at once, each with a 5 s timeout, errors ignored, and reloads the page as
   soon as Sowel's `isSwapDone` says the box answering started after the one that was running (the
   uptime). After a restart the session has ended, so `/health` gives no `version`: the uptime is
   the signal. An image that does not start rolls back to the old one: that is a restart too, the
   page reloads and the badge shows the old version.
6. **Restart** (System tab): after the confirmation, `POST /api/v1/system/restart`; its 200 opens
   the overlay with "Redémarrage en cours" / "Restarting" and "La box redémarre. La page va se
   recharger automatiquement dans quelques instants." / "The box is restarting. The page will
   reload by itself in a few moments." (Solite's strings: Sowel has no restart title). A refusal
   (409, 501) shows its text under the button and no overlay.
7. **Failed overlay** (Sowel's): shown on a `system.update.error` event (`error` is the text shown,
   `operation` is `update`) or on the update request's 500 after the overlay opened: the warning
   icon, "Échec de la mise à jour" / "Update failed", the text (always shown: the box has one
   account, no roles), Solite's hint "La box fonctionne toujours avec la version précédente." /
   "The box still runs the previous version.", and Close, which clears the failure and `inProgress`.
8. **Top bar pill** (Sowel's `HeaderPill`, info tone): "1" with the refresh icon when an
   installable update is available, title "1 mise à jour disponible" / "1 update available",
   linking to `#/settings?tab=system`. **Sidebar dot**: Sowel's red dot on the Settings icon while
   one is available. Both read the store, filled at start by `GET /api/v1/system/version` and by
   `system.update.available` events (Sowel's `useUpdateAvailable`). A box that cannot be read
   shows neither.

### R3: Updates card (System)

The settings the box has and Sowel's header does not: the checkbox "Vérifier chaque jour s'il y a
une nouvelle version" (`update.autoCheck`, saved at once), "Advanced" with the manifest address
(`update.manifestUrl`, unchanged), and "Installer un fichier signé (.sup)": the file input, Install
(unchanged): its start sets `inProgress` (the overlay opens), its refusal (400, 413, ...)
closes the overlay and shows the server's text under the input as today. The version line, the four status lines and
the polling of the old card are gone: the badge (R2) and the overlay say them.

### R4: Resources (System)

- **Four bars** in % of their total, each with its label and its % on the right:
  - "Mémoire" / "Memory": the PSRAM used, `(total - free) / total`;
  - "Mémoire rapide" / "Fast memory": the internal RAM used, `(total - free) / total`, with the
    internal RAM's total, new in `GET /api/v1/system/resources` (`internal.total`, R5);
  - "Recettes" / "Recipes": the shared script runtime held against its limit (`runtime.held /
    runtime.limit`); "7 recettes installées sur 8 possibles" counts the `scripts` rows whose
    `source` is `installed` against `MAX_SCRIPT_RECIPES` (8), given by the resources as
    `runtime.recipes` (new, Solite's);
  - "Stockage" / "Storage": `storage.used / storage.total`.
  A bar whose figures are missing (`null`, the Mac's host, a box without the total) is not shown.
- **Colour** of a bar and its %: green below 70 %, orange from 70 % to 85 % included, red above
  85 % (Sowel's success, warning and error tokens). The colour uses the exact value, the text is
  rounded to the unit (69.6 % is green and reads "70 %"). Every % is held between 0 and 100; a
  total or limit of 0 or `null` hides that bar.
- **Summary badge** at the right of the card's title: the worst colour of the bars shown, "Tout va
  bien" / "All good" (green), "À surveiller" / "Watch" (orange), "Critique" / "Critical" (red); no
  badge when no bar is shown.
- Under the bars, the legend of the three colours and a "Voir le détail" / "Show details" link that
  opens the detail in place ("Masquer le détail" / "Hide details" closes it).
- **Detail**: under each bar one line of figures ("878 Ko sur 2 048 Ko. Au plus haut depuis le
  démarrage : 45 %" for the PSRAM, the highest being `(total - minFree) / total`; "100 Ko libres, 85 Ko au plus bas" for the
  internal RAM; "555 Ko sur 896 Ko. 7 recettes installées sur 8 possibles" for the recipes;
  "148 Ko sur 7 964 Ko" for the storage); then "Chaque recette": one bar per script recipe, its
  name (the recipe's name from the plugins list, its id when none), the % of its own limit
  (`held / limit`) with the same colours, no version. A recipe refused or failed shows its state
  and its reason in the error colour instead of a bar. The catalogue's last read and its error, as
  today, at the foot of the detail. The detail drops today's PSRAM reserve marker, a recipe's
  version, source, instances and call times (the user found the card too technical); the API
  still gives them.
- The figures are read once when the System tab opens, as today.

### R5: The internal RAM's total and the recipe count

`GET /api/v1/system/resources`'s `runtime` gains `recipes` (8, the number of script recipes the
engine holds at most) and `internal` gains `total` (bytes), both Solite's (the route is Solite's,
in `docs/sowel-subset.md`'s Solite-only list). `total`: the box reads it once from
ESP-IDF (`heap_caps_get_total_size(MALLOC_CAP_INTERNAL)`); the host and a box that does not give it
answer `null` for the whole `internal` object as today. Nothing is stored; the memory worst case
does not change.

### R6: The Backup page

The Backup card leaves Settings for its own page, `#/backup`, in the Administration block of the
sidebar (after Plugins, the entry "Sauvegarde" / "Backup" as Sowel's `nav.backup`, active on
`#/backup`), the page titled "Sauvegarde et restauration" / "Backup and restore" as Sowel's
`backup.title`: the card's content and behaviour unchanged (export with a password and its
confirmation, restore with a file, its password, the Wi-Fi box and the confirmation).

### R7: Texts

The texts of Settings, Backup, the overlay and the pills hold no middle dot (U+00B7) and no em
dash (U+2014): the messages of the prefixes `settings.`, `resources.`, `supervisor.`, `update.`,
`backup.`, `restart.`, `sowel.` and `factoryReset.`, French and English, checked by a UI test, and
the texts these components join themselves (today's ` · ` in `ResourcesCard.tsx` and
`SettingsPage.tsx`, whose tests change with them).

## Living spec delta

### docs/living-spec/README.md, "Shows the home in the browser"

- Changed: the **Settings** item is rewritten: two tabs (General: Home, Link with Sowel; System:
  Resources, Health, Updates, Restart and reset), `?tab=`; the version badge and its confirmation;
  the update overlay over every page (polls `/health`, reloads); the top bar's update pill and the
  sidebar's dot; the Resources as four bars with their colours, the summary badge and the detail;
  the Updates card without the version line and its polling.
- Changed: the Restart card's wait ("polls `GET /api/v1/system/version` every 2 s... after 90 s")
  → the update overlay's wait (R2).
- New: the **Backup** page (`#/backup`, Administration), the former Backup card.
- Changed: the Resources card's description (bars per memory with markers, rows with version and
  call times) → R4.
- Changed: the Supervisor card is titled Health.
- Changed: the Factory reset card (at the foot of the page) → the "Restart and reset" card of the
  System tab, its behaviour unchanged.

### docs/living-spec/README.md, the API table and "Updates itself from a signed file"

- Changed: `GET /api/v1/system/resources`'s `internal` has `total`, its `runtime` has `recipes`.
- Changed: step 6 "Install from the Settings page's Firmware update card" → from the version badge
  of Settings, or a `.sup` in the System tab's Updates card.

### No longer true

- `docs/living-spec/README.md` 1551-1628: the Settings item's Backup, Firmware update, Resources,
  Supervisor and Restart cards and the update events "in the card" → rewritten as the delta says.
- `docs/living-spec/README.md`, "Updates itself from a signed file", step 6 → the badge or the
  `.sup` of the System tab.
- `docs/release.md` 239: "Settings, the Firmware update card" → "Settings, the version badge or
  the System tab's Updates card".
- `README.md` 88: the Firmware update card → the same.
- `docs/release-notes.md` keeps its history (past releases), unchanged.
- Any other "Supervisor card", "Resources card", "Backup card", "Firmware update card", "Restart
  card" found by the search of the feature skill (3.4) at build time.

## Acceptance criteria

- [ ] Settings shows two tabs, General and System; `#/settings?tab=system` opens System.
- [ ] The version badge shows the running version; with a newer release, the red button opens the
      confirmation, and Update shows the overlay until the box is back, then the page reloads.
- [ ] With an update available, the top bar shows the pill and the Settings icon its red dot.
- [ ] The Resources show four bars in %, green, orange or red by the thresholds, the summary badge,
      and the detail with one bar per recipe and no version.
- [ ] The backup is on its own page in Administration; Settings has no Backup card.
- [ ] No middle dot or em dash in these pages' texts.
- [ ] On the box: the four bars with the real figures, the internal RAM's total read.

## Edge cases

- `GET /system/version` fails or the box is the Mac's host: no badge, no pill, no dot; the rest of
  the page works.
- `latest` with `minVersion` above the running version: no red button.
- A total of 0 or a used figure above the total: the % is held between 0 and 100.
- The update overlay polls a box that never comes back: the reload button after 3 minutes, the
  polling goes on.
- Another browser started the update: the overlay shows here from the box's first progress event
  (none during the download).
- The update request loses its connection: the overlay stays and polls; the reload comes with the
  restart.
- The new image does not start and the box rolls back: the restart reloads the page, the badge
  shows the old version.
- A restart's or an update's failure after the overlay opened: the failed overlay; Close clears it.
- The live stream reconnects to the same box (no restart): the overlay does not reload (Sowel's
  `isSwapDone`).
- `?tab=` holds something else, or nothing: General.

## Sowel contract

Mirrors Sowel's UI files (commit of `../sowel` at build time): `ui/src/pages/SettingsPage.tsx`
(tabs, `VersionBadge`), `ui/src/lib/settings-tab.ts`, `ui/src/components/system/UpdateOverlay.tsx`,
`ui/src/lib/update-swap.ts`, `ui/src/components/layout/HeaderPill.tsx`, `ui/src/hooks/useUpdateAvailable.ts`,
the Sidebar's dot, `ui/src/pages/BackupPage.tsx`'s title, and Sowel's `settings.tabs.*`,
`update.*`, `backup.title` strings. The API is unchanged apart from `internal.total` in
`/system/resources`, Solite's own route. Divergences, decision D95: two tabs only, a System tab of
Solite's own (Sowel has none: its version lives in the header and its health nowhere in
Settings), the Resources' bars, the overlay opened at the click (the box's update request blocks),
the restart overlay and its strings, `minVersion` (Sowel has none), the "Up to date" line after a
check, the failure text shown to everyone (no roles), `internal.total` and `runtime.recipes`.

## Decisions taken for the user (2026-11-29, overrulable)

- The Restart's overlay says "Redémarrage en cours" (a new Solite string).
- A check that finds nothing says "À jour" for 5 s (today's feedback kept; the user asked Sowel to do the same: Sowel issue #1344).
- The Resources' detail drops instances, call times, source and the PSRAM reserve marker.

## How the user will check it

On the Mac (`cargo run -p solite-host -- --sim scenarios/garage.json --serve`, `cd ui && npm run
dev`): the two tabs, the badge, the Resources (the host reads no memory and no storage total: only Recipes
shows), the Backup page. On the box after the release: the four bars with the real figures, an
update from the badge with the overlay until the reload.

Box (2026-11-29, release 0.11.0 over the air from 0.10.0, updated by the user from the old
Settings page): `GET /system/resources` gives `internal.total` (375,499 B) and `runtime.recipes`
(8); `/health` answers 0.11.0. The four bars read 43 % (PSRAM), 74 % (internal RAM), 62 %
(recipes), 2 % (storage): the internal RAM's bar is orange at rest (Wi-Fi, radio and system hold
most of it from the start), so its colour rule moves to spec 069 (a threshold of its own, from
the free RAM the box needs). The tab bar's margin, copied wrong (`md:-mx-6`), is fixed (#122).
The update overlay is seen with the next release, installed from the badge. Spec 068 is done.
