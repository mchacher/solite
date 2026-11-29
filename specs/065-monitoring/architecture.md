# Architecture: Spec 065

## Where
- `crates/core/src/live/events.rs`: three variants and their names, index and samples.
- `crates/core/src/update/events.rs`: `UpdateEvents`, a slot for the home's `LiveHandle` and three
  senders (`available`, `progress`, `error`); nothing is sent when the slot is empty.
- `update/install.rs`: `UpdateStatus` holds an `UpdateEvents`; `Updates::run` sends the progress;
  `Updates::install` sends the failure of an upload; `report_failure` reads the answer's `error`.
- `update/release.rs`: `Releases` holds an `UpdateEvents`; `refresh` sends `available`; `pull`
  wraps `pull_steps` and sends the failure (not 409, 429, `No update available`).
- `home/mod.rs`: gives its hub to both slots at build; `set_update_status` gives it to the status it
  receives; `uptime()` and `devices_list()` for the health.
- `api/health.rs`, `api/mod.rs`: the route, answered before the gate with an optional token.
- UI: `api/supervisor.ts`, `components/settings/SupervisorCard.tsx`, `store/useUpdateEvents.ts`
  (fed by `useLive`), `SettingsPage.tsx`'s update card, `i18n/messages.ts`.

## Bounds
No new collection. Progress is sent at each 10 % (about twelve events an update); an event is built
only for a listening client, and a client's queue is bounded already (256 events, 8 KB). The
1 MiB ceiling of `memory_worst_case.rs` is not touched.

## Firmware
Unchanged: the update jobs of the box call the same core entry points (`Updates::install`,
`ReleaseTicket::pull`), which send the events.
