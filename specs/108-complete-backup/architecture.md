# Architecture: Spec 108

## Overview

`crates/core/src/backup/` keeps its archive format 1 and its closed list; the list gains fixed
names (`energy.json`, `auth.json`, `users.json`, `link.json`) and a bounded family of names
(`scripts/<id>.srs`). The `BackupFiles` adapters (host `crates/host/src/backup_files.rs`, box
`firmware/src/backup_files.rs`) map names to their files: on the box `energy.json` goes through its
slots (`slot_files`), `link.json` is `/data/network.json`; on the host `link.json` does not exist
and the archive's `zigbee.json` stays the host's `network.json` (no clash).

## Data

| Entry | Stored | Bound | Restored |
| --- | --- | --- | --- |
| `scripts/<id>.srs` (≤ 8) | plain | signed file bound | always (add or replace) |
| `energy.json` | plain | 8,128 B | always when present |
| `auth.json`, `users.json` | encrypted | 4 KiB each | with `?accounts=true` |
| `link.json` | plain | 256 B | with `?wifi=true` (box only) |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/backup/{mod,export,restore}.rs` | list, bounds, script names, flags, marker, answer |
| `crates/core/src/api/` (backup route) | `?accounts=true` parsed, passed to the ticket |
| `crates/host/src/backup_files.rs`, `crates/host/src/serve.rs` | names, scripts folder, flag |
| `firmware/src/backup_files.rs`, `firmware/src/http_server.rs` | slots for energy, `network.json` for `link.json`, scripts folder, flag |
| `ui/src/components/backup/BackupPage.tsx`, `ui/src/api`, `ui/src/i18n/messages.ts` | checkbox, request, texts |
| tests: `crates/core/tests/full_backup*.rs`, `crates/host/tests/full_backup.rs`, `BackupPage.test.tsx` | R1 to R4 |
| docs: living spec, `sowel-subset.md`, `decisions.md` (D137) | delta |

## Reused

`full_backup.rs`'s helpers and its modes tests (the pattern for a new file); the Wi-Fi flag's path
for the accounts flag; `storage.rs`'s `SCRIPTS_DIR`, `SCRIPT_EXTENSION`, `script_file`; the recipe
id rule of the install code.
