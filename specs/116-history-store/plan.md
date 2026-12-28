# Plan: Spec 116

## Steps

- [x] 1. Living spec updated (the delta of `spec.md`), D145 written
- [x] 2. Core types: `history/ring.rs` (layout, records, epoch, CRC), constants and their bounds
- [x] 3. Core logic: `history/mod.rs` (places, record, take_hour, load_hour, the recorded rule),
      `history/query.rs` (ticket, ranges, aggregation, points)
- [x] 4. `Storage::ring_read`/`ring_write` (defaults refuse); the test storage implements them and
      counts writes
- [x] 5. Home: the reading hook, `history_ops.rs` (start, factory reset); the saver's hourly block
      (write, day close, catch-up, retry, stop, hold)
- [x] 6. API: `Reply::HistoryRead`, the three routes on the store; the test support's arm
- [x] 7. Host adapter: `FileStore` ring calls, the reply arm; `tests/history_demo.rs` (ignored)
- [x] 8. Firmware adapter: `ring_file.rs`, `FatStorage` and `JobStorage`, the reply arm,
      `max_files` 9; the firmware builds
- [x] 9. Interface: `HistoryPanel`, `TimeRangeSelector`, `HistoryChart`, `history-utils`, the API
      client, the equipment page; i18n; screenshots Hybrid and Dark, phone width
- [x] 10. Tests: every scenario below
- [x] 11. Docs: memory budget, Sowel subset, architecture, roadmap; "No longer true" searched and
      rewritten
- [x] 12. `sh scripts/validate.sh --pre-merge` green

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| ring | Directory encoded then decoded | Same entries, epoch, sequence |
| ring | Directory A and B: the higher valid sequence wins; a torn B falls back to A | The right copy |
| ring | Hour record round trip | Same 32 × 12 means, NaN kept |
| ring | Hour record with another epoch, a bad header CRC, or an hour that is not the place's (one week older) | No data |
| ring | Hour record whose tail reads as erased flash (0xFF), or a cell with a few bytes changed (torn page) | Those cells no data, the others read |
| ring | Directory: both copies invalid | No directory; the next write makes a new file id |
| ring | Day sector: copy B torn while A holds the group | A's days read |
| ring | Day sector of another group at the same pair (53 weeks older) | No data |
| ring | Day sector round trip, 7 records at their offsets, sequence raised on the other copy | Same min/mean/max; the higher sequence wins |
| history | A reading every minute for an hour | 12 five-minute means, each the mean of its readings |
| history | Booleans, texts, `energy`, `energy_total`, a non-finite value, before ready | Not recorded |
| history | Sowel's defaults: `battery`, `voltage`, `shutter_position`, alias `setpoint` on a generic category | Recorded |
| history | `light_brightness`, `light_color_temp`, `power_factor`, an alias of `ALIAS_DEFAULTS_OFF` | Not recorded |
| history | Equipment renamed; binding's device changed | The series continues in the same place |
| history | Binding removed then bound again (place not freed) | Same place, data continues |
| history | Place reused mid-day | Neither the hours nor the day close count cells before `since` |
| history | Full, nothing to free: many readings | One `warn` line per run, the check skipped (flag) until a binding or an equipment is removed |
| history | 33rd series with 32 alive | Not recorded, one log line |
| history | 33rd series when one binding is gone | The dead place freed, the new series recorded from its `since` |
| history | A freed place reused | The query of the new series has none of the old data |
| history | Hash collision (forced through a test hook) | The second series not recorded, logged |
| history | An alias over 64 bytes | Not recorded |
| history | Clock back by less than an hour (same hour, closed 5 minutes) | Reading dropped |
| history | Clock back by more than an hour | The hour in progress restarts at the new time; `since` clamped; future records not served past `now` |
| history | Clock back, a `since` in the future in the directory, a restart | The `since` clamped to the current hour at ready; the series is served |
| history | A reading of 1e39 or infinity; two readings of ±3e38 in a slot | Not recorded (no place); the mean does not overflow; the answer holds no `inf` |
| history | First reading of hour h+1 before the saver took h | h moved to the closed hour, h+1 started; both served by a query |
| history | h+1 ends with h still unwritten | h lost, logged; h+1 becomes the closed hour |
| saver | Hour ends | One `ring_write` with the hour sector (and the directory when changed): 1 write counted |
| saver | First quiet tick of a UTC day | The previous day's record computed from its 24 hour records read back: min/mean/max right; 1 more write |
| saver | A day with no reading in its last hour (hourly sensor, none in hour 23), 8 more days | The day is closed all the same: in the `1d` view |
| saver | A day with no hour record in the file | Not closed, nothing written |
| saver | Day close fails (reads fail), the hours go on for 4 hours, the medium recovers | One hour write each, none held; the close is made at its own retry |
| saver | A close pending when a factory reset removes the ring, a new equipment reading every hour for two days | The ring is made all the same |
| saver | Hours of day 7 overwrote part of day 0, whose close kept failing; restart | Days 1 to 6 closed, day 0 not (no record made of part of its hours) |
| saver | A write taken before a reset finds the ring gone | The history is left alone: the generation is the reset's only |
| saver | A wrong-size ring that cannot be removed | One attempt, again after `RETRY_MS`, not at every tick |
| saver | A ring made over another file's sectors (stale data) | No stale sector read as data, in the hours or in the days |
| saver | A ring made over an older ring whose directory copy B is valid and of a higher sequence | The making writes the new directory in both copies: the new file's directory is in force, a new series does not start the history again, nothing of the old file after a restart |
| saver | The clock a hundred days ahead, then set back | The days before still close (the catch-up's mark is cleared when the clock goes back) |
| saver | Box off over midnight (start the next morning) | The missing day closed at the first quiet tick, up to 7 days back; older days none |
| saver | Clock jumps forward 3 days | No records for the gap; days in the file closed |
| saver | Write fails | Logged, retried at the next tick; written when the medium recovers within the hour |
| saver | Directory write fails | The hour not written; both written at the next tick |
| saver | Read error on the file | Retried; the file never remade (no new file id) |
| saver | Write at a stop fails | Logged; the stop's result is Ok |
| saver | Write still failing when the next hour ends | That hour lost, logged; the new hour recorded |
| saver | `saves hold` then the hour ends | Not written while held; written at release or flush |
| saver | `saves hold` over two hour ends | The first closed hour lost when the second ends (logged); the second written at release |
| saver | Stop that saves mid-hour, then start | The partial hour written; loaded back; the hour continues with its earlier means |
| saver | Start with the clock set late, a reading arriving at once | The saved hour loaded before the reading counts; nothing overwritten |
| saver | Cut mid-hour (no stop), then start | Only the hour in progress missing |
| saver | File missing at start | Made at the first write with a new file id, directory in the same call |
| saver | File of the wrong size at start | Removed and made again, new file id; old content never served |
| saver | File cannot be made (partition full) | Logged once; tried again after a day only; RAM keeps recording; routes answer the hours in RAM |
| saver | A week at one reading a minute | 168 hour writes + 7 day writes counted, no other write |
| home | Factory reset | `history.ring` removed; places emptied; the next file has a new file id |
| home | Factory reset while the saver holds a taken hour | That hour dropped (generation), not written into the new file |
| home | Restore of a backup | `history.ring` untouched; series of kept equipments continue |
| logs | Start, making, write failure, lost hour, day closed | R6's lines (captured logger) |
| query | `raw` 24 h | 288 points at most, 5-minute times, `"resolution": "raw"` |
| query | `1h` 7 days | 168 points with min/mean/max of the 5-minute means |
| query | `1d` 366 days with a year in the file | 366 points (today's computed from its hours), right values |
| query | `auto`: 6 h, 6 h 1 min, 24 h (power and other), 7 d, 30 d, 1 y | Sowel's `autoResolution`, hours not rounded: `raw`, `1h`, `1h` (`raw` for power), `1h`, `1d`, `1d`; `power` beyond 24 h is `1h`, 7 days, 30 days, a year too |
| query | `raw` over 3 days | Answered as `1h`, `"resolution": "1h"` |
| query | Any range | Never more than 600 points |
| query | Range past retention, before the series began, empty, `from` after `to` | Only points where data exists; `[]` |
| query | Hour in progress and closed hour | Served from the ticket's copies (not from the file) |
| query | Reads | Every `ring_read` call at most 8 KiB; only headers and the place's cells read |
| query | Answer text | Same JSON as a serde rendering of Sowel's shapes (golden), no JSON tree built |
| query | Sparkline | At most 48 half-hour means of the last 24 h, oldest first, gaps skipped |
| query | `ring_read` refuses or the file is missing | Points of the hour in progress only, 200 |
| api | Unknown equipment, bad aggregation, bad date, alias with no series | 404, 400, 400, `{"points": []}` (unchanged) |
| api | `/history/:id` | The recorded aliases, from RAM, no storage call |
| api | Safe mode: a home built again with no saver, then `history_read_directory` (also: no file, a file of another size, no valid directory) | The aliases, the 1h points and the sparkline of what the file holds; with no file or an unusable one, no series and no panic |
| api | `/history/...` reads | Made with the home's lock released (the test storage asserts the home is free during `ring_read`) |
| api | PUT, status, retention, bindings, zone | 405, 404 (unchanged) |
| sowel_contract | Series answer and sparkline | Sowel's `HistoryQueryResult`, `HistoryPoint` field names and casing |
| memory_worst_case | 32 places and the closed hour full; **with the four page clients and Sowel's full queue alive**: a stop's pass (directory and two hours), a later pass (an hour and a day close), the 576-point `raw` and the 371-day `1d` answers | Under the ceiling (600 bytes), not raised; the header lists the new bounds (else `MAX_SERIES` 24, D145) |
| host store | `ring_size`, `ring_read`, `ring_write` on a plain file; missing file; `make` on an existing file; a piece not a whole aligned sector; range past the end | Size; bytes in order; `None`; refused; refused; error |
| ui HistoryPanel | Equipment with two recorded aliases | Two rows, the first open, 24 h asked with `aggregation=auto` |
| ui HistoryPanel | Range changed to 1 year | `from=-365d` asked; resolution "daily" shown |
| ui HistoryPanel | No recorded alias | No panel |
| ui HistoryPanel | Error from the API | The error text shown |
| ui HistoryChart | Points with min/max | A band and a line |
| ui HistoryChart | Raw points 20 minutes apart; then a 2-hour hole | Joined; broken at the hole |
| ui HistoryChart | Arrow keys | The readout moves point by point with time, value, min, max |
| ui HistoryChart | No points | "No data for this period" |
| ui HistoryChart | A `1d` point at 00:00Z read west of UTC | The readout names the UTC date |
| ui EquipmentDetailPage | Values card's sparklines | Still shown (unchanged behaviour) |
| ui budget | Build; embed test | First load under 200 KB gzip; packed interface under 195 KB gzip |

## Validation

- [x] Validate command green (`--pre-merge`)
- [x] Agent review done, blocking findings fixed
- [x] Merge approved by the user on 2026-12-28, on the box's results (Mac demo published on
      2026-12-13; box flashed with their yes on 2026-12-14)
