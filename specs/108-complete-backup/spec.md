# Spec 108: complete-backup

## Context

The `.slb` backup (D56) holds the home, the Zigbee network and the Wi-Fi. A box restored on an
empty storage (a box replaced, or moved to the 5 MB slots of spec 107) loses its installed script
recipes (the instances stay stopped, `Recipe not found`), its energy counters, its accounts and its
network setting. The user decided on 2026-12-06 to complete the backup before spec 107. Only the
link with Sowel stays out (it belongs to the box and its account, `sowel.json`).

## Goals

1. The archive also holds the installed script recipes, `energy.json`, the accounts (`auth.json`,
   `users.json`) and the network link setting.
2. A restore on an empty box gives back a box that runs as before, Sowel's link apart.
3. A restore on the same box behaves as today unless asked otherwise (accounts kept by default).

## Out of scope

- The recipes' state and logs (`recipe-state.json`, D121's note): roadmap inbox.
- The Sowel link (`sowel.json`).
- A new archive format: format 1 keeps its rules (an older release refuses an unknown file name).

## Requirements

### R1: New entries

The archive's closed list (`crates/core/src/backup/mod.rs` `ARCHIVE_FILES`) gains:
`energy.json` (plain, at most 8,128 bytes), `auth.json` and `users.json` (**encrypted**, as the
Zigbee and Wi-Fi files), and `link.json` (plain, the network link setting `{"link": "auto" |
"wifi" | "ethernet"}`, at most 256 bytes; on the box the file `/data/network.json`, which the
host does not have). Script recipe files are entries named `scripts/<id>.srs` (plain: they are
signed), one per installed recipe file, at most 8 (`MAX_SCRIPT_RECIPES`), each at most the signed
file's bound (`recipes/install/file.rs` `MAX_FILE_BYTES`), `<id>` matching the recipe id rule. The
file count and manifest bounds grow to hold them (`MAX_FILES`, `MAX_MANIFEST_BYTES`).

### R2: Export

The export writes every one of these that exists. On the box `energy.json` is read from its slots
(`energy.slots`, spec 096), never as a plain file.

### R3: Restore

- Scripts: each archive script file is staged and promoted; a box script the archive lacks is
  kept (a restore never removes a recipe). An archive without scripts (older) changes no script. A
  restore whose archive scripts plus the box's other scripts would pass 8 is refused: 400 `Too many
  script recipes (at most 8)`, nothing staged.
- `energy.json`: when present it replaces the box's counters (written to its slots on the box);
  absent, today's rule holds (the box keeps the counters of the equipments still there).
- Accounts: restored only with `?accounts=true` (`auth.json` with an account; `users.json` optional, see R5); without it the box keeps
  its own, as today (D56); the answer says whether they were restored (`"accounts": true|false`).
- `link.json`: restored only with `?wifi=true` (the box's hardware link travels with its Wi-Fi);
  the host ignores it. A `link.json` over 256 B or with an invalid value is never a reason to fail:
  the export leaves it out (logged), the restore ignores it (logged, not staged), with or without
  `?wifi=true`.
- An unknown name, a repeated one, a wrong encrypted flag, a script name that breaks the id rule
  or a ninth script: 400, nothing staged (as today's refusals).
- `discard`, the marker's parser and its step bound accept the new names.

### R4: Interface

The Backup page's restore gets a checkbox "Also restore the accounts" / « Restaurer aussi les
comptes », with its line in the confirmation ("the accounts and passwords of the backup replace
the box's own"); the request adds `?accounts=true`. French and English.

### R5: Precisions (spec review)

- **Removals**: the "absent from the archive removes the box's own" rule (`restore.rs:349-354`)
  covers only the 8 home files (devices to settings); an archive without `energy.json`,
  `link.json`, accounts or scripts never removes the box's ones (tested with an older archive).
- **Names**: the name buffer grows to 48 bytes (`scripts/` + a 32-character id + `.srs` is 44); a
  script entry's id follows the installed-id rule (`[a-z0-9-]`, 1 to 32 characters, no `/` or
  `..`); at most 8; the marker carries `promote scripts/<id>.srs` and its parser applies the same
  rule and bound (a marker naming `scripts/../auth.json`, `scripts/a/b.srs`, an uppercase id or a
  ninth script is discarded whole).
- **Bounds**: `MAX_FILES` = 22 (14 fixed names + 8 scripts), the marker's step bound follows;
  `MAX_MANIFEST_BYTES` = 8192; each new entry is refused at restore over its own bound
  (`energy.json` 8,128 B, `auth.json` and `users.json` 4 KiB each, `link.json` 256 B, a script the
  signed file's bound; `link.json` alone is not refused over its bound or value, it is ignored).
- **Staging**: staged scripts are `scripts/<id>.srs.restore`; the adapters create `scripts/` when
  missing; `discard` also removes every `scripts/*.restore`; an interrupted `apply_pending` runs
  again at the next start and finishes (promote is idempotent).
- **Energy on the box**: export reads `energy.json` through the slots (`slot_files::read`);
  `promote` writes the staged text through the slots and removes the staged file; `apply_pending`
  runs at the start before anything reads or saves energy, so no save comes between.
- **Accounts**: with `?accounts=true` the archive must hold `auth.json` with an account, otherwise
  400 (`Backup holds no account to restore`), nothing staged (a box never returns to its first
  setup through a restore). `users.json` is optional (a box with one account has none): an archive
  without it removes the box's own `users.json`, so the archive's accounts replace the box's. Sessions and refresh tokens are in RAM
  and end at the restart; the restored admin password is the backup's; the confirmation text says
  so. The Sowel link follows its own rule: kept when its account still exists after the restore,
  dropped (logged) otherwise.
- **Host**: has no `link.json` (ignored on restore); the archive's `zigbee.json` stays the host's
  `network.json` (no clash with `link.json`).
- **Another key**: a restored script signed with another key is kept on the flash and refused at
  load as today (`recipes: script <id>: ...` logged, its instances stopped).

## Living spec delta

### docs/living-spec/README.md ("Backs up and restores the whole box", ~1394-1475)

- New: the archive holds the installed recipes, the energy counters, the accounts (encrypted) and
  the network link setting; `?accounts=true`; `link.json` restored with `?wifi=true`; the file
  bounds.
- Changed: "The archive holds no script recipe file ... stay stopped" → a restore brings the
  recipes back; "energy counters are not in the archive" → restored when present; "Never in it:
  ... the accounts ... the network setting" → in it, restored on request; "more than 9 files" →
  the new bound; the older-release refusals list gains the new names.
- "Counts energy": its restore sentence follows.

### No longer true

Search `docs/` (living spec, `sowel-subset.md:201-202,561-562`), `storage.rs:49-51`'s comment ("Not
in the backup"), the UI's restore texts; D56 (accounts and network setting "never") and D121
(energy out) are replaced by D137, not edited.

## Acceptance criteria

- [x] A full box (with 2 installed scripts, energy counters, 2 accounts, link "wifi") exported and
      restored into an empty box with `?wifi=true&accounts=true` gives byte-identical files.
- [x] Without `accounts=true` the empty box keeps its own account; without `wifi=true` its link.
- [x] A restore onto a box with a third script keeps it.
- [x] The refusals of R3 tested; older archives (no new entries) restore as today.
- [x] On the box: export, then restore the same box with `?accounts=true&wifi=true`, every recipe
      instance running after the restart, the energy counters and the login unchanged.

## Edge cases

- No script installed, no energy file, no `users.json`: entries absent, restore unchanged.
- Eight scripts at their bound: about 263 KB, within the 2 MiB archive (tested at the bound).
- A script signed with another key (archive from another build): restored, then refused at load as
  today (logged, the instance stopped).
- The confirmation at the box (presence window) is required as today.

## Sowel contract

None: Solite's own format (D56, D89).

## How the user will check it

Mac: the export/restore tests and a host round trip. Box (reads plus one restore of its own
backup, no house command): export, restore with both flags, the recipes running and the counters
there after the restart.

**Result (2026-12-06, the debug Dongle Max, flashed once with `--keep-storage`, reads plus one
restore of its own backup).** Export 200, 22,138 bytes. The restore first answered 409 `Pairing in
progress` (the boot's 180 s pairing window, as specified), then at 18:24 200 `{"accounts": true,
"files": 9, "wifi": true}`; after the restart the login with the restored account worked,
`motion-light` 1.1.2 was ready with its instance enabled, the home had its 2 devices, 2 equipments
and 1 zone, the Sowel link was still attached (same account), the internal RAM's lowest 94,540
bytes. The empty-box path (scripts, energy, accounts, link brought back) is covered by the core and
host tests (the debug home has no energy meter).
