# Spec 109: ethernet

## Context

The Dongle Max has an Ethernet port (IP101 PHY on the ESP32's RMII). Today the choice `ethernet`
starts no link and `auto` always ends on Wi-Fi. A probe image on 2026-12-06 settled the hardware on
the debug box, cable to the user's router: `EthDriver::new_rmii` (IP101, PHY address 1, MDC 23, MDIO
18, the 50 MHz clock in on GPIO0), the PHY powered by **GPIO5 high** after the boot (the box boots
normally), link up 100M full in 3 s, an address by DHCP, ping and HTTP answered on it. The user
chose the experience the same day: plug and power with no Wi-Fi step; the box found at
`solite.local` as well as `solite-xxxxxx.local`; a lost cable falls back to Wi-Fi.

## Goals

1. A box with a cable at boot (choice `auto` or `ethernet`) runs on Ethernet: address by DHCP,
   the interface, the API, the live seat, mDNS and the update checks over the cable.
2. First install by cable: power and cable only, no hotspot, the first account within the 10
   minutes, the box at `http://solite.local`.
3. The box answers `solite.local` (when no other box holds it) and `solite-xxxxxx.local`, on
   Wi-Fi and Ethernet.
4. A cable lost for 1 minute on `auto`, with Wi-Fi settings stored, restarts the box on Wi-Fi.

## Out of scope

- A hot switch between links without a restart (decided 2026-11-21).
- Sowel listing the boxes it finds by mDNS: a Sowel issue (roadmap inbox).
- Static IP addresses (DHCP only).

## Requirements

### R1: Cable at boot

The radio image powers the PHY (GPIO5 high) after the boot, starts the EMAC and waits up to 5 s for
the link. Link up: the cable is present. The core's choice (`solite_core::network`) then decides as
today (`auto`: cable → Ethernet, else Wi-Fi; `ethernet`: Ethernet; `wifi`: Wi-Fi). When the choice
is Wi-Fi, the Ethernet driver is stopped and freed and GPIO5 driven low (its DMA buffers given back)
before the Wi-Fi starts; the two links never run together. The `network:` line says it:
`network: ethernet (setting auto, cable)`, `network: wifi (setting auto, no cable)`.

### R2: The Ethernet link

DHCP with the box's name as host name (`solite-xxxxxx`); the HTTP server, the live seat, SNTP, the
update checks and mDNS on it; its lines: `ethernet: link up 100M full`, `ethernet: address <ip>`,
`ethernet: link down`. The system event loop is shared (taken once at start); the Wi-Fi's handler
of "got an address" ignores another interface's event (today it logs the Ethernet's address as
Wi-Fi's).

### R3: Names

mDNS announces `solite-xxxxxx.local` (unchanged, spec 102) and the alias `solite.local` for the
box's current address, on the active link. If another device already answers `solite.local`, the
box drops its alias (logged `mdns: solite.local taken, kept solite-xxxxxx.local`) and keeps its own
name.

### R4: A lost cable

On Ethernet with the choice `auto`: the link down for 60 s in a row and Wi-Fi settings stored → the
box restarts (`ethernet: no link for 60 s, restarting on Wi-Fi`); at that start the cable test finds
no link and `auto` picks Wi-Fi. Without Wi-Fi settings, or with the choice `ethernet`, it waits for
the cable (the link back gives the address back). A cable plugged into a box running on Wi-Fi is
taken at the next start.

### R5: First install by cable

A blank box (no settings, no account) with a cable: Ethernet, no hotspot (the hotspot only serves
the Wi-Fi choice), the first account's window of 10 minutes after the power-on as today, the box at
`solite.local`.

### R6: What the interface shows

The network status the interface already reads (the route and the card the implementation finds:
Settings, the Sowel card) says the active link (`ethernet` or `wifi`), and for Ethernet its speed;
the network choice `auto` / `wifi` / `ethernet` stays where it is set today. French and English.

### R7: Memory

The internal RAM's lowest on Ethernet, after the interface's pages and an automatic check, stays
above the 64 KB floor (D23); measured on the box against Wi-Fi's (92 KB today) and written in
`docs/memory-budget.md`. The Ethernet's sdkconfig (`CONFIG_ETH_ENABLED`, the ESP32 EMAC, RMII, the
clock input on GPIO0, DMA buffers) joins the radio image's defaults.

### R8: Precisions (spec review, decisions of 2026-12-06)

- **Serving off the link**: the HTTP server, the live seat, mDNS, SNTP, the clock wait and the
  snapshot move out of `wifi::run` into a serving loop that runs on whichever link is up (normal and
  safe mode); `radio_engine::spawn` gets the home whatever the link; `CLOCK_SET` set at once only
  when the choice is Wi-Fi without settings, never on Ethernet.
- **One name on both links**: `solite-xxxxxx` from the Wi-Fi station MAC read from eFuse
  (`esp_read_mac`), without starting the Wi-Fi; the same on both links (tested).
- **Randomness**: on an Ethernet boot no radio feeds the generator, so `bootloader_random_enable`
  stays on for the whole run (Wi-Fi never starts in that boot); said in D138.
- **Peripherals** taken once in `run_radio` and handed to the adapters.
- **Cable test only for `auto`** (5 s at most); `ethernet` powers the PHY and starts without
  waiting; `wifi` never powers it. A link up after the 5 s on `auto` is taken at the next start.
- **Lost cable (R4)**: a supervisor reason `cable-lost`, not counted toward the safe mode's
  restart loop; **at most one per power-on**: a mark in RTC memory keeps `auto` on Wi-Fi until the
  next power-on (tested in the core); that restart is not a power-on (no hotspot, no first-account
  window).
- **No address at a first install**: a box on `auto` with a cable, no address within 60 s, inside
  the 10 minutes after a power-on and with no Wi-Fi settings, stops the Ethernet and opens the
  setup hotspot (logged `ethernet: no address in 60 s, opening the Wi-Fi setup`).
- **GPIO5 low** (PHY off) and **a boot with the clock on GPIO0 after a software restart, a panic
  and an update** are checked on the box before "measured" is written (acceptance steps).
- **mDNS alias**: `mdns_delegate_hostname_add("solite", <current address>)` through the raw API,
  updated at each new lease; before adding, `mdns_query_a("solite")` for 2 s: added only when
  nobody answers (two boxes starting together may both take it: accepted); the decision in the
  core (tested).
- **Status (R6)**: `GET /api/v1/system/resources` gains `network: {link: "wifi"|"ethernet",
  speedMbps?}` (Solite's own field); the Resources card shows the link; a few hundred bytes of the
  170 KB gzip budget.
- **Memory (R7)**: DMA buffers 512 B × 10 RX + 10 TX (the probe's), the budget row corrected; the
  internal RAM's lowest measured on Ethernet and on a Wi-Fi boot after the cable test (EMAC started
  then freed) against 92 KB.
- **The box check script** (living spec ~3159) accepts an Ethernet boot (`network: ethernet`,
  `ethernet: address`, `serving:`).
- **Sowel**: the card keeps the address first; on a switch to Wi-Fi the box's address changes and
  the user may need to attach Sowel again (accepted for now, roadmap inbox: the box telling Sowel
  its new address).

## Living spec delta

### docs/living-spec/README.md

- "Chooses its network": the cable test at boot (R1), Ethernet started for the choice `ethernet` or
  `auto` with a cable, the lost-cable restart (R4); "the choice `ethernet` starts no link" removed.
- "Joins Wi-Fi from a phone": unchanged but the first install by cable (R5) said.
- The mDNS section: the `solite.local` alias (R3).
- The log lines of R1, R2, R4; the interface's link display (R6).
- `docs/hardware.md`: GPIO5's level measured (high powers the PHY).

### No longer true

Every "Ethernet is not in this spec / starts no link" sentence (living spec, `docs/hardware.md`,
`specs/101` is history); the roadmap row.

Corrected in this change:

- living spec, start-up lines: "the radio image logs `network: wifi (setting auto)`" (now the
  link and the cable test's word);
- living spec, "Chooses its network": "the choice `ethernet` starts no link in this image";
- living spec, "Joins Wi-Fi from a phone": "The choice `ethernet` opens nothing" (the first
  install's fallback);
- living spec, the announce: "without Wi-Fi nothing announces" (without a link);
- living spec, the supervisor's reasons and `lastIncident` (`cable-lost` added);
- living spec, the radio box check: the `network: ethernet (setting <s>), not in this image, no
  link started` line and the Wi-Fi-only `serving:` rule;
- `docs/hardware.md`: GPIO5's level "unknown";
- `docs/memory-budget.md`: the Ethernet row (about 40 KB of default DMA buffers);
- `docs/architecture.md`: the radio image's start ("reads `/data/wifi.json`, starts the Wi-Fi
  station"), the serving loop and the network module;
- D24's "Wi-Fi first" and D33's "`ethernet` starts no link": replaced by D138 (not edited).
- The roadmap row: left to the session (`docs/roadmap.html` lives on `main`, D101).

## Acceptance criteria

- [x] Core: the choice with cable present/absent for each setting (tests).
- [x] On the box, cable in: `network: ethernet (setting auto, cable)`, an address, the interface and
      API over the cable, `solite.local` and `solite-xxxxxx.local` resolve from the Mac, the
      interface shows Ethernet, internal RAM's lowest measured.
- [x] Cable out for 60 s: the restart on Wi-Fi; cable back and a power-on: Ethernet again.
- [x] First install by cable on a blank storage (after a backup, restored at the end).

## Edge cases

- Link flapping under 60 s: no restart.
- `ethernet` chosen and no cable: no Wi-Fi, waits; the safe mode keeps the cable test.
- Two Solite boxes on one network: the second keeps only `solite-xxxxxx.local`.
- DHCP gives no address: logged, retried; R4's timer counts the link, not the address.

## Sowel contract

None (the box's address and name already reach Sowel; listing boxes by mDNS is Sowel's side).

## How the user will check it

With the user at the box (cable to the router), one flash with `--keep-storage` then the steps of
the acceptance criteria; the first install by cable with a backup before and a restore after.
**Result (2026-12-06, the debug Dongle Max, the user at the box, cable to the router).**
- Cable at boot on `auto`: `network: ethernet (setting auto, cable)`, link 100M full, address by
  DHCP, `serving:`, `mdns: solite.local for <ip>`; `solite.local` and `solite-b5a42c.local` resolve
  from the Mac to the Ethernet address; the API over the cable; Resources `network: ethernet 100`;
  internal RAM 108 KB free (lowest 93 KB).
- Cable unplugged: the box restarted on Wi-Fi by itself, `solite.local` followed it, `network: wifi`.
- Cable back and a power-on: Ethernet again.
- First install by cable (storage erased after a backup): no hotspot, `setupRequired` on the
  Ethernet address, the first account made through `http://solite.local` (201), the backup restored
  (`accounts` and `wifi` true), the home, the recipe and Ethernet back.
- A cold boot on `auto` with no cable (the Ethernet stopped then Wi-Fi): Wi-Fi in 12 s; first
  80 KB free (13 KB held by the MAC and PHY objects esp-idf-svc never deletes), fixed: 96.6 KB free,
  lowest 93.4 KB.
- Found and fixed on the way: a boot crash (SNTP before `esp_netif_init`), the Host rule refusing
  `solite.local` (403). Not run on the box: a panic or update restart with the cable in (the
  lost-cable restart is a software restart with the PHY's clock running and booted normally).
