# Architecture: Spec 116

## Overview

```
reading (Home::updating, number, bound, clock set)
   └─> History::record(place of hash(eq, alias), value, now)      RAM: 32 places × 12 five-minute means
                                                                  of the hour in progress

saver tick (saver thread; the engine's loop on the Mac)
   └─ not ready? read the directory; clock set? load the current hour back → ready
   └─ hour ended? ── home locked: History::take_hour() → closed hour cells, generation,
                     names of added places (found by hash among the bindings)
                     home released
                     directory changed? read current copy, ring_write the other copy
                     ring_write the hour sector (not if the directory failed)
   └─ quiet tick (no hour waiting, no write failed)? every day before today, back to 7 days, not
                     closed yet (the last closed day is in RAM; the first pass is the catch-up):
                     24 hour records read one by one, 32 × (min, max, sum, n), read the group's
                     two copies, ring_write the other; its own retry, never holds the hour writes

safe mode (no saver): Home::history_read_directory once at start (the thread that builds the home)

GET /history/:id/:alias (API worker)
   └─ home locked: History::plan(eq, alias, range, aggregation, now) → HistoryTicket
        (place, `since`, resolution, ranges to read, the hour in progress copied)
      home released
      ticket.answer(storage): ring_read headers, then the place's cells (calls of at most 8 KiB;
        on the box the `impacts` thread, internal-RAM stack) → points → Sowel's JSON as text
```

The core owns the format and every decision (`crates/core/src/history/`); the host and the
firmware only give byte ranges of a file. Nothing in the core does I/O.

## Data

| Name | Type | Where |
| --- | --- | --- |
| Place (×32) | `hash: u64` (FNV-1a of id bytes + alias), `since: u32`, `means: [f32; 12]`, `count: u16` of the current 5 minutes | RAM, inside `Home` (one boxed array, about 2.1 KB) |
| Hour in progress | `hour: u32`, `added: u32` and `freed: u32` (bits per place), `full: bool`, `ready: bool`, `generation: u32` | RAM |
| Closed hour | `Option<(hour, [cell; 32])>`, 1.7 KB, until the saver writes it or the next hour ends | RAM |
| Directory | sectors 0-1, A/B: header (`HRD1`, version 1, file id, sequence, count, CRC-32 of header + entries) + 32 entries (id 16 B, alias len u8 + 64 B, since u32) | `history.ring` |
| Hour record | header (`HRH1`, version, file id, hour, header CRC) + 32 cells (12 `f32` + CRC-32 of the 48 B with hour and place) = 1,696 B | sector `2 + hour % 168` |
| Day sector | header (`HRY1`, version, file id, group `g = day / 7`, sequence, header CRC) + 7 records × 32 cells (min, mean, max `f32` + CRC-32 with day and place, 16 B) = 3,616 B | pair `g % 53` at sectors `170 + 2 × (g % 53)` (A) and `+1` (B) |
| File id | random `u32` (the engine's random source, as UUIDs) | directory + every header |

File size: (2 + 168 + 106) × 4096 = 1,130,496 bytes (`FILE_BYTES`). Constants next to their
types: `MAX_SERIES = 32`, `HOUR_SECTORS = 168`, `DAY_PAIRS = 53`, `DAYS_PER_SECTOR = 7`,
`MAX_ANSWER_POINTS = 600`, `MAX_RAW_HOURS = 48`, `MAX_STORED_ALIAS_BYTES = 64`,
`MAX_RING_READ_BYTES = 8192`.

The ring module (`history/ring.rs`: sector layout, headers, file id, cell CRCs, A/B copies, the
"number matches the place" rule) is written so that the Energy row reuses it for its own file with
its own cells.

## Storage calls (added to `engine::Storage`, defaults refuse)

- `ring_size(&self, name) -> Result<Option<u64>, String>`: `None` when missing.
- `ring_read(&self, name, ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String>`: `None` when
  the file is missing; the bytes of every range concatenated in order, at most
  `MAX_RING_READ_BYTES` per call (the core splits); a range past the end is an error.
- `ring_write(&self, name, size: u64, sectors: &[(u64, &[u8])], make: bool) -> Result<(), String>`:
  each piece one whole 4 KiB sector at an aligned offset; `make`: make the file of `size` first
  (refused if it exists), else refused if missing. Removal is the existing `remove`.

The core decides every making: at start (`ring_size` `None`, or a wrong size: `remove` then make),
after the factory reset, or after a write refused as "missing"; at each making it draws a new file
id and writes the directory in the same call.

Host (`crates/host/src/store.rs`): a plain file, `seek` + `read_exact`/`write_all`, `set_len` to
make it. Firmware (new `firmware/src/ring_file.rs`, after `slot_files.rs`): the file kept open in a
`static` behind a mutex, made once by extending the new file with a seek past its end (ESP-IDF's
`lseek` stretches the cluster chain and writes no sector, where `ftruncate` writes zeros: read in
the sources, written in D145; the size checked after), so the making takes milliseconds and the
file id guards the stale sectors; never synced nor closed while in use; an I/O error reopens the handle, never remakes; `flash_allowed()` first, as every flash call;
the removal closes the handle first, or is left pending while a write holds it.
`JobStorage` forwards the three calls to the permanent `impacts` thread (D128); the saver thread
calls `FatStorage` directly (its stack is internal). `max_files` 8 → 9.

## The API's deferred read

A new `Reply::HistoryRead(HistoryTicket)` (as `RecipeJob`, `BackupExport`): the thread that took
the request releases the home and calls `ticket.answer(&*storage)`, which returns the
`Response`. The sparkline and the series route both return it; `/history/:id` stays a `Whole`
answer (RAM only). Host (`crates/host/src/server.rs` or its reply match) and firmware
(`firmware/src/http*.rs` reply match) add one arm each; the core's test support
(`crates/core/tests/support/mod.rs`) runs it the same way.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/history/mod.rs` | Rewritten: places, `record`, the hour boundary and closed hour, `take_hour`, `load_hour`, `plan`, the recorded rule (Sowel's defaults), generation; the doc comment's memory line |
| `crates/core/src/history/ring.rs` | New: layout, encode/decode of directory, hour and day records, epoch, CRC |
| `crates/core/src/history/query.rs` | New: `HistoryTicket`, ranges to read, aggregation (raw, 1h, 1d, sparkline), the answer's points |
| `crates/core/src/engine/storage.rs` | `ring_read`, `ring_write` (defaults refuse) |
| `crates/core/src/engine/saver.rs` | The hourly history block (after the energy block): take, write, day close, retry, stop |
| `crates/core/src/engine/mod.rs` | `HISTORY_RING_FILE` const |
| `crates/core/src/home/mod.rs` | `Home::updating`'s history call (the new rule); `Home.history` |
| `crates/core/src/home/history_ops.rs` | New: start (read the directory and the current hour), factory reset removal, the epoch |
| `crates/core/src/api/mod.rs`, `api/history.rs` | `Reply::HistoryRead`; routes build tickets |
| `crates/core/tests/history_store.rs` | New: the store's scenarios (test plan) |
| `crates/core/tests/history.rs` (spec 067's, if present) | Rewritten for the store or folded into `history_store.rs` |
| `crates/core/tests/memory_worst_case.rs`, `worst_case/mod.rs` | 32 places, an hour written, a day closed, the 366-day answer; header bounds |
| `crates/core/tests/sowel_contract.rs`, `support/mod.rs` | The answers' shapes; the new reply arm |
| `crates/host/src/store.rs`, the host's reply match | `ring_read`/`ring_write`; `HistoryRead` |
| `crates/host/tests/history_demo.rs` | New, `#[ignore]`: writes a year of a synthetic temperature into a data folder, for the demo |
| `firmware/src/ring_file.rs`, `storage.rs`, the firmware's reply match, `main.rs` (mod; the safe home reads the directory) | The kept-open ring; `JobStorage` forwarding; `max_files` 9 |
| `ui/src/components/history/HistoryPanel.tsx`, `TimeRangeSelector.tsx`, `HistoryChart.tsx`, `history-utils.ts` (+ tests) | Ported panel and selector; the SVG chart |
| `ui/src/api/history.ts` | `getHistory(equipmentId)`, `getHistoryData(...)` |
| `ui/src/components/equipments/EquipmentDetailPage.tsx` | The panel under the Values card; the sparklines' category list replaced by `GET /history/:id` |
| `ui/src/i18n/*` | The panel's strings (Sowel's keys, `history.range1y` added) |
| Docs | Living spec, `docs/memory-budget.md`, `docs/sowel-subset.md`, `docs/architecture.md`, `docs/decisions.md` (D145), `docs/roadmap.html` |

## Reused

- Spec 089's slot files (`engine/slots.rs`, `firmware/src/slot_files.rs`): the kept-open file,
  never synced, made once; the CRC (`crc32fast`); the watchdog feeding while making.
- Spec 096's energy block in the saver (`engine/saver.rs:455-480`) and `home/energy_ops.rs`
  (`*_unsaved`, `take_*`, `load_*`, `reset_*`) for the hourly block's shape.
- D98 and D128's `JobStorage` (`firmware/src/storage.rs:587-651`): flash calls of an API worker on the permanent `impacts` thread.
- Spec 067's `api/history.rs` (parameters, dates, the `auto` rule) and the Values card's
  `Sparkline`.
- Spec 112's `HealthSparkline.tsx` (SVG, gaps, hover and arrow keys, tokens) for the chart.
- Sowel's `HistoryPanel.tsx`, `TimeRangeSelector.tsx`, `history-utils.ts` (`../sowel` origin/main).
