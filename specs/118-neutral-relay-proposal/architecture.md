# Architecture: Spec 118

## Overview

device → `kind_of` → `propose_all_as(device, kind)` → route. For a `switch`, the route calls
`propose_all_as` again for each other relay type and attaches the bindings by output. "Set up" picks
one of them and posts the same `POST /equipments` and binding requests as before.

## Data

No stored data changes. The proposal answer gains `otherTypes` on `switch` proposals.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/equipments/propose.rs` | The order of the types; `propose_all_as`, `RELAY_CHOICES` |
| `crates/core/src/api/devices.rs` | `otherTypes` |
| `ui/src/api/proposals.ts`, `ui/src/components/devices/SetupModal.tsx`, `ui/src/i18n/messages.ts` | The "Type" list; the type shown translated |
