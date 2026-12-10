# Spec 114: radio-freshness

## Context

Roadmap row 2, "The box still hears its devices" (the user, 2026-12-10: "je ne crois pas qu'on
ait un indicateur de fraîcheur quelque part"). A box left a month alone in an annex must show at a
glance that its radio still hears its devices. Today each device's `lastSeen` is only on the
device's own page; nothing tells the radio as a whole is alive.

The roadmap row had three parts. Phase 1 found the second one already built: a device silent too
long turns offline (10 minutes for a mains device, 25 hours for a battery or unknown one, the
Zigbee2MQTT availability rule Sowel relies on, with the pings of a quiet mains device), checked at
every engine turn (`engine/mod.rs`, `refresh_status`) and sent live as `device.status_changed`.
Sowel's own code has no other rule (its Zigbee2MQTT plugin gives the availability). So this spec
builds the two other parts and changes nothing in the status rule.

The user asked to reuse Sowel's UI and UX where possible (2026-12-10).

## Goals

1. The Resources card says when the radio last heard one of the home's devices and how many
   messages it heard in the last hour, in orange after an unusual silence.
2. The Devices list shows when each device was last seen, as Sowel's list does.

## Out of scope

- A change to the offline rule or its timeouts (already as Zigbee2MQTT's; see Context).
- A history of the messages over time (the health lines of spec 112 stay four).
- Messages from devices that are not paired (a stranger's frames) are not counted.
- Sorting the Devices list (the list is cut on purpose, spec 019).

## Requirements

### R1: The radio's counter (core)

- Each message of a paired device is counted where the registry marks it seen (`mark_seen`, every
  path: measures, reports, announces, ping answers): the time of the last one (wall clock, the
  same `now` that sets `lastSeen`) and the count per minute in a ring of 60 slots keyed by the
  minute's number `now / 60000` (a slot whose minute is 60 or more minutes old counts nothing; a
  count saturates at 65,535). Fixed size, about 0.5 KB; nothing grows with devices or time. A
  stranger's frame (not paired) is not counted.
- The engine's start is the first `observe_wall` (its first turn).
- The clock set late (D45): the last message and the start are shifted with the other dates; the
  ring's minutes are not, so `perHour` counts only the minutes after the jump for the next hour.
  A clock going backwards never panics (saturating differences).
- Lost at a restart (the last message is then unknown until the next one).

### R2: The answer

`GET /api/v1/system/resources` gets a field `radio` (Solite's own route, camelCase):

```json
"radio": {"lastMessageAt": "2026-12-10T18:00:12.000Z" | null, "perHour": 85, "devices": 3,
          "silentAfterMin": 10, "silent": false}
```

- `lastMessageAt`: the last counted message (ISO 8601 with milliseconds, as `lastSeen`), `null`
  before the first since the start.
- `perHour`: the messages of the last 60 minutes.
- `devices`: the paired devices.
- `silentAfterMin`: 10 when at least one paired device has `powerSource` mains (its pings make it
  answer at least every 10 minutes), else 1500 (25 hours, the limit of battery devices and of
  those of unknown power, which count as battery as in the offline rule); `null` with no device.
- `silent`: true when there is a device and `now - reference > silentAfterMin x 60000` (strictly),
  the reference being the last message, or the engine's start when there was none since; false
  before the start is known. Decided in the core, so the interface does no arithmetic on clocks.
- The field is always there (the core sends it on the Mac and the box); `resources` takes the
  request's time (`resources(now)`, every caller updated, no wrapper).
- The silence is the radio's as a whole: one device gone quiet while others talk is already the
  offline rule's job (its status and badge).

### R3: The Zigbee line on the Resources card

- Under the network line (or in its place when there is none, the Mac), one line in the same
  style (`text-small text-text-secondary`):
  - "Zigbee: last message 12 s ago, 85 in the last hour" ("Zigbee : dernier message il y a 12 s,
    85 sur la dernière heure"); the age is Sowel's `RelativeTime` (it ages on its own: every 5 s
    under a minute, every 30 s under an hour, every minute beyond);
  - before any message since the start: "Zigbee: no message since the start" ("Zigbee : aucun
    message depuis le démarrage");
  - no paired device: "Zigbee: no device paired" ("Zigbee : aucun appareil appairé");
  - `silent` true: the line in orange (`text-warning-ink`), the same words.
- The card's badge (spec 113 R4) also counts the radio: `silent` is orange ("Watch"); not silent,
  no device or no message yet add nothing (they never make the badge green or orange by
  themselves).
- The `radio` field absent (an older box): no line.

### R4: Last seen on the Devices list

- A column "Last seen" ("Vu le", Sowel's `devices.col.lastSeen`) at the right, as Sowel's
  `DeviceList`: header right-aligned and hidden under the `sm` width
  (`hidden sm:table-cell`); the cell `text-micro text-text-tertiary`, Sowel's `RelativeTime` of
  the device's `lastSeen`, "never" ("jamais", the existing `common.never`, as on the device's page) when `null`. No sort button.
- It updates live, as Sowel's: a `device.data.updated` event moves the device's last seen to its
  timestamp (Sowel's `updateDeviceHeartbeat`, ported back into the devices' store), and a
  `device.status_changed` to the browser's time (unchanged). Each
  cell has its own `RelativeTime` timer, as in Sowel (one per device; the number of devices is
  bounded by the registry).

## Living spec delta

### docs/living-spec/README.md

- The resources route (`GET /api/v1/system/resources`): the `radio` field of R2.
- The Resources card: the Zigbee line of R3 and the badge counting `silent`.
- The Devices list (README "**Devices**: `#/devices`: every device by name, with its status, name
  (editable), manufacturer, model and Equipment column"): add "and when it was last seen".
- The route's JSON where `GET /system/resources` is described: the `radio` field.

### No longer true

- README, the Resources card's badge, "the worst of the verdict ..., the last measured half hour
  of each line ... and the Recipes and Storage bars": add "and the radio's silence".
- README, "when resources fails, ... no network line": add "no Zigbee line".
- `DeviceList.tsx`'s header comment, "no sort buttons, source, battery, LQI or last-seen
  columns": the last-seen column is there now.

## Acceptance criteria

- [x] Core: a paired device's message is counted (time and minute); a stranger's is not; the
      ring at 60 minutes (the 61st minute drops the oldest); `silent` from the last message, from
      the start before any, false with no device; `silentAfterMin` 10 with a mains device, 1500
      without, `null` with none (tests).
- [x] API: the `radio` field's JSON (test).
- [x] UI: the four line texts, the orange when silent, the badge (orange when silent; unchanged
      with no device or no message yet), no line without the field; the Devices column with a
      date, with "Never", updated by a live change (tests, French and English).
- [x] The interface's budget: a few hundred bytes gzip (one line, one column, six texts).
- [ ] The box (read only, no flash): on the debug box, the route's `radio.devices` is 3 and its
      `lastMessageAt` within the last minutes; the card shows the Zigbee line. The Mac with the
      simulated radio is the main demo.

## Edge cases

- No device paired: "no device paired", never orange.
- A box restarted: "no message since the start" until the first one, orange only after the limit.
- The clock set late (D45): the last message's date moves with the others (`observe_wall`); the
  ring is keyed by the minute and simply misses the shifted minutes.
- Only battery devices: orange after 25 hours of silence only (a motion sensor may be quiet for
  hours).

## Sowel contract

`devices.col.lastSeen`, `RelativeTime` and `formatRelativeTime` are Sowel's
(`ui/src/components/devices/DeviceList.tsx`, `ui/src/components/RelativeTime.tsx`,
`ui/src/lib/format.ts`, `ui/src/i18n/locales/*.json`). `radio` is in Solite's own route; Sowel has
no equivalent (its integrations show an offline count, not a last message).

## Decided in autonomy (2026-12-10)

- The offline rule stays (already Zigbee2MQTT's, the source Sowel uses).
- The silence limit: 10 minutes with a mains device, 25 hours without (D143).
- Ping answers count as messages: they are the device answering.
- The rate is the rolling last 60 minutes.

## How the user will check it

On the debug box with its three devices: the Resources card shows "Zigbee: last message … ago, N
in the last hour"; the Devices list shows each device's "Last seen". Screenshots in Hybrid and
Dark, a phone width.

## Result

2026-12-10, on the Mac with the simulated radio (scenario `garage`: a temperature sensor, a motion
sensor, a relay; the interface of the branch): the route answered `{"lastMessageAt": "...",
"perHour": 38, "devices": 3, "silentAfterMin": 10, "silent": false}`; the card showed "Zigbee :
dernier message à l'instant, 38 sur la dernière heure"; with the answer made silent, the line and
the badge in orange ("À surveiller"); with no device, "aucun appareil appairé", never orange; the
Devices list showed "Vu le" with "il y a 25 s", "à l'instant", "il y a 2 min 39 s", hidden at a
phone width. Screenshots: Hybrid and Dark, desktop and phone. The interface's first load 154.2 KB
gzip (budget 200 KB). The box's check (read only) comes with the next release: the debug box runs
0.14.3 and is not flashed for it.
