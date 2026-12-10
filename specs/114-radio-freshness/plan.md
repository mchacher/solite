# Plan: Spec 114

## Steps

- [x] 1. Living spec delta applied (README: route, card, list)
- [x] 2. Core: `RadioStats`, registry wiring, start and shift, `RadioResources`, `resources(now)`
- [x] 3. Host and firmware: every caller of `resources` passes its time (no other change)
- [x] 4. API: the `radio` field
- [x] 5. UI: the Zigbee line and the badge; the Devices column; i18n
- [x] 6. Tests (below), docs (D143, architecture), what this makes false corrected
- [ ] 7. Validate (done: --changed green); review; demo on the debug box (read only, no flash)

## Test plan

| Module | Scenario | Expected |
| --- | --- | --- |
| radio_stats | A message counted | `last_message` set, `per_hour` 1 |
| radio_stats | Messages over several minutes | `per_hour` sums the last 60 minutes |
| radio_stats | A message at minute 0 | Counted at minute 59, not at minute 60 (the ring's bound) |
| radio_stats | 70,000 messages in a minute | The count saturates, no panic |
| radio_stats | A clock going backwards | No panic, not silent |
| radio_stats | Silent from the last message | true 1 ms past the limit, false at it |
| radio_stats | Silent before any message | Counted from the start |
| radio_stats | The clock set late | `last_message` and `started` shifted; `perHour` counts only the later minutes |
| radio_stats | Before the start is known | Not silent |
| registry | A paired device's measure, report and announce | Each recorded |
| registry | A stranger's message | Not recorded |
| registry | Limits | 10 min with a mains device (also mixed with battery), 1500 min with battery or unknown power only, `None` and not silent with no device |
| api (system) | `GET /system/resources` | The `radio` JSON with its five fields, camelCase |
| ResourcesCard | Messages | "last message … ago, N in the last hour", EN and FR |
| ResourcesCard | No message since the start | Its text |
| ResourcesCard | No device | Its text, never orange |
| ResourcesCard | Silent | The line orange, the badge "Watch" |
| ResourcesCard | Not silent, no device, no message yet | The badge unchanged by the radio |
| ResourcesCard | No `radio` field | No line (unchanged card) |
| DeviceList | A device seen | Its relative time in the column |
| DeviceList | A device never seen | "Never" |
| DeviceList | A live `lastSeen` change | The cell updates |
| DeviceList | French | "Vu le", "Jamais" |

## Validation checklist

- [x] `sh scripts/validate.sh --pre-merge` green
- [x] The interface's budget (200 KB gzip) held
- [x] code-reviewer ran
