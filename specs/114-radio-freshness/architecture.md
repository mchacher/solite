# Architecture: Spec 114

## Overview

A small counter in the core's device registry, fed where a paired device's message already sets
its `lastSeen`; the resources route reads it with the request's time; the interface adds one line
to the Resources card and one column to the Devices list, both with Sowel's `RelativeTime`.

## Data

- `RadioStats` (new, `crates/core/src/devices/radio_stats.rs`): `last_message: Option<u64>` (wall
  ms), `started: Option<u64>` (wall ms of the engine's first turn), `minutes: [(u32, u16); 60]`
  (the minute's number `now / 60_000` and its count; a slot is reused when its minute is older).
  Fixed, 360 bytes plus two options. Shifted with the other dates when the clock is set late
  (`shift_before_clock`, D45).
- `RadioResources` (in `memory.rs`, beside `NetworkResources`), serialized camelCase:
  `lastMessageAt: Option<String>` (ISO 8601 with ms, `format_iso`), `perHour: u32`, `devices: usize`,
  `silentAfterMin: Option<u32>`, `silent: bool`.

## Files changed

| File | Change |
| --- | --- |
| `crates/core/src/devices/radio_stats.rs` | New: the counter, `record(now)`, `start(now)`, `shift(by)`, `per_hour(now)`, `silent(now, limit_ms)` |
| `crates/core/src/devices/registry.rs` | A `RadioStats` field; `seen()` records when the sender is a paired device; `shift_before_clock` shifts it; `radio(now)` builds `RadioResources` (mains present: 10 min, else 25 h, none: `None`) |
| `crates/core/src/home/mod.rs` | `observe_wall` starts the stats at the first turn |
| `crates/core/src/memory.rs` | `RadioResources`; `Resources.radio: Option<RadioResources>` (`skip_serializing_if` none) |
| `crates/core/src/home/install_ops.rs`, `crates/core/src/api/system.rs` | `resources(now)`: the route passes the request's time; every caller updated |
| `ui/src/api/*` (the resources type) | `radio` |
| `ui/src/components/resources/ResourcesCard.tsx` | The Zigbee line (R3), the badge counting `silent` |
| `ui/src/components/devices/DeviceList.tsx` | The "Last seen" column (R4), header comment |
| `ui/src/i18n/messages.ts` | `devices.col.lastSeen` (Sowel's), `resources.zigbee.*` |
| `docs/living-spec/README.md`, `docs/decisions.md` (D143), `docs/architecture.md` | Delta, the silence limit |

## Reused

- The offline rule and the pings (`registry.rs` `refresh_status`, `due_pings`): unchanged.
- Sowel's `RelativeTime` (`ui/src/components/RelativeTime.tsx`, already ported) and
  `formatRelativeTime`; Sowel's `DeviceList` header and cell classes for the column.
- The network line's style and the card's `worstTone` for the badge (spec 113).
