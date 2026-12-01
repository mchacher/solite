# Architecture: Spec 110

## Overview

```
 Solite box (owner of the annex)                    Sowel (spec 230, its repository)
 ┌──────────────────────────────┐                  ┌───────────────────────────────────┐
 │ engine: devices, equipments, │  REST (token)    │ annex client, one per box         │
 │ zones, recipes, modes        │◄─────────────────│  snapshot: /devices /zones        │
 │                              │  one request     │            /equipments            │
 │ API (Sowel's subset)         │  at a time       │  orders:   /equipments/:id/orders │
 │ gate: Sowel's token =        │                  │                                   │
 │   a standard session + its   │  /ws (token)     │ mirror: devices → DeviceManager   │
 │   own detach          (R2)   │─────────────────►│         zones, equipments marked  │
 │ interface: editable   (R1)   │  EngineEvent     │         with the annex            │
 │                              │                  │ then Sowel's engine, unchanged    │
 └──────────────────────────────┘                  └───────────────────────────────────┘
```

The box does two small things (110a) and announces itself if the measure allows (110b).
Everything else of the link is Sowel's.

## Data

- **`sowel.json`**: unchanged (`tokenHash`, `name`, `url`, `attachedAt`, `accountId`; spec 064).
- **No new file, no new collection, no new bound.**
- **110b**: the mDNS service's records (name, version, attached) are built from values the box
  already holds. The component's own memory is what the increment measures first.

## Files changed

By 110a. Paths as of `6ffa6db`; the increment's own spec checks them again.

| File | Change |
| ---- | ------ |
| `crates/core/src/api/users.rs` | `standard_refusal`: `Identity::Sowel` goes through the standard allow-list; `DELETE /system/sowel` allowed for it; its comment |
| `crates/core/src/api/sowel.rs` | Nothing for the routes; the detach by Sowel's own token stays |
| `crates/core/tests/sowel_link.rs` (exists, spec 064) | Sowel's token: each read of R3, an order, the detach; a write of each other family refused |
| `ui/src/api/client.ts` | `readOnly`, `setReadOnly`, `WRITABLE_WHILE_ATTACHED` and `AttachedError` removed |
| `ui/src/store/useSowel.ts` | No `setReadOnly`; the link's state stays for the card |
| `ui/src/lib/api-error.ts`, `ui/src/test-utils.ts` | The `AttachedError` case removed |
| `ui/src/pages/DashboardPage.tsx` | `canEdit` no longer depends on the link |
| `ui/src/components/layout/AttachedBanner.tsx` | Removed, and its use in `ui/src/App.tsx` |
| `ui/src/components/settings/SowelCard.tsx` | The text of the link; the address shown with the code |
| `ui/src/api/client.test.ts`, `ui/src/App.test.tsx`, `SowelCard.test.tsx`, `DashboardPage.test.tsx`, `CompactEquipmentCard.test.tsx` | The read-only cases removed or turned into "attached, the write goes" |
| `ui/src/i18n/` | `attached.title`, `attached.readOnly` and the banner's keys removed; the card's new texts, French and English |
| `docs/living-spec/README.md`, `docs/decisions.md`, `docs/sowel-subset.md` | The living spec delta; a decision that supersedes D91's read-only part |

By 110b: `firmware/` (the mDNS component and its announce, behind the measure), `docs/memory-budget.md`.

## Reused

- Spec 064 whole: the code, the token, `sowel.json`, the card, the detach that closes the live
  connection, `system.sowel.changed`.
- Spec 077's role gate: Sowel's token becomes one more caller of the standard allow-list.
- The API as it is: R3 adds no route.

## Not chosen

- **Sowel as the master** (the design of 2026-11-28): every edit of Sowel proxied to the box, the
  pairing driven from Sowel, a rule for two configurations after a link loss. Dropped by
  decision 1.
- **Recipes placed by Sowel**: dropped by decision 2.
- **The box as a device source only** (a Sowel integration plugin that brings the devices; the
  equipments made again by hand in Sowel): no core change in Sowel, but two configurations to
  keep, and "its equipments appear in Sowel" (the true north) is not met.
- **The box connects to Sowel**: the box would have to hold Sowel's address and a client; kept
  out, as on 2026-11-28 (an annex on another site would need it).
- **A device order route on the box** (`POST /devices/:id/orders/:key`, so that Sowel's own order
  bindings reach the box's devices): a name Sowel does not have, and the box's rules per equipment
  (a ventilation's two relays never on together) would be bypassed. Sowel orders the box's
  equipment instead.
- **Keeping the token an administrator's**: nothing in the decisions needs it.
- **A live seat kept for Sowel** (3 seats for the box's pages, the 4th for the token): the seat is
  taken before the token is read, in the host (`crates/host/src/ws.rs`) and in the firmware
  (`firmware/src/live_ws.rs`); changing the admission in both for four open tabs is not worth it.
  Sowel tries again.
