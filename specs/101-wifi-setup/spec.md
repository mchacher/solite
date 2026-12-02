# Spec 101: Wi-Fi with no computer (the box's own hotspot)

## Context

Roadmap row "Wi-Fi with no computer" (Next; work notes E3d): "A box flashed with no network set
opens its own Wi-Fi hotspot; join it from a phone and pick the home Wi-Fi network, then the box
joins it. Ethernet cable as an alternative."

Today the radio image joins the Wi-Fi network of `/data/wifi.json`, which only the serial console
writes (`sh scripts/box.sh wifi`, the console's `wifi-set` and `wifi-forget` lines, spec 022 and
023, D33). A Sowel user who flashed a public release, or who changed their router, needs a
computer and the USB cable to give the box its network. The true north asks for a box that a
person sets up alone: "pair a sensor and pick the room" supposes the box is already on the home's
network. This spec gives the box a way onto the network from a phone.

What exists and is reused:

- the Wi-Fi rules of the core (`crates/core/src/network.rs`: `WifiSettings`, its bounds and
  validation, `Backoff`, `wifi_reason`, the lines; spec 022);
- the station of the firmware (`firmware/src/wifi.rs`: `start`, `run`, settings in RAM only, the
  host name `solite-<6 hex>`, SNTP; spec 023);
- the presence rule of the first account (D47 to D49, `auth::presence::BootPresence`,
  `BOOT_CONFIRM_MS` = 10 minutes after a power-on boot);
- the `Host` rule and the router (`api::host_allowed`, `api::Reach`, `api::handle_guarded`);
- the interface's first-start screen (`ui/src/components/auth/SetupPage.tsx`, `AuthScreen.tsx`)
  for the look.

**Ethernet is not in this spec.** The Dongle Max's Ethernet is an IP101 PHY on the ESP32's RMII
(`docs/hardware.md`: MDC 23, MDIO 18, a 50 MHz clock in on GPIO0, which is a strapping pin, and a
PHY power pin 5 whose active level is not published). Driving it is a piece of its own (the EMAC
driver, the PHY's power and clock, the cable detection that D24's `auto` waits for, a box check
with a cable), with nothing in common with the hotspot but D24's choice, which already exists. It
goes to the roadmap as its own row (the work notes call it E3e).

## Goals

1. A box with no Wi-Fi settings, started by a power-on, opens an open Wi-Fi hotspot named
   `Solite-<6 hex>` for at most 10 minutes; a phone that joins it is shown a page (the phone's
   "sign in to network" page, or `http://172.31.255.1/`) that lists the Wi-Fi networks the box
   sees, takes a name and a password, and has the box join that network.
2. Once joined, the page shows the box's address on the home's network and its name; the box
   keeps the settings in `/data/wifi.json` (as the console does), closes the hotspot two minutes
   later, and runs on the home's network **without restarting**, so the first account can still
   be made within the 10 minutes of the power-on (D47 to D49).
3. A box whose stored network is not joined within 2 minutes of a power-on (the router changed,
   or its password) opens the same hotspot, for the rest of the 10 minutes, while it keeps trying
   the stored network; it closes as soon as the stored network is joined.
4. The hotspot can never reach the home: it serves only the Wi-Fi page and its three routes, never
   the home's API, its files or the first account's setup.
5. The logic (when the hotspot opens and closes, the join's outcome, the network list, the routes,
   the captive DNS answer) is in the core and tested on the Mac; the Mac host can show the page
   with a simulated Wi-Fi (`--wifi-setup`), for the demo.

## Out of scope

- **Ethernet** (E3e): its own roadmap row, see Context.
- Changing the Wi-Fi network from the interface while the box is on the home's network (a
  Network card in Settings): a roadmap inbox line. Today: `box.sh wifi`, or the fallback hotspot
  after a power-on when the old network is gone.
- A password on the hotspot (WPA2): turned down by D127 (see R2 and "Decided in autonomy"); an
  open question for the user.
- mDNS (`solite-xxxxxx.local`): spec 110's increment 110b. The page shows the address and the
  name instead.
- The box's button (a long press to open the hotspot or to factory-reset): the button is not wired
  (spec 029, D48); the power-on stands for the person at the box, as for the first account.
- 5 GHz networks: the ESP32 has a 2.4 GHz radio only; the page says so.
- WPA2-Enterprise, captive networks on the home side (a hotel's portal), networks that need a
  static address: not supported, as today.
- An LED pattern for the hotspot's state (the LED's level is not known, `docs/hardware.md`): the
  inbox line of 2026-12-01 stays.
- The other images (box, sim, measuring, QEMU): they start no link and open no hotspot.

## Requirements

### R1: When the hotspot opens (radio image, choice Wi-Fi)

R1.1. The hotspot is only ever opened by the radio image, when the network choice of D24 is Wi-Fi
(`auto` without a cable, or `wifi`). The choice `ethernet` opens nothing (as today it starts no
link).

R1.2. **The window.** The hotspot is open only inside the setup window: the 10 minutes after a
power-on boot (`auth::presence::BOOT_CONFIRM_MS`, 600,000 ms, the same boot kinds as the first
account's presence: the boots the firmware reads as `ResetReason::PowerOn` (`radio_engine.rs`: a
power-on, and the external or USB reset that opening the serial port causes); never a software
restart, a crash, a watchdog or a brown-out). A boot that is not a power-on never opens it and logs `wifi-setup: no hotspot
(not a power-on: unplug the box and plug it back in)` when the box has no usable settings.

R1.3. **No settings.** At a power-on boot with no usable Wi-Fi settings (`/data/wifi.json`
missing, refused by `network::wifi_settings`, or unreadable), the hotspot opens at once, within 5 s
of the `network:` line.

R1.4. **The fallback.** At a power-on boot with valid settings, the box tries its stored network as
today. When it has not got an address 120 s (`FALLBACK_MS`) after the station's start (the
portal's clock, and the window's, start with the station, a second or two after the boot), the hotspot
opens for the rest of the window, and the stored network keeps being tried (R4.6). A box that
joined its stored network once since the boot never opens the hotspot afterwards (a link lost while
running is retried as today, D33).

R1.5. **The name.** The hotspot's SSID is `Solite-` followed by the 6 hexadecimal digits of the
box's host name (`solite-ab12cd` → `Solite-ab12cd`), so the user matches the hotspot with the box
name. It is visible (not hidden), on channel 1 until the station picks another, and accepts **one
phone at a time** (a second is refused by the driver).

R1.6. **The address.** The hotspot's address is `172.31.255.1/24` (a block home routers rarely
use: no clash with the home's own network while both run, R4.4); its DHCP server gives the phone an
address of that block and `172.31.255.1` as its DNS server.

R1.7. **Lines.** `wifi-setup: hotspot Solite-<6 hex> open, closes in <s> s` when it opens;
`wifi-setup: a phone joined` and `wifi-setup: the phone left`; `wifi-setup: hotspot closed
(<reason>)` with the reason `joined`, `stored network joined` or `time`. No line names the home's
network or a password (spec 022's rule); the box's own SSID may be logged.

### R2: What the hotspot protects (security, D127)

R2.1. The hotspot is **open** (no WPA2 password). Why: the Dongle Max has no screen and no label of
Solite's; a per-box password would have to be read on the serial console, which needs the computer
this spec removes, and a fixed password known to all is no protection. The risk is bounded instead
by four rules:

- **time**: only inside the 10 minutes after a power-on (R1.2), the same proof of a person at the
  box as the first account's (D47 to D49); a power cut opens it only when the box has no usable
  network (R1.3) or cannot join its own (R1.4);
- **scope**: a request that comes in through the hotspot reaches only the Wi-Fi page, its files and
  three routes (R3); the home's API, `/ws`, the backup, the first account's setup and the factory
  reset are refused (403), whatever the token;
- **one phone**: one station at a time (R1.5);
- **no write before success**: the chosen settings replace `/data/wifi.json` only once the box got
  an address on that network (R4.3); a failed or abandoned join leaves the stored settings as they
  were.

R2.2. **What stays exposed, and is accepted** (written in the living spec and on the page): a person
within Wi-Fi range during those minutes can (a) read the home's Wi-Fi password the user types (it
travels unencrypted on the open hotspot), and (b) join the hotspot first (locking the user's phone
out: one station) and point the box at a network of their own; on a box **with no account yet**
they can then make its first account from that network within the same 10 minutes: a takeover of
a new box, not only a denial (D47 to D49 assumed the home's network). The way back is the USB
cable (`box.sh flash`, which erases `storage`). It needs someone within range, prepared, in the
minutes after the box is plugged in; the user's open question 1 weighs a mitigation. The page says, before the password field: "This hotspot is open: set the box up
at home, it closes by itself". Whoever wants neither keeps `sh scripts/box.sh wifi` over USB,
unchanged.

R2.3. The setup routes do not exist outside the hotspot: on the home's network and on the Mac host
without `--wifi-setup` they answer 404 `Not found`, as any unknown route behind the gate (after it:
an unauthenticated request is 401 first, as today).

### R3: What the hotspot serves (the setup reach)

A request is in the **setup reach** when it came from the hotspot: on the box, when the
connection's **peer** address is in `172.31.255.0/24` or its local address is `172.31.255.1`
(either is enough: lwIP accepts a packet for any of the box's addresses on any interface, so a
phone on the hotspot with a hand-set route could reach the box's home address; the peer rule keeps
it in the setup reach); on the Mac host, every request with `--wifi-setup`. The rule is a core
function (`portal::reach_of(local, peer)`), tested on the Mac, applied to every request and to
`/ws`.

R3.1. **Host.** Any `Host` is accepted in the setup reach (the captive DNS sends every name to the
box). The other reaches are unchanged.

R3.2. **Captive redirect.** A `GET` whose `Host` is not the box's (not `172.31.255.1`, not
`solite-<6 hex>` with or without a suffix of `NAME_SUFFIXES`) answers 302 with `Location:
http://172.31.255.1/wifi.html` (the portal's own fixed address, never taken from the request's `Host`; the Mac host's `--wifi-setup` gives the portal its listen address) and an empty body, so the phone's network check (Apple's
`captive.apple.com/hotspot-detect.html`, Android's `connectivitycheck.gstatic.com/generate_204`)
sees a portal and opens its page. A `GET /` or `GET /index.html` on the box's host answers the same 302. Any other method with a
foreign `Host` answers 403 `{"error": "Wi-Fi setup only"}`; a request with no `Host` is taken as
the box's own; `GET /favicon.ico` (and any path that is not a file or a route) answers 404.

R3.3. **Files.** `GET /wifi.html` and the files of `/assets/` are served as the interface's files
are today (gzip); `wifi.html`, like `index.html`, is `no-cache` (a phone must not keep an old page
across releases), its assets keep the year-long cache of their hashed names. Today the core serves
only `/` and `/assets/<name>` and the embedder (`crates/ui-embed`) takes only `index.html` and
`assets/`: both learn `wifi.html`. `wifi.html` is served in every reach (a harmless file: on the
home's network its routes answer 404 and the page shows its closed state). Any other path that is
neither a file nor an `/api/v1/...` route answers 404.

R3.4. **Routes** (Solite's own, under `/api/v1/system/wifi`, deviation D127):

- `GET /api/v1/system/wifi` → 200 the status:
  `{"state": "open"|"joining"|"joined"|"failed", "error": null|"wrongPassword"|"notFound"|"noAddress"|"failed",
  "name": "solite-ab12cd", "address": null|"<IPv4>", "saved": <bool>, "closesIn": <seconds>, "windowLeft": <seconds>}`.
  `saved` is true once the chosen settings are written to `/data/wifi.json` (R4.3).
  `closesIn` is the seconds until the hotspot closes: the window's end while `open`, `joining` or
  `failed`, the linger's end once `joined`. `windowLeft` is the seconds left of the 10 minutes after
  the power-on (the first account's presence), 0 after it. Seconds, because the box's clock is not
  set before it joins a network.
  `error` is the last attempt's, kept until the next join; `state` `failed` is shown only until the
  next scan or join (it is otherwise `open` with an `error`). See R4 for the states.
- `GET /api/v1/system/wifi/networks` → 200 `{"networks": [{"ssid": "<name>", "signal": 0..4,
  "secure": <bool>}], "scanning": <bool>}`, at most 20 networks (`MAX_NETWORKS`), sorted by signal (strongest first) then name (ascending, bytewise), one entry per SSID (the strongest kept), hidden networks (empty SSID) and SSIDs that
  are not valid UTF-8 left out. `signal` is 4 at -55 dBm or more, 3 to -65, 2 to -75, 1 to -85,
  else 0. A `?refresh=true` asks for a new scan, at most one per 10 s (`SCAN_MIN_INTERVAL_MS`; a
  sooner one keeps the current list, still 200); the first scan is made when the hotspot opens.
  `scanning` is true while a scan runs.
- `POST /api/v1/system/wifi` `{"ssid": "<name>", "password": "<passphrase>"}` → 202 the status
  (`state` `joining`). The body is checked with the rules of `network::wifi_settings` (SSID 1 to
  32 bytes; password empty, 8 to 63 printable ASCII characters, or 64 hexadecimal digits; no other
  field): 400 `Invalid field: ssid` or `Invalid field: password`, `Missing field: <f>`, `Unknown
  field: <f>`, `Invalid JSON`; 415 without `Content-Type: application/json`; 413 over 1 KB; 409
  `Join in progress` while joining; 409 `Already joined` once joined.
- Every other `/api/v1/...` path, any method: 403 `{"error": "Wi-Fi setup only"}`. `/ws`: closed at
  once with code 4003.

R3.5. The routes never take the home's lock and never wait on the engine: a status read is
answered while a save or a radio burst holds the home.

### R4: Joining the chosen network

R4.1. **States.** `open` (the hotspot is up, waiting for a choice), `joining` (a join is running),
`joined` (the chosen network gave an address), `failed` (the last join failed, back to `open` at
the next scan or join), and closed (no hotspot: the routes are unreachable, nothing to report).

R4.2. **The attempt.** A join stops the stored network's retries (R4.6), sets the station to the
chosen network and connects. It ends:

- **joined** at the first address (DHCP) on that network;
- **failed** after the second disconnection, or 30 s after it began (`JOIN_TIMEOUT_MS`), whichever
  comes first, with the error of the last disconnection: `wrongPassword` (ESP-IDF reasons 15, 202,
  204), `notFound` (201, 210, 211, 212), `noAddress` (associated but no address within the
  30 s), `failed` (any other).

The firmware maps the reason codes with a core function (`network::join_error`), tested on the Mac.

R4.3. **On success**: the settings are written to `/data/wifi.json` with the console's text
(`WifiSettings::to_json`), the station keeps the link (no restart), SNTP starts as today, the
lines `wifi: connected, address ...` and `serving: http://<address>/` are logged as today, then
`wifi-setup: settings saved`. The hotspot stays up 120 s more (`LINGER_MS`) so the phone reads the
address, then closes (`wifi-setup: hotspot closed (joined)`). During those 120 s the routes answer
the status; a new join is 409 `Already joined`. A write that fails (`/data` full or unmounted) logs
the error, the status says `joined` with the address and `saved` false (the box is on the network until
its next start), and the page says "Joined, but the box could not keep the settings: it will need
them again after a power cut".

R4.4. **The phone during the switch.** The ESP32 has one radio: a join makes the station search
the channels, and once joined the hotspot moves to the network's channel, so the phone may drop
off and rejoin **at every join attempt**, a wrong password included. A scan (the Refresh button)
also leaves the hotspot's channel for 1 to 2 s; the first scan is made when the hotspot opens,
before a phone is there, and the Refresh button says "Your phone may disconnect for a moment". The
page polls the status every 2 s; while the box does not answer it shows "Reconnecting to
Solite-<6 hex>..." and keeps polling for 120 s, then shows the closed state (R5.3 item 7) and keeps
polling every 10 s: a poll that succeeds again brings the page back to the state it reads. Before the join starts, the page shows the box's name, so a user whose phone never rejoins
can still find it.

R4.5. **On failure**: nothing is written; the status says `failed` (or `open`) with the error; the
page shows the form again with the network kept and the error in words; the stored network's
retries resume (fallback case).

R4.6. **The stored network during the hotspot (fallback, R1.4).** It is retried with the backoff of
today (1 s doubling to 60 s), except while a phone is joined to the hotspot or a join runs: then
its retries pause (a station's search leaves the hotspot's channel and drops the phone), and resume
when the phone leaves. If it is joined, the hotspot closes at once (`stored network joined`),
whatever the page shows.

R4.7. **The window ends.** At the end of the 10 minutes the hotspot closes (`time`), unless a join
is running: it is let finish (at most 30 s), then the hotspot closes, or lingers 120 s when it
succeeded. A box left with no network after its window runs on, as a box without Wi-Fi runs today
(the engine, the radio, the recipes); the next power-on opens a new window.

R4.8. **The portal's actions** are a fixed set of kinds (open, close, scan, join, pause and resume
the stored network, save, start the clock), each pending at most once; a newer action replaces only
one of the same kind, and `save` is never replaced nor dropped before the firmware takes it.

R4.9. **Memory.** The network list holds at most 20 entries of 32-byte names; the driver's own scan
list is read (40 records at most, the core keeps the 20 strongest) then cleared after each scan (`esp_wifi_clear_ap_list`, R8.1). The
captive DNS (R6) is one thread and one UDP socket, started with the hotspot, stopped when it closes.
Everything the hotspot adds is freed when it closes (R8).

### R5: The page (interface)

R5.1. A page of its own, `wifi.html`, built by Vite as a **second entry** of the interface (its own
small bundle; the first load of the main page is unchanged), with Sowel's tokens and classes and
the first-start screen's frame (`AuthScreen`'s card). Its first load stays under **25 KB gzip**
(checked by `npm run check:bundle`).

R5.2. Texts in French and English, picked from the browser's language (`fr*` → French, else
English); its own small dictionary (`ui/src/wifi/texts.ts`), not the app's, so the bundle stays
small. No middle dot and no em dash in what it shows.

R5.3. **What it shows, in order:**

1. A title "Connect your Solite to Wi-Fi", the box's name, "Only 2.4 GHz networks are shown", and
   the time left ("This hotspot closes in 7 min").
2. The network list (name, signal as bars, a lock when secured), a "Refresh" button with "Your phone may disconnect for a moment" (disabled
   while a scan runs), and "Other network" to type a name (a hidden network).
3. Once a network is picked: its name, a password field with show/hide (hidden for an open network,
   which shows "Open network, no password"), the warning of R2.2, and "Connect".
4. While joining: "Connecting to <name>..." with a spinner; the form is disabled.
5. Joined: "Connected. Your Solite is at http://<address>/ (name solite-ab12cd)", a button "Open
   Solite" (a link to `http://<address>/`), and "Rejoin your home Wi-Fi on this phone, then open the
   link. Create your account within <n> min of plugging the box in" (the minutes left in the
   window, `windowLeft`); when the presence window is over by then, "If the box
   asks to unplug it, do so and open the link again".
6. Failed: the form again with "Wrong password", "Network not found: is it in range and on 2.4
   GHz?", "No address from the network" or "Could not connect".
7. Closed (the box answers no more for 120 s, or `closesIn` reached 0): "The hotspot is closed.
   If you chose a network, the box has probably joined it: look for solite-ab12cd in your router's
   list of devices, or try http://solite-ab12cd.lan/. Otherwise unplug the box and plug it back
   in".

R5.4. The page polls `GET /api/v1/system/wifi` every 2 s and the network list on load and on
"Refresh"; an error of a poll is never shown as a failure of the join.

### R6: The captive DNS

R6.1. While the hotspot is open, a DNS server on UDP port 53 of `172.31.255.1` answers every `A`
query (class IN) with `172.31.255.1`, TTL 0; an `AAAA` query gets an answer with no record
(NOERROR), so the phone uses IPv4; any other type gets NOERROR with no record; a query that is not
a standard query (QR set, opcode other than 0, more than one question, a name over 255 bytes, a
packet over 512 bytes or cut short) gets no answer. The answer is built by a core function
(`portal::dns::answer`), tested on the Mac.

R6.2. One thread (`wifi-dns`, 4 KB stack in PSRAM: it never touches the flash, D59), one socket,
stopped with the hotspot. The lwIP socket table grows from 16 to 18: one for it, and the spare kept.
When the socket cannot be made, the hotspot works without it: `wifi-setup: no captive DNS
(<error>), the page is at http://172.31.255.1/`, and the phone's sign-in page does not open by
itself.

### R7: The Mac host (`--wifi-setup`)

R7.1. `cargo run -p solite-host -- --sim <scenario> --serve --wifi-setup` serves every request in
the setup reach with a simulated Wi-Fi (`portal::sim::SimulatedWifi`): the hotspot "opens" at the
start, as a power-on with no settings, for 10 minutes (sped up by `--speed`); the network list is
fixed and synthetic (`Home-Test` -50 dBm secured, `Neighbour` -72 dBm secured, `Cafe-Open` -80
dBm open, `Far-Away` -88 dBm secured); `Home-Test` joins with the password `solite-test` (a
`127.0.0.1` address is reported, as the Mac has one), any other password fails with
`wrongPassword` after 3 s, `Far-Away` with `notFound`, a typed name not in the list with
`notFound`; `Cafe-Open` joins with no password. Nothing is written to the data folder's Wi-Fi file
(the Mac has none). Without `--serve` the flag is refused (`--wifi-setup needs --serve`).

R7.2. `--wifi-setup` replaces the loopback reach for that run: the home's routes answer 403 `Wi-Fi
setup only`, as on the box's hotspot.

### R8: Memory and image size

All figures here are **estimates (E)** until the box measures them; the box check is the gate.

R8.1. **Internal RAM, what the hotspot adds while it is open.**

- ESP-IDF's softAP (the AP's interface, its DHCP server, the AP's management state and one
  station's): **about 8 to 12 KB** (E: ESP-IDF's guide gives no softAP figure; this is the size of
  the softAP's control blocks and one station's state read from ESP-IDF v5.5's `esp_netif`,
  `dhcpserver` and the Wi-Fi library's allocations at `esp_wifi_set_mode(WIFI_MODE_APSTA)`, which
  the box check replaces with the `heap:` difference). The buffers of Wi-Fi and lwIP are in PSRAM
  when they can be (`CONFIG_SPIRAM_TRY_ALLOCATE_WIFI_LWIP`), as for the station.
- The DNS socket and its buffers: about 1 KB; its thread's stack is in PSRAM.
- **The driver's scan list**: the driver keeps every access point it hears until its records are
  read, about 100 bytes each, so reading 20 does not bound it; the firmware reads the records then
  frees the list (`esp_wifi_clear_ap_list`) after each scan, and scans only the 13 channels of
  2.4 GHz with hidden networks off: about 3 KB at 30 networks, **10 KB at 100** (a dense block of
  flats), for the second the scan's end lasts.

**Lowest estimated, the derivation.** The box read 102 KB free with Wi-Fi up and one script at
rest (spec 041, `memory-network`), and 74 KB at the lowest after a login, the main page's load and
four orders: that load cost 28 KB. With the hotspot open: 102 - 13 (softAP and DNS, the upper
figures) = **89 KB at rest**; a scan in a dense area takes up to 10 KB for a moment (79 KB); the
Wi-Fi page's load is lighter than the main page's (no login hash, 3 files instead of about 12, no
`/ws`, no list of the home): **at most half of the 28 KB**, so about **65 KB at the lowest** if a
scan of 100 networks and the page's load meet. That is at the floor; the page fetches the list
after its own files, so the two do not meet in the usual order, and the expected lowest is about
**75 KB**. The box check reads the `heap:` line's internal minimum with the hotspot open, a phone
on the page and a Refresh (gate: at least 64 KB), and `memory-network:` after it closed (within
4 KB of a boot without the hotspot). If the gate fails, the first lever is to make the scan only
when the hotspot opens (no Refresh).

R8.2. **The worst moment: the linger.** During the 120 s after a join, and in the fallback case,
the hotspot and the station are both up, and the station may serve the home's network (12
connections at most, as today). The estimate is the station's 74 KB lowest less the hotspot's 13
KB: **about 61 KB, under the floor** if a computer loads the main page then. The linger is short
and nobody on the home's network knows the box's address before it; the box check loads the main
page during the linger on purpose and reads the minimum. If it is under 64 KB, the linger refuses
the home's network's connections (the station serves only once the hotspot is closed): a change
made at the box check, written in the result.

R8.3. **PSRAM.** The portal's state (the list of 20 networks, about 1 KB), the DNS thread's 4 KB
stack: about 5 KB, inside the worst case's margin (not a `MAX_*` of the engine: the portal is not
the home; `portal::MAX_NETWORKS` is listed in the worst case test's header with "not held by the
engine").

R8.4. **Image size (E).** Most of the softAP's code is already in the Wi-Fi library the station
links (the library is one object per area, not per mode); what is new: the DHCP server (lwIP's
`dhcpserver`, about 5 KB), the portal, its routes and the DNS answer in Rust (about 10 to 15 KB),
the page's files embedded (about 8 to 10 KB gzip). **About 25 to 35 KB**, under 1 % of the 4 MB
slot. Spec 095 (in progress) shrinks the image; the build's `radio: <KB> KB, <n> % of the slot` line
gives the figure, written in this spec's result.

R8.5. **The interface.** The main page's first load is unchanged (the 170 KB gzip budget's line
measures it; `check-bundle-budget.mjs` gets a second line for `wifi.html`, under 25 KB gzip). The
embedded interface gains `wifi.html` and its 2 or 3 assets (the shared CSS may be one of them),
against `MAX_UI_FILES` of 32 (step 1 counts today's files).

## Living spec delta

### docs/living-spec/README.md, "Starts and shows its name" (the radio image's paragraph)

- Changed: "After the `network:` line the radio image reads `/data/wifi.json`, starts the Wi-Fi
  station (or logs why not) and SNTP" → "... reads `/data/wifi.json`, starts the Wi-Fi station
  (or logs why not) and SNTP; at a power-on boot with no usable settings, or when its network is
  not joined within 2 minutes, it opens its setup hotspot (see "Joins Wi-Fi from a phone")". New
  lines: `wifi-setup: ...`.

### docs/living-spec/README.md, "Chooses its network"

- Changed: "The radio image starts the Wi-Fi link when the choice is Wi-Fi and `/data/wifi.json`
  is valid" → "The radio image starts the Wi-Fi link when the choice is Wi-Fi; with valid settings
  it joins that network, and at a power-on boot without them, or without joining them within 2
  minutes, it opens its setup hotspot (see "Joins Wi-Fi from a phone")".

### docs/living-spec/README.md, new section "Joins Wi-Fi from a phone" (after "Chooses its network")

- New: R1 to R7 in business words: when the hotspot `Solite-<6 hex>` opens (a power-on, no
  settings or the network not joined in 2 minutes, 10 minutes at most) and closes (joined, the
  stored network back, the time); one phone; the page `http://172.31.255.1/wifi.html` (opened by
  the phone's sign-in page); the list, the password, the join and its errors; the address shown
  and the 2 minutes it stays; no restart, so the first account can be made in the same 10 minutes;
  the three routes and their JSON; the 403 on every other route; the captive DNS; what is accepted
  (an open hotspot: the password typed travels unencrypted, someone nearby could join first; `box.sh
  wifi` over USB for those who want neither, D127); the Mac's `--wifi-setup` and its simulated
  networks.

### docs/living-spec/README.md, "Serves Sowel's API from the box"

- New: "A request that comes in through the setup hotspot is served by the hotspot's rules
  (see "Joins Wi-Fi from a phone"): any `Host`, the Wi-Fi page and its three routes only."

### docs/living-spec/README.md, "Protects the home with a password"

- New, in "The confirmation at the box": "The setup hotspot does not restart the box when it joins
  a network: the 10 minutes after the power-on still run, so the first account can be made from
  the home's network right after. The hotspot itself never serves `/auth/setup` (403 `Wi-Fi setup
  only`)."

### docs/living-spec/README.md, "Shows the home in the browser"

- New: "A second page, `wifi.html`, is the setup hotspot's (its own bundle, under 25 KB gzip, French
  or English by the browser's language)."

### docs/living-spec/README.md, "Stays within a memory budget"

- New: the hotspot's row (9 to 13 KB of internal RAM while open, up to 10 KB more for a moment at a
  scan, all returned when it closes; the lowest estimated 65 to 75 KB, about 61 KB during the linger
  if the home's page loads then; E until
  the box measures it).

### docs/living-spec/README.md, "Flashes the box and brings it back"

- Changed: `wifi [--forget]` stays; one sentence added: "a box can also be given its network from a
  phone, through its setup hotspot, within 10 minutes of a power-on".

### No longer true

Searched: "wifi.json", "wifi-set", "box.sh wifi", "no link started", "Wi-Fi settings",
"LWIP_MAX_SOCKETS", "DNS", "raw API", "only the console", "over USB", "Ethernet" in
`docs/living-spec/README.md`, `docs/architecture.md`, `docs/release.md`, `docs/hardware.md`,
`docs/commands.md`, `README.md`, `CLAUDE.md`, `firmware/sdkconfig.radio.defaults`,
`.claude/skills/`.

- `docs/release.md:239`: "5. The box starts. Give it its Wi-Fi settings with `sh scripts/box.sh
  wifi`" → "5. The box starts. Give it its Wi-Fi network from a phone (join the hotspot
  `Solite-<6 hex>` within 10 minutes of plugging it in), or with `sh scripts/box.sh wifi`".
- `firmware/sdkconfig.radio.defaults`, the comment on `CONFIG_LWIP_MAX_SOCKETS`: "15, one spare
  ... DHCP, DNS and SNTP use lwIP's raw API, no socket" → "16, one spare, plus the setup
  hotspot's DNS server (one UDP socket): 17. DHCP, the DNS client and SNTP use lwIP's raw API".
- `docs/architecture.md:122` (`wifi.json` "the Wi-Fi name and password"): true; add "written by
  the console or the setup hotspot".
- `docs/architecture.md`, the core's row: add `portal/` (the setup hotspot's rules, routes and DNS
  answer).
- `docs/commands.md`: the host's `--wifi-setup` flag.
- `docs/sowel-subset.md`: three deviation rows (R3.4, D127).
- `docs/living-spec/README.md` "Chooses its network" and "Starts and shows its name": above.
- `README.md:64`: true (lists `box.sh wifi`); nothing to change.
- `docs/living-spec/README.md` ~2749 to 2755 (the box session's boot check, "A box with no Wi-Fi
  settings passes"): still true, and every `box.sh` command that opens the serial port resets the
  box as a power-on, so a box with no settings now opens a hotspot at each one and logs
  `wifi-setup:` lines; the sentence gains "(it opens its setup hotspot, whose `wifi-setup:` lines
  are not failures)", and step 8 checks that `scripts/box-session.sh` reads none of them as one.
- `docs/living-spec/README.md`, "Serves Sowel's API from the box": the `Host` rule's sentence ("The
  `Host` rule accepts private IPv4 addresses, the box's name...") gains "except through the setup
  hotspot, which accepts any (see "Joins Wi-Fi from a phone")"; "Shows the home in the browser"
  and the interface's files sentence (`/` and `/assets/`) gains `/wifi.html` (searched: "assets/",
  "Forbidden host", "index.html").

## Acceptance criteria

- [ ] On the Mac, `--sim scenarios/garage.json --serve --wifi-setup`: `http://127.0.0.1:8080/`
      redirects to `/wifi.html`; the page lists the four simulated networks, strongest first;
      `Home-Test` with a wrong password shows "Wrong password" and the form again; with
      `solite-test` shows "Connected" and the address; `GET /api/v1/zones` answers 403 `Wi-Fi
      setup only`.
- [ ] The core's tests prove every rule of R1, R3, R4, R6 (the plan's table).
- [ ] The page's tests prove R5's seven states, the two languages and the polling rules.
- [ ] `npm run check:bundle`: the main page's first load unchanged (within 0.2 KB), `wifi.html`
      under 25 KB gzip.
- [ ] Without `--wifi-setup` the three routes answer 404 behind the gate (the Mac), and on the
      box's home network the same (the box check).
- [ ] The radio image builds; its size line is written in the result.
- [ ] **On the box, the user present, the USB cable at hand** (not in the autonomous run): after
      `wifi --forget` and an unplug and plug, the hotspot `Solite-<6 hex>` shows on a phone; the
      phone's sign-in page opens the page; a wrong password gives "Wrong password"; the right one
      gives the address, the box is reached at that address from the home's network, the first
      account can be made, and the hotspot is gone 2 minutes later; the `heap:` internal minimum
      with the hotspot open, and after the linger with the home's page loaded meanwhile, is at least
      64 KB; a Refresh with the phone on the page; after a restart (software) nothing opens; with the
      router off and an unplug and plug, the hotspot opens after about 2 minutes and closes when
      the router is back.

## Edge cases

- **No settings, not a power-on** (after `wifi --forget`, which restarts by software, or a crash):
  no hotspot, the line of R1.2. Test: the decision table.
- **Wrong password**: `failed`, `wrongPassword`, nothing written, the form again. Test.
- **Network out of range, or 5 GHz only, or a name typed wrong**: `notFound`. Test.
- **Associated but no address** (DHCP off on the router): `noAddress` after 30 s. Test.
- **A flaky first handshake**: one disconnection does not end the attempt; the second does. Test.
- **The phone loses the hotspot during the switch**: the page keeps polling 120 s, shows the name and
  the router hint. Test (UI, a failing fetch).
- **The window ends during a join**: the join finishes (30 s at most), then the hotspot closes or
  lingers. Test.
- **The window ends with nobody there**: closed (`time`), the box runs on without a network. Test.
- **Router down after a power cut** (stored settings): the hotspot opens at 2 minutes, closes when
  the stored network comes back, and never opens again until the next power-on; an open hotspot
  forever is impossible (10 minutes at most per power-on). Test.
- **The stored network joins while a phone is on the page**: the hotspot closes at once, the page
  shows "closed" with the name (the box is on its old network). Test (portal); UI (closed state).
- **A second phone**: refused by the driver (one station). Not tested on the Mac (the driver's).
- **Two joins at once / a join after success**: 409. Test.
- **A body with an unknown field, a 9th character of a 64-hex password, a 33-byte SSID**: 400.
  Test (the existing `wifi_settings` rules, reused).
- **Scan refresh spam**: one scan per 10 s, the list kept. Test.
- **A dense area**: more than 20 networks, duplicates (mesh nodes): 20 kept, one per name, hidden
  and non-UTF-8 names dropped. Test.
- **The home's network is in 172.31.255.0/24**: the box gets an address in the hotspot's block; the
  settings are saved first, then the hotspot closes at once instead of lingering (the two blocks
  clash for a moment and the status may not be readable); the page shows the closed state with the
  name. Once the hotspot is closed the station works normally on that block. Test (portal: an
  address in the hotspot's block gives `save` then `close`, no linger).
- **The settings file cannot be written** after a join: `joined` all the same, the page's line of
  R4.3. Test (portal with a failing save).
- **Factory reset** (`POST /system/factory-reset`): unchanged, it keeps `wifi.json` (living spec),
  so it opens no hotspot. `wifi --forget` then a power-on is the way to a fresh network. Test:
  the existing factory-reset test still passes; the decision table with settings present.
- **Safe mode**: the hotspot works as in normal mode (it is the network's, not the engine's): the
  way back stays open. Test (decision does not read the mode).
- **Choice `ethernet`**: no hotspot. Test.
- **A captive probe of another host** (`captive.apple.com`): 302 to the page. Test.
- **`/ws` through the hotspot**: closed with 4003. Test (the Mac's `ws.rs` under the setup reach).
- **A malformed DNS query**: no answer, the thread goes on. Test.

## Sowel contract

Sowel has no Wi-Fi setup: Sowel runs on a server that already has a network. The three routes
`GET /api/v1/system/wifi`, `GET /api/v1/system/wifi/networks` and `POST /api/v1/system/wifi` are
Solite's own (deviation D127), listed in `docs/sowel-subset.md` and served only in the setup reach;
the contract check (`crates/core/tests/sowel_contract.rs`) reads them from `portal::ROUTES` beside
`api::ROUTES`. Their JSON follows Sowel's conventions (camelCase, `{"error": "..."}` errors). No
type, field or event of Sowel's `src/shared/types.ts` is changed or added.

## Decided in autonomy

The run is autonomous (the user asleep, 2026-12-02); each choice below is the spec's, to be
confirmed at the summary.

- **An open hotspot, bounded by time, scope and one phone (D127)**, not a WPA2 password. Why: the
  box has no screen or label of Solite's to show a per-box password; reading it on the serial
  console needs the computer the item removes, and a lost one sends the user back to USB; a fixed,
  published password protects nothing (anyone who captures the phone's handshake decrypts). The
  first account already trusts the same proof, a power-on within 10 minutes (D47 to D49). What
  stays exposed is written (R2.2). Alternative kept for the user: a random WPA2 password made at
  the first boot, printed on the console and by `box.sh flash`, and shown in Settings (open
  question 1).
- **A captive portal: yes.** The DNS answers every name with the box and foreign hosts get a 302:
  the phone opens the page by itself on joining, nobody types an address. Cost: one thread, one
  socket, about 1 KB of internal RAM and a small core function. Without it, phones flag a network
  with no Internet and some route the page's requests over mobile data.
- **The hotspot's address `172.31.255.1/24`**, not ESP-IDF's default `192.168.4.1`: a home on
  `192.168.4.0/24` exists (some routers' guest or main ranges), and both blocks would be up during
  the linger. `172.31.255.0/24` is in the private block the `Host` rule already accepts and is
  rarely used by home routers.
- **The SSID uses the host name's 6 digits** (`Solite-ab12cd`), not 4 as the roadmap's
  `Solite-XXXX` sketch: the user matches it with `solite-ab12cd` on the page and in the router.
- **No restart after the join**: the station keeps the link. A software restart would end the
  presence window (D48) and the user could not make the first account without unplugging the box.
  The console's `wifi-set` keeps its restart (unchanged).
- **Fallback after 120 s** of not joining the stored network after a power-on: a router restarted
  by the same power cut takes 1 to 3 minutes; opening early costs nothing (it closes as soon as the
  stored network joins) while opening late eats the 10-minute window.
- **The stored network's retries pause while a phone is on the hotspot**: a station's search leaves
  the hotspot's channel and drops the phone (a known ESP32 behaviour with one radio).
- **The setup routes exist only through the hotspot** (404 elsewhere): no new surface on the home's
  network. Changing the Wi-Fi from Settings is out of scope (inbox).
- **A second Vite entry for the page**, not a route of the main app: the phone (and the iOS sign-in
  sheet) loads about 20 KB instead of the app's 145 KB, and the main page's budget is untouched.
- **Ethernet is split out** to its own roadmap row (E3e): the IP101's power pin level and the
  strapping clock pin make it a hardware piece with its own box check; nothing here depends on it.
  The roadmap row "Wi-Fi with no computer" loses its Ethernet half (an edit of `docs/roadmap.html`
  on `main`, D101, by the session, not this branch).
- **Factory reset unchanged** (it keeps the Wi-Fi settings, as today): a reset that cut the box
  off its network would need the hotspot, which a software restart does not open.
- **The safe mode keeps the hotspot**: the network is the way back to a broken engine.
- **The join's errors** use four words (`wrongPassword`, `notFound`, `noAddress`, `failed`) from
  ESP-IDF's reason codes, with two disconnections or 30 s per attempt: a single handshake timeout
  happens on a weak link without a wrong password.
- **The setup reach is decided by the peer address too** (the review of 2026-12-02): a phone on the
  hotspot with a hand-set route could otherwise reach the box's home address and be served as the
  home's network. A request from 172.31.255.0/24 is always the setup reach.
- **The takeover of a box with no account is written down and accepted for now** (R2.2), pending
  the user's answer (open question 1): the mitigations weighed are a WPA2 password made at the
  first boot, or refusing the first account on a network joined through the hotspot until the next
  power-on (which costs every user one more unplug).
- **The lwIP socket table goes to 18**, not 17: the DNS takes one and the spare stays.
- **The linger stays** (120 s), now that the peer rule closes the bypass the review found; its
  memory is the worst moment (R8.2) and the box check measures it.
- **Decision number D127** (D121 to D126 are taken by specs 095 to 100, built in parallel).

## How the user will check it

1. **On the Mac** (any time, no hardware): `cargo run -p solite-host -- --sim scenarios/garage.json
   --serve --wifi-setup`, then open `http://127.0.0.1:8080/` in a browser (or a phone's browser in
   the Mac's responsive mode): the page, the four synthetic networks, a wrong password, the right
   one (`solite-test`), the address shown, the countdown; `curl http://127.0.0.1:8080/api/v1/zones`
   answers 403 `Wi-Fi setup only`; `curl -i -H 'Host: captive.apple.com'
   http://127.0.0.1:8080/hotspot-detect.html` answers 302 to the page.
2. **On the box, with the user present and the USB cable at hand** (D54, the roadmap's note; never
   in an autonomous run, the flash needs the user's yes): flash the radio image with
   `--keep-storage`, `sh scripts/box.sh wifi --forget`, unplug and plug the box, then on a phone:
   join `Solite-<6 hex>`, the sign-in page opens, pick the home network, a wrong password first,
   then the right one; note the address, rejoin the home Wi-Fi, open it, make the account (if the
   box has none) or log in; check that the hotspot is gone 2 minutes later; read
   `sh scripts/box.sh log` for the `wifi-setup:` lines and the `heap:` minimum. Then the router's
   case: switch the router off, unplug and plug the box, the hotspot appears after about 2 minutes;
   switch the router on, the hotspot disappears. During the 120 s linger, open the home's page from
   a computer on the home's network and read the `heap:` minimum after it (the hotspot and the
   station both busy: the worst moment). The result (date, phone model, what was seen, the
   memory figures, the image size) is written in this spec.
