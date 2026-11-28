# Architecture: Spec 062

One line in `crates/core/src/backup/mod.rs`: `ARCHIVE_FILES` gains `modes.json` (plain), `MAX_FILES`
goes from 7 to 8, the manifest comment follows. The export walks `ARCHIVE_FILES` and the restore
looks names up in it, so neither changes. The restore's removal loop covers every plain file of the
list, so an archive without `modes.json` removes the box's. The host and the firmware do not list
the archive's files (`BackupFiles` maps names; `grep ARCHIVE_FILES` finds only the core). The
memory ceiling is untouched: a file is streamed through the 4 KB buffer; `memory_worst_case.rs`'s
header names the new count.
