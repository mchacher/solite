# Architecture: Spec 068

## Overview

```
GET /system/version ─┐                         ┌─ VersionBadge (Settings header) ─ confirm ─ POST /system/update
system.update.* (ws) ┴─> useUpdateAvailable ───┼─ HeaderPill (TopBar), Sidebar dot
                         useUpdateEvents ──────┴─ UpdateOverlay (root) ── polls GET /health ── isSwapDone ── reload
GET /system/resources (internal.total new) ──> ResourcesCard: 4 bars + badge ── detail (per recipe)
```

The core changes by one field; everything else is the interface.

## Data

- `InternalResources.total: usize` (bytes), in `GET /api/v1/system/resources` (`crates/core/src/memory.rs`),
  from `MemoryReading.internal_total` (new, `Option<usize>`: `None` keeps `internal` at `null`).
  Read by the firmware's probe (`heap_caps_get_total_size(MALLOC_CAP_INTERNAL)`), reaching the core
  through the existing `MemoryProbe` trait (no ESP-IDF in the core); the firmware read is checked
  in QEMU and on the box only. Not stored. `RuntimeResources.recipes: usize` (the engine's bound of
  script recipes). Both listed as Solite-only in `docs/sowel-subset.md` (the route is Solite's).
- Interface budget: about 4 KB gzip more (the overlay, the badge, the pill, the tab bar; the old
  update card's code goes), against a first load of about 85 KB under the 170 KB budget.
- UI store: `useUpdateEvents` gains `inProgress: boolean`, `failure: {message, operation} | null`,
  `version: {current, latest, updateAvailable, releaseUrl, minVersion} | null` (Sowel's
  `updateAvailable` / `updateInProgress` / `updateFailure`).

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/memory.rs` | `MemoryReading.internal_total`, `InternalResources.total` |
| `crates/core/src/home/install_ops.rs` | fills `total` |
| `firmware/src/memory.rs` | reads the total |
| `crates/core/tests/*` (resources JSON) | the new field |
| `ui/src/lib/settings-tab.ts` | port of Sowel's, two ids |
| `ui/src/lib/update-swap.ts` | port of Sowel's, unchanged |
| `ui/src/components/system/UpdateOverlay.tsx` | port of Sowel's, the store and strings adapted, the progress line |
| `ui/src/components/layout/HeaderPill.tsx` | port of Sowel's, unchanged |
| `ui/src/hooks/useUpdateAvailable.ts` | port of Sowel's on `useUpdateEvents` |
| `ui/src/store/useUpdateEvents.ts`, `ui/src/store/useLive.ts` | the new state, fed by the events |
| `ui/src/api/system.ts` (or where `getSystemVersion` lives) | `getHealth()` |
| `ui/src/components/settings/SettingsPage.tsx` | tabs, header with `VersionBadge`, cards per tab, no Backup, Updates card cut |
| `ui/src/components/settings/VersionBadge.tsx` | port of Sowel's `VersionBadge`, no Docker fields, `minVersion` |
| `ui/src/components/settings/ResourcesCard.tsx` | bars, colours, badge, detail |
| `ui/src/components/settings/RestartCard.tsx` | opens the overlay instead of its own wait |
| `ui/src/components/backup/BackupPage.tsx` | the former Backup card as a page |
| `ui/src/app.tsx`, `ui/src/components/layout/admin-nav-items.ts`, `Sidebar.tsx`, `TopBar.tsx` | `#/backup` route and entry, the overlay mounted, the pill and the dot |
| `ui/src/i18n/messages.ts` | Sowel's strings (fr, en), new ones, no `·` or `—` in these keys |
| `docs/living-spec/README.md`, `docs/decisions.md` (D95), `docs/design-system.md` (budget) | as the spec says |

## Reused

- Sowel's files named above, through `preact/compat` (as spec 047's sidebar, spec 018's forms).
- `ui/src/components/ui/TabButton.tsx` holds Sowel's tab classes already; `Modal.tsx`'s buttons.
- The existing Settings cards' logic (Home, Sowel link, Supervisor, Restart, Factory reset, backup)
  moves, it is not rewritten.
