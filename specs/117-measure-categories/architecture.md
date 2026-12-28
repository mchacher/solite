# Architecture: Spec 117

## Overview

device data (declared) + equipment type + alias + owner's choice -> `StoredEquipment::category_of`
-> zones, API, history, recipes, proposals, status.

## Data

`userCategory` on a data binding of `equipments.json`, absent when none. In RAM, `Choices`: a u32
in `Equipment` (4 bits per binding place). `Equipment` stays 112 bytes and `DataBinding` 48 on the
64-bit host; on the ESP32 `Equipment` is expected to grow by 8 bytes (512 bytes at 64).

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/equipments/measure.rs` | categories, default rule, `Choices` |
| `crates/core/src/equipments/{mod,view,status}.rs` | storage, effective category, stale windows |
| `crates/core/src/{zones/aggregate,history/mod,api/history,recipes/native,home/*}.rs` | readers, the setter |
| `crates/core/src/api/{mod,equipments}.rs` | the PATCH route |
| `ui/src/components/equipments/{MeasurePanel.tsx,measure.ts}` | the row |
| `contract/sowel-snapshot.json`, `docs/sowel-subset.md` | contract |
