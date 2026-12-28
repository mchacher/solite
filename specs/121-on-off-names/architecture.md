# Architecture: Spec 121

## Overview

The names are translated in one place, where a stored device becomes a device in memory
(`From<StoredIn> for DeviceWithDetails`). Every reader (zones, orders, recipes, proposals, the
interface) keeps one name. A restored backup goes through the same read.

## Data

No new field, no migration: the file takes the box's names at its next write.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/devices/persist.rs` | `CURRENT_ON_OFF`, `boxes_name` |
| `crates/core/tests/on_off_names.rs` | new |
