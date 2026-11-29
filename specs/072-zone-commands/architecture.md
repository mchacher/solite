# Architecture: Spec 072

## Overview

```
POST /zones/:id/orders/:key {value?} ─> api, under the lock: checks, then the targets (≤ 32)
   (the zone and its descendants, each enabled equipment of the key's types, its bindings of the
   key's category: all for everyChannel, else the first)
 ─> a streaming reply, outside the lock, one target at a time: lock, `prepare` + `push_waited`,
   unlock, wait the radio's answer (WAIT_MS) ─> count ─> next; deadline 30 s ─> {executed, errors}
ZonePage header ─> ZoneCommands (Sowel's) ─> the route
```

## Data

None stored. `ZONE_ORDERS`: a static table (key → types, category, value or from-body,
everyChannel), Sowel's.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/home/equipment_ops.rs` (or a new `zone_orders.rs`) | the table and `execute_zone_order`, through the existing order path |
| `crates/core/src/api/*` | the route, its errors |
| `crates/core/tests/` (api, a zone orders test, sowel_contract) | the tests |
| `ui/src/components/home/ZoneCommands.tsx` (port), `ZonePage.tsx`, `ui/src/api/zones.ts` | the toolbar |
| `docs/living-spec/README.md`, `docs/sowel-subset.md`, `docs/decisions.md` (D99) | as the spec says |
