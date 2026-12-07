# Plan: Spec 112

## Steps

- [x] 1. Living spec and docs (D140, the budget 200 KB)
- [x] 2. Core types and logic: samples, half hours, days, file rows, verdict, answer
- [x] 3. Adapters: the engine's minute sample (Mac and box), the saver's write, the box's feed and
      `health.slots`
- [x] 4. API: `GET /api/v1/system/health`, administrator
- [x] 5. Interface: the "Health over time" card on the Resources page
- [x] 6. Tests
- [ ] 7. Validate; box pass (after an hour: two points per series; the morning after: the first
      day closed, one write)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core health_trends | 30 minute samples in a half hour | its lowest internal RAM and PSRAM, its longest wait; 47 nulls before; `from` 23.5 h back |
| core health_trends | 60 minutes, then 24 h later | two points; both gone from the window |
| core health_trends | Wi-Fi RSSI; Ethernet down 4 minutes | the lowest RSSI; 4 minutes down in the point and the day |
| core health_trends | Mac samples (no memory, no feed) | memories, writes and link `null`, lock measured |
| core health_trends | 23:50 to 00:05 Paris time | the 6th closed once, to be written; today the 7th; nothing more to write before midnight |
| core health_trends | The time zone changes after 23:00 UTC | the day closes at the new midnight |
| core health_trends | Samples before the clock is set | no day, nothing to write; the minutes in the first dated half hour and in today |
| core health_trends | Clock set at 00:20 after a start at 23:40 | the 6th closed with the start's restart; today the 7th |
| core health_trends | A stop writes the day; a watchdog restart the same day | one record continued: minimums, maximum, uptime and writes summed, both restarts |
| core health_trends | Boots 2 to 4 panic before their first sample, boot 5 the safe mode's retry | the day counts 3 `panic` and the retry; verdict `restarts`; the next start misses none |
| core health_trends | A new power-on's boot 3, the file from an earlier power-on | `power-on` 1 and 2 under the last incident |
| core health_trends | Ethernet down 2 minutes, restart on Wi-Fi | the day keeps both figures; the answer's link has both; verdict `ethernetDown` |
| core health_trends | Flash count across midnight | each day its own writes |
| core health_trends | Six restarts of five reasons | four named, one `other`; incidents counted |
| core health_trends | 31 days closed | 30 kept, the oldest dropped; the file under half its cap |
| core health_trends | A file with days out of order and gaps | in date order, the gaps absent |
| core health_trends | Not JSON, another version, no days, over the cap; a bad row | an error (empty history); the row skipped |
| core health_trends | A row written and read typed | the same record, both link figures |
| core health_trends | Seven green days, drop 4 KB / 9 KB | stable 7 / watch `internalDown` 9 |
| core health_trends | Red RAM and orange wait; an incident and a wait; power-on and asked | `internalLow`; `restarts`; stable |
| core health_trends | Each threshold at its edge | orange or red where the limits say |
| core health_trends | No day | `empty` |
| core health_trends | Today and a kept day | the JSON of R3 with `incidents`, `today`, `limits`, `floors`, `verdict` |
| core health_trends | Nothing measured | 48 nulls per series, no day, `empty` |
| core health_trends | The sample's pace | one a minute |
| core health_trends_home | A sample in a home with a probe, a feed, Wi-Fi | the probe's memories, the feed's RSSI and writes, PSRAM limits from its total |
| core health_trends_home | Ethernet without then with a speed | one minute down |
| core health_trends_home | Boot cause `watchdog` | today's restart is `watchdog` |
| core health_trends_home | The saver over midnight, then a stop, then a start | no write, one at the close, one at the stop; the start reads both and continues the 7th |
| core health_trends_home | A failed write | not retried at the next turn; a minute later |
| core health_trends_home | A corrupt file | an empty history |
| core health_trends_home | The load meter window | its maximum, reset when taken; the since-boot maximum kept |
| core health_trends_home | The route: administrator, no token, other methods | 200 with the answer, 401, 405 |
| core users, sowel_link | A standard session and Sowel's token on the route | 403 |
| core memory_worst_case | 30 longest days, 48 points, the answer | under the ceiling, not raised |
| ui HealthTrendsCard | The box's figures, by default | the verdict, four lines over 24 h, tones, four dashed floors; no table, the disclosure closed |
| ui HealthTrendsCard | The toggle on 30 days, the pointer on the first day | one point a day, today's value, four incident marks, the date and value; back to 24 h |
| ui HealthTrendsCard | Pointer over a half hour, leave, arrow key | its time and value, coloured; today's back; the keys walk |
| ui HealthTrendsCard | The disclosure opened, then closed | today on top, "Off", red cells, "24 h", the restart cell's reasons on a tap; the table gone |
| ui HealthTrendsCard | A day that lost its cable | "-55 dBm, Ethernet 2 min down", orange; "The Ethernet cable was lost (1)" |
| ui HealthTrendsCard | Stable, a drop | the verdict's line |
| ui HealthTrendsCard | Nothing measured, no day; then 30 days | collecting, no verdict, no disclosure; the first-day line |
| ui HealthTrendsCard | The Mac | only the lock row; "Stable today" |
| ui HealthTrendsCard | A phone's width | the table scrolls inside its own wrapper; verdict and lines outside it |
| ui HealthTrendsCard | French | the texts in French |
| ui HealthTrendsCard | The route fails | the error, no line, no table |
| ui HealthTrendsCard | The colours at the limits; the table's off days | as the limits; gaps filled, 31 rows at most |
| ui ResourcesPage | The page | the new card between Resources and Health |
| box | After an hour; the morning after | two points per series; the first day closed, `flash:` +1 for it |

## Validation

- [x] Validate command green (`--changed`, 2026-12-07)
- [ ] Agent review done, blocking findings fixed
- [ ] Box pass done, result in the spec
