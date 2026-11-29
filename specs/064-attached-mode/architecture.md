# Architecture: Spec 064

## Where the change goes
- `crates/core/src/auth/sowel.rs` (new): `SowelLink` (token hash, name, url, date), `PairingCode`,
  `hash_token`, `token_text`, the bounds `MAX_LINK_NAME_CHARS` and `MAX_LINK_URL_CHARS`.
- `crates/core/src/auth/sowel.rs` also holds `sowel.json`'s text (`parse_link_file`, `link_file_json`);
  `auth/file.rs` is unchanged. `engine/storage.rs`: `SOWEL_FILE`, `load_sowel_link` (never an error:
  a bad file is logged and means not attached); `engine/saver.rs` and `home/cursor.rs` write it
  like `auth.json` (its own change flag, `saved_sowel`). It is not in the backup's file list.
- `crates/core/src/home/auth_ops.rs`: the home holds `sowel`, `pairing_code` and `code_attempts`;
  `new_pairing_code`, `pair_sowel`, `detach_sowel`, `allow_code_attempt`; `access_valid` also
  accepts the token; the factory reset and the clock's jump (D45) handle them.
  `engine/storage.rs`: `load_sowel_link`, called by `load_home`.
- `crates/core/src/api/sowel.rs` (new) and `api/system.rs`: the four routes; `api/mod.rs`:
  `ROUTES`, and `handle_guarded` answers the public `pair` route before the gate (size and JSON
  checks, the safe mode's refusal, then the route).
- Host and firmware: they route by prefix and call `access_valid`, which accepts the token; at the
  `/ws` handshake they note a client opened with it (`hub.mark_via_sowel`), and the hub closes
  those clients on a detach (`close_via_sowel`, read through the existing `close_request`).
  `crates/host/src/ws.rs`, `firmware/src/live_ws.rs` (not built in the review worktree: its CI builds it). The firmware's mDNS is not built (spec R5).
- Interface: `api/sowel.ts`, `store/useSowel.ts`, `components/settings/SowelCard.tsx`,
  `components/layout/AttachedBanner.tsx`, `api/client.ts` (`setReadOnly`, `AttachedError`),
  `lib/api-error.ts` (the refusal's text), `App.tsx`, `SettingsPage.tsx`, the messages.

## Memory
RAM: one pairing code (6 digits and a date), 10 attempt times, one link of about 250 bytes; flash:
the link in `sowel.json` (about 200 bytes). Bounds are next to the data and listed in
`tests/memory_worst_case.rs`' header.

## Risks
- **Rollback**: none to fear. `auth.json` is unchanged and `sowel.json` is a file older builds never
  read: they run the box detached, and a new build finds the link again.
- A leaked code (shoulder surfing) within 5 minutes lets someone attach their Sowel: the code is
  shown only to a logged-in admin, and the attempts are limited.
