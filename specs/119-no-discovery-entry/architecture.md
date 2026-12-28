# Architecture: Spec 119

## Overview

Interface only: one item less in `ADMIN_NAV_ITEMS`; `adminPageFromHash` falls back to the dashboard.

## Data

None. The label key `discovery.integration.solite` is `devices.integration.solite`.

## Files changed

| File | Change |
| ---- | ------ |
| `ui/src/components/layout/admin-nav-items.ts` | item, `AdminPage` member and address removed |
| `ui/src/App.tsx` | the route removed |
| `ui/src/components/discovery/` | removed; `integrations.ts` moved to `components/devices/` |
| `ui/src/i18n/messages.ts` | `nav.discovery` removed, the integration's label key renamed |
| `tools/e2e/src/e2e.mjs`, `scripts/e2e-sim.sh` | pairing through "Allow pairing" |
