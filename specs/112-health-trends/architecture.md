# Architecture: Spec 112

## Overview

A new core module, `crates/core/src/trends/` (no hardware), holds the 48 half hours and the day
summaries; the home owns one (`Home::trends`) and reads each minute's figures from what it
already has: the memory probe of the recipe installs (`EspProbe` on the box, `NoProbe` on the
Mac), the active link (`network`, spec 109), the supervisor's boot cause, the home's time zone.
The box adds a `HealthFeed` (its flash write count, the Wi-Fi RSSI). The engine's loop (shared by
the Mac and the box) takes the sample once a minute under the lock it holds, with the minute's
longest lock wait from a second maximum of the load meter. The saver writes `health.json` when a
day closes (and at a stop); on the box the name goes to its own slot file, `health.slots`
(spec 089). `GET /api/v1/system/health` serves the answer the core builds; the Resources page
shows it in a new card.

```
engine loop ──(1/min)──> Home::sample_health ──> HealthTrends::record
                              │  probe, feed, network, zone, boot cause
Saver::tick ──(day closed | stop)──> health.json ──(box)──> health.slots
GET /system/health ──> Home::health_answer ──> HealthTrends::answer (text)
```

## Data

| Item | Where | Bound |
| --- | --- | --- |
| Half hours | `HealthTrends::points`, a fixed ring in the home | 48 points of 16 bytes (768 bytes) |
| Pending half hour (before the clock) | `HealthTrends::undated` | one point |
| Days | `HealthTrends::days`, a `VecDeque` of fixed records | `MAX_HEALTH_DAYS` (30) x about 56 bytes |
| Today | `HealthTrends::today` | one record and four counters |
| Restart reasons per day | inside the record | `MAX_NAMED_RESTARTS` (4) and one count |
| `health.json` | storage; box: `health.slots`, 2 slots of 2 sectors (16 KiB) | `MAX_HEALTH_FILE_BYTES` (8,128) |
| The answer | built as text per request | about 6 KB |
| Load meter window | one more `AtomicU32` | 4 bytes |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/trends/{mod,day,answer}.rs` | new: samples, half hours, days, file rows, verdict, answer |
| `crates/core/src/home/{mod,trend_ops,cursor}.rs` | the trends and the feed in the home; sample, answer, file cursor, load |
| `crates/core/src/engine/{mod,load,saver,storage,slots}.rs` | the minute sample, the lock-wait window, the once-a-day write, `HEALTH_FILE` and its load, `HEALTH_REGIONS` |
| `crates/core/src/api/{mod,system,users}.rs` | the route, its listing, administrator only |
| `crates/core/src/energy/mod.rs` | `periods` visible to the crate (the local date) |
| `firmware/src/radio_engine.rs` | `BoxFeed` (flash writes, RSSI) given to the home |
| `firmware/src/slot_files.rs`, `firmware/src/storage.rs` | `health.slots` kept like `energy.slots`; `max_files` 8; `writes_since_boot` |
| `ui/src/api/health.ts`, `ui/src/components/resources/{HealthTrendsCard,HealthSparkline}.tsx`, `ResourcesPage.tsx`, `ui/src/i18n/messages.ts` | the card, its rows, its table, its texts |
| `ui/scripts/check-bundle-budget.mjs` | 200 KB |
| tests: `crates/core/tests/health_trends{,_home}.rs`, `memory_worst_case.rs`, `users.rs`, `sowel_link.rs`, `HealthTrendsCard.test.tsx`, `ResourcesPage.test.tsx` | R1 to R4 |
| docs: living spec, `architecture.md`, `decisions.md` (D140), `design-system.md`, `memory-budget.md`, `sowel-subset.md`, `specs-index.md` | delta |

## Reused

The 24 h history's half-hour numbering and ring (spec 067, `history/mod.rs`); the energy
counters' local periods (`energy/periods.rs`: the local date in the home's zone, `pack_day`,
`parse_day`); the slot files of spec 089 and the `energy.slots` pattern; the memory probe of spec
042; the load meter of spec 080; the supervisor's reasons and their `counts()`; the Resources
card's thresholds and tokens; Sowel's `Sparkline` drawing (its port stays unchanged).
