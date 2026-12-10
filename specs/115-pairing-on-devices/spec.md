# Spec 115: pairing-on-devices

## Context

The user (2026-12-10): "Quand on clique sur Découverte on perd la vue sur les équipements déjà
appairés. Je ne trouve pas la UI / UX bien faite." Today "Add devices" on the Devices page leaves
for a separate Discovery screen (spec 019) that shows only the devices found since it opened, and
forgets them when it is left; the "Set up" buttons (spec 063) sit in a list under the table, away
from their rows.

Sowel has no pairing screen to port: its Zigbee2MQTT plugin pairs through Zigbee2MQTT's own web
page (`ui/src/components/integrations/IntegrationDrawer.tsx` offers start, stop, restart only), and
its Devices page has no pairing control. So the layout is Solite's own, built from Sowel's parts
(`PageHeader`, `PageHeaderButton`, `DeviceList`, the "New" badge, tokens). A clickable mock-up was
agreed with the user (2026-12-10).

## Goals

1. Pairing happens on the Devices page, the home's devices staying in view.
2. A device found comes first in the list, marked "New", with "Set up" on its own row.
3. The button says what it does: "Allow pairing" ("Autoriser l'appairage", the user's words).

## Out of scope

- A hint after pairing ("add it to an equipment"): "Set up" on the row does it (the user,
  2026-12-10); the roadmap inbox line of 2026-11-25 is closed by this spec.
- The core and the pairing route (`GET` and `POST /api/v1/integrations/solite/permit-join`): unchanged.
- The Setup dialog (spec 063): unchanged.
- Integrations other than Zigbee (there is none).

## Requirements

### R1: The button and the strip (Devices page)

- The header's primary button is "Allow pairing" ("Autoriser l'appairage"; `PageHeaderButton`,
  the `Radio` icon, icon only under `sm`, as the other header buttons). It opens pairing for 180 s
  (`POST permit-join {"time": 180}`), as "Add a device" did.
- While pairing is open, the button is hidden and a strip shows between the header and the list:
  `bg-primary-light`, a light `border-primary/20` border (Sowel's info banners), `rounded-md`; at its left a pulsing dot (still
  with `prefers-reduced-motion`) and "Pairing allowed: put the device in pairing mode"
  ("Appairage autorisé : mettez l'appareil en mode appairage"), followed by the count of devices
  found while it is open ("2 found", "2 trouvés"; none at zero); at its right the countdown
  ("172 s", from the route's `remaining`, tabular figures) and "Stop" ("Arrêter", `POST
  {"time": 0}`). The radio's refusal shows its text under the strip, as today.
- When the page opens, an administrator's page reads the route (`usePairing.refresh()` on mount):
  pairing already open (from another tab) shows the strip with the remaining time; a failed read
  shows its text in the error line under the header, no strip, the button stays.
- At the end of the countdown or on "Stop", the strip goes and the button comes back.
- The empty Devices page (no device yet) says, to an administrator, "Allow pairing, then put the
  device in pairing mode" ("Autorisez l'appairage, puis mettez l'appareil en mode appairage")
  instead of its link to Discovery (the header button is the one way); to a standard user, "No
  device yet" ("Aucun appareil pour l'instant") with no link.
- The pulsing dot pulses only without `prefers-reduced-motion` (`motion-safe:animate-pulse`).

### R2: The devices found

- A `device.discovered` while the Devices page is open marks the device "New" (the badge of
  today), whether pairing was allowed from this page or not, and puts it first in the list, the
  latest first, its row highlighted (`bg-primary-light`); the other devices keep their order (by
  name). With tabs (past one integration), the same order inside each tab's list. Any
  integration's device is marked (Discovery kept only Zigbee's).
- The strip's "N found" is the number of marks of this page visit (it does not restart when
  pairing is allowed again; it restarts when the page is left).
- A marked device removed leaves the list, its mark and the count; its Setup dialog, if open,
  closes.
- A "New" row has "Set up" ("Configurer") in its last cell, beside delete: it opens the Setup
  dialog (spec 063) for that device. Other rows have no "Set up".
- The marks stay when pairing ends; they go when the Devices page is left (as Discovery's did when
  it was left). At most 64 marks (today's bound).

### R3: Discovery becomes a shortcut

- The sidebar's "Discovery" entry (Connections) stays; it and any `#/discovery` or
  `#/discovery/<integration>` address open the Devices page and, for an administrator, allow
  pairing unless it is already open (then the countdown goes on). The address is replaced by
  `#/devices` (`location.replace`, so Back does not come back to it and a reload does not allow
  pairing again); the sidebar then highlights Devices. A standard user, who has no Devices page
  (an administrator's page, `AdminRoute`), goes on to the dashboard as for `#/devices`: no
  pairing, no error.
- The Discovery screen (`DiscoveryPage`, `ZigbeeDiscovery`) is gone, with its integration tab bar
  and device counts and its "See all the devices" link. `integrations.ts` stays (the Devices tabs
  use it).

### R4: What stays

- Pairing is an administrator's action, as today: a standard user's Devices page shows no
  "Allow pairing", no strip and no "Set up" (hidden, not refused).
- The Devices list's columns, live updates, delete and row click (to the device's page) are
  unchanged; a click on "Set up" does not open the device's page.

## Living spec delta

### docs/living-spec/README.md

- **Devices**: "Add devices" opens Discovery → "Allow pairing" opens pairing on the page (R1), the
  devices found first, marked "New", with "Set up" (R2); the empty page's text.
- **Discovery**: the paragraph becomes the shortcut of R3.
- The sidebar's Connections group: Discovery opens Devices with pairing allowed.

### No longer true

- README, Devices: "'Add devices' opens Discovery".
- README, Discovery: the whole screen ("the integration's name as a heading", "'Add a device'
  opens pairing", "leaving the screen empties it").
- README, every other sentence naming Discovery or "Add devices" (the implementer greps
  `Discovery`, `Add devices`, `addDevices` in docs/: the first-start steps, the Plugins line, the
  sidebar); D61's "Discovery offers no next step" is history, left as it is.
- `docs/architecture.md` (Interface row): "Discovery per integration (`components/discovery/`,
  `store/usePairing.ts`) pairs".
- `docs/design-system.md`: `PageHeader` used by "Discovery"; the sidebar's Discovery item.
- D30 (`docs/decisions.md`): "a Discovery screen per integration in the place of Sowel's
  Integrations entry": replaced by D144, never edited.

## Acceptance criteria

- [x] "Allow pairing" opens pairing; the strip with its text, count, countdown and Stop; the
      button back at the end (tests).
- [x] Opening the page while pairing is open shows the strip (test).
- [x] A device discovered: first, "New", highlighted, "Set up" on its row opens the Setup dialog;
      the marks stay after Stop and go when the page is left (tests).
- [x] `#/discovery` and `#/discovery/solite` land on `#/devices` with pairing open; the sidebar
      entry too (tests).
- [x] The radio's refusal shown; a standard user's page unchanged by the strip (tests).
- [x] French and English texts (tests); the interface's first load under 200 KB gzip (the
      validate budget step).
- [x] Demo: the strip wrapping at a phone width (screenshot).

## Edge cases

- Pairing opened from another tab: R1's strip with the remaining time.
- The route fails when the page opens: no strip, the button stays (the error line as today).
- A device discovered then removed while marked: it leaves the list and its mark.
- More than 64 found: the oldest mark drops (today's bound).
- Phone width: the strip wraps (text above, countdown and Stop below); the header button is an
  icon.

## Sowel contract

No Sowel equivalent (Sowel pairs through Zigbee2MQTT's page). Sowel's `PageHeader`,
`PageHeaderButton`, `DeviceList` and its "New" badge are reused; the layout is Solite's own (D144).

## Decided with the user (2026-12-10)

- Pair from the Devices page; the Discovery entry kept as a shortcut; no hint after pairing.
- The button "Autoriser l'appairage" (the user's words), the strip "Appairage autorisé".

## Where it runs

Interface only, in the browser; the core and the route are unchanged. Demo on the Mac with the
simulated radio (`--sim`); no flash.

## How the user will check it

On the Mac with the simulated radio: the Devices page with its devices, "Allow pairing", the strip
counting down, two devices arriving first marked "New" with "Set up"; the Discovery entry landing
there. Screenshots in Hybrid and Dark, a phone width.

## Result

2026-12-10, on the Mac with the simulated radio (two devices paired first, a relay joining 40 s
after the start), the interface of the branch: the Devices page with "Autoriser l'appairage"; the
strip "Appairage autorisé : mettez l'appareil en mode appairage", the countdown and "Arrêter"; the
relay first, marked "Nouveau", "Configurer" on its row opening the Setup dialog, the strip counting
"1 trouvé", the two paired devices still listed; the sidebar's Discovery landing on `#/devices`
with the countdown going on; the strip on two lines at a phone width. Screenshots in Hybrid and
Dark. `validate.sh --pre-merge` green.
