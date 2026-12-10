# Architecture: Spec 115

## Overview

Interface only. The pairing controls of `ZigbeeDiscovery` move into a `PairingStrip` on the
Devices page; `DevicesPage` owns the "New" marks (it calls `usePairing.setPageOpen` on mount and
unmount, as `ZigbeeDiscovery` did) and sorts the marked devices first; `DeviceList` gets an
optional "Set up" action for the marked rows; `#/discovery*` becomes a redirect that allows
pairing.

## Data

None new. `usePairing` keeps its state (`open`, `remaining`, `error`, `newIds` bounded to 64,
`pageOpen`); its `pageOpen` now means the Devices page is open.

## Files changed

| File | Change |
| --- | --- |
| `ui/src/components/devices/PairingStrip.tsx` | New: the strip of R1 (from `ZigbeeDiscovery`'s top row) |
| `ui/src/components/devices/DevicesPage.tsx` | The "Allow pairing" button, the strip, the marks' lifecycle, the found devices first, the empty state's text |
| `ui/src/components/devices/DeviceList.tsx` | The highlighted "New" row, the optional "Set up" button in the last cell (stops the row click) |
| `ui/src/components/discovery/` | `DiscoveryPage.tsx`, `ZigbeeDiscovery.tsx` and their tests removed; `integrations.ts` kept if the Devices tabs use it, else removed; `SetupModal` moved to `components/devices/` if it lives there |
| `ui/src/App.tsx`, `ui/src/components/layout/admin-nav-items.ts` | `#/discovery*` replaced by `#/devices` and `usePairing.start()` |
| `ui/src/i18n/messages.ts` | `devices.allowPairing`, `devices.pairing.allowed`, `devices.pairing.found`, the empty text; the Discovery screen's keys removed |
| `docs/living-spec/README.md`, `docs/architecture.md`, `docs/design-system.md`, `docs/decisions.md` (D144), `docs/roadmap.html` (the 2026-11-25 inbox line) | Delta and what it makes false |

## Reused

`usePairing` and `api/pairing.ts` unchanged; Sowel's `PageHeaderButton`, `DeviceList`, the "New"
badge; the Setup dialog of spec 063.
