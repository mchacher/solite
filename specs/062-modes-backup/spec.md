# Spec 062: the modes in the backup

Written on 2026-11-29 from the roadmap inbox line "Modes in the backup" (spec 061 added
`modes.json`, the full backup of spec 035 does not hold it). The user is asleep: every decision
below is taken autonomously, for the user's review.

## Context
`/backup` (spec 035, D56) exports `devices.json`, `zones.json`, `equipments.json`, `recipes.json`,
`settings.json` and the two encrypted secrets. A restore replaces the home's files with the
archive's. `modes.json` is not in the list, so a restore leaves the box's modes as they were: the
saved home and the restored one disagree.

## Goals
- `modes.json` is a file of the archive (stored plain, like the other home files): an export holds
  it when the box has written it, a restore brings it back.

## Out of scope
- Anything else in the archive; the format number stays 1; the bounds other than the file count.

## Requirements
### R1: the file
- `ARCHIVE_FILES` gains `modes.json` (plain), after `equipments.json`; `MAX_FILES` is 8 and the
  manifest bound (4096 bytes) still holds eight entries.
- `modes.json` is at most `MAX_MODES` modes, far under `MAX_FILE_BYTES` (1 MiB, not raised).

### R2: an archive without `modes.json` (decision)
- An archive written before this spec has no `modes.json`. Its restore follows the rule of every
  home file the archive lacks (spec 035): the box's own file is removed, so the box restarts with
  no mode. The home is the archive's; keeping the box's modes would mix two homes.

### R3: an older release (decision, D54)
- D54 asks that a stored file's format stay readable by the previous release; it says nothing of
  the archive, whose rule is strict on purpose (spec 035: an unknown file name is refused, as is a
  seventh-plus file). Every file added to the archive since has been refused by older releases the
  same way. Decision: the same here. A release before 062 refuses an archive that holds
  `modes.json` (`Invalid backup: unknown file modes.json`), with nothing changed; documented in the
  living spec. The file is not optional on the export side (an exporter that left it out would
  silently lose the modes at the restore).

## Test plan
| Scenario | Test |
| --- | --- |
| an export of a full box (8 files) restores byte for byte, 8 files counted | `full_backup.rs` round trips |
| the modes come back and load | `the_modes_are_exported_and_come_back_on_a_restore` |
| an archive without modes removes the box's modes | `an_archive_without_modes_from_before_spec_061_...` |
| more than 8 files refused; interrupted application finishes 8 | `full_backup.rs` |

## Living spec delta
`docs/living-spec/README.md`, backup section: the file list, the "8 files" bound, the removal rule
for a missing `modes.json`, the older release's refusal.

Box (2026-11-29, release 0.5.0): the release installed and confirmed; the archive's restore is
covered by the tests (the box's backup needs its password, not run unattended). Spec 062 is done.
