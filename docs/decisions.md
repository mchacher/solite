# Decisions

Every choice that shapes the project, with its reasons, so whoever comes next understands it.
Newest last. A decision is never edited: a new one replaces it and says so.

## D1: Stack

- **Date**: 2026-11-20
- **Choice**:
  - **Core and host program**: Rust stable (pinned in `rust-toolchain.toml`), a Cargo workspace
    (`crates/core`, `crates/host`). Checks: `cargo fmt`, `cargo clippy -D warnings`, `cargo test`;
    the compiler is the type check.
  - **ESP32 firmware**: Rust with its standard library (`std`) on ESP-IDF, through `esp-idf-svc`;
    the Xtensa toolchain installed by `espup` (`firmware/rust-toolchain.toml`, channel `esp`);
    ESP-IDF pinned in `firmware/.cargo/config.toml` (v5.5.5 at setup). A Cargo project of its own
    in `firmware/`, outside the Mac workspace, using the same `crates/core`.
  - **Interface**: Preact (with `preact/compat`, so React components of Sowel work unchanged),
    TypeScript strict, Vite, Tailwind 4. Checks: Prettier, ESLint (typescript-eslint and Sowel's
    design rules), `tsc`, Vitest, a first-load size budget.
  - **One command**: `sh scripts/validate.sh` (all), `--fast` for the pre-commit hook.
  - **Tests**: Rust integration tests in `crates/<crate>/tests/`, unit tests in-module; UI tests
    beside the components.
- **Target architecture** (from the framing note, `inputs/note-de-cadrage-mini-sowel.md`):

  ```
  ┌──────────────────────────── ESP32 (Rust) ────────────────────────────┐
  │  Sowel core (no hardware dependency): devices, equipments, zones,    │
  │  modes, WebAssembly recipes, recipe proposals                        │
  │      │              │               │                │               │
  │  Radio adapter  Storage adapter  HTTP / WS adapter  OTA adapter      │
  └──────┼──────────────────────────────┼────────────────────────────────┘
         │ UART (EZSP)                  │ Ethernet PoE / Wi-Fi
  ┌──────┴───────────┐          ┌───────┴────────────────────────────┐
  │ EFR32MG24        │          │ Mini PWA, sowel-plugin-mini,       │
  │ EmberZNet (NCP)  │          │ signed updates                     │
  └──────┬───────────┘          └────────────────────────────────────┘
         │ Zigbee: sensors, lights, plugs, shutters
  ```

  The core reaches the hardware only through the four adapters. On the Mac, `crates/host` gives
  it a simulated radio (replayed scenarios) or the real radio over TCP (the Dongle Max's original
  firmware) or USB (an EFR32 dongle); on the box, `firmware/` gives it the real ones. The
  interface is built into the firmware and served by the box. Recipes run in `wasmi`; device
  definitions come from an export of Zigbee2MQTT's converters (a Node tool in `tools/`, run in CI).
- **Why**: ESP-IDF already provides what the true north needs to run a month without
  intervention: OTA on two partitions with automatic rollback, the Dongle Max's Ethernet, Wi-Fi,
  an HTTP and WebSocket server, flash storage. With `std`, Rust is written the same way on the Mac
  and on the ESP32, which matters for a user new to Rust, and keeps about 90 % of the work on the
  Mac. The interface stays in TypeScript, which the user knows, and can reuse Sowel's components.
- **Alternative considered**: Rust `no_std` with `esp-hal` and Embassy, the path Espressif now
  backs: pure Rust, smaller binaries, finer memory control; but OTA with rollback and the HTTP
  server must be assembled, Ethernet on the classic ESP32 is marked "unstable" in `esp-hal` 1.2,
  and `no_std` is harder for a Rust beginner. The cost of the choice: `esp-idf-svc` is maintained
  by the esp-rs community with little paid time from Espressif, and the first build downloads
  ESP-IDF (a few GB). Because the core has no ESP-IDF dependency, moving to `esp-hal` would change
  `firmware/` only.

## D2: Git and hosting

- **Date**: 2026-11-20
- **Choice**: local git, branch `main`; remote: none yet, `/add-remote` connects one later (GitHub,
  beside `mchacher/sowel`, with GitHub Actions running `sh scripts/validate.sh`).
- **Why**: the project starts on one computer; the remote and its CI come when the user wants to
  publish. Commits use the same identity as Sowel, set for this repository only.

## D3: Sowel contract (equipment types: replaced by D43)

- **Date**: 2026-11-20
- **Choice**: everything mini-Sowel exposes takes the names, types and JSON of Sowel's API; the
  reference is Sowel's `src/shared/types.ts`, which wins over Sowel's docs where they disagree
  (for example `zone.data.changed` carries `{zoneId, aggregatedData}`, as in `types.ts`, not
  `{zoneId, key, value}` as in `api-reference.md`). Equipment types are limited to light, shutter,
  sensor, switch (a plug is a `switch`), thermostat and button. mini-Sowel is a repository separate
  from Sowel; what it needs on the Sowel side is an ordinary Sowel issue.
- **Why**: the same contract is what lets `sowel-plugin-mini` show the box's equipments in Sowel,
  and lets Sowel's recipes and components be ported without translation.

## D4: Design system

- **Date**: 2026-11-20
- **Choice**: Sowel's design system (tokens, Tailwind theme, design rules, components), copied
  from the Sowel repository and adapted to the box: system fonts instead of Inter and JetBrains
  Mono, Preact instead of React, Lucide icons imported by name only, a first-load budget of
  170 KB gzip. The starter kit's design system is not used. Details: `docs/design-system.md`.
- **Why**: mini-Sowel is part of the Sowel family and becomes part of Sowel's interface when
  linked; the kit's look is unrelated. The box serves its pages from flash: the budget and the
  fonts follow from the framing note (100 to 170 KB gzip, system fonts).

## D5: Trajectory and hardware

- **Date**: 2026-11-20
- **Choice**: a personal open-source project with the door to a product left open. The hardware
  is the Sonoff Dongle Max (ESP32-D0WDR2-V3, EFR32MG24, 16 MB flash, 2 MB PSRAM, Ethernet PoE,
  Wi-Fi, USB); only its firmware is replaced. The product track (ESP32-S3 board, secure boot,
  backup keys, OEM, CRA) is out of the current trajectory.
- **Why**: the framing note left "personal or product from the start" open; the user chose
  personal first. The classic ESP32 holds a single key digest (no backup keys): accepted for a
  personal project, a known limit for a product.

## D6: Development hardware stays on its original firmware

- **Date**: 2026-11-20
- **Choice**: the firmware is built for the ESP32 from the start, but the Dongle Max is not
  flashed until the user decides it; its original firmware exposes the radio over TCP, which the
  host program uses for development.
- **Why**: flashing the dongle removes the TCP radio the first development steps rely on.

## D7: License

- **Date**: 2026-11-20
- **Choice**: none chosen at setup; the Cargo manifests carry no `license` field. The choice is in
  the roadmap inbox (Sowel is AGPL-3.0).
- **Why**: the license is the author's decision, and it weighs on the product door left open in
  D5.

## D8: License (replaces D7)

- **Date**: 2026-11-20
- **Choice**: GNU Affero General Public License v3.0 only (`AGPL-3.0-only`), the same as Sowel:
  `LICENSE` at the root, `license` in every Cargo manifest and in `ui/package.json`.
- **Why**: mini-Sowel is part of the Sowel family and reuses Sowel's code (design system,
  components, recipes); one license keeps that reuse simple. As the author holds the copyright,
  the product door of D5 stays open (a separate license can be granted for a product).

## D9: Remote and CI (replaces the remote part of D2)

- **Date**: 2026-11-20
- **Choice**: remote `origin` on GitHub, `https://github.com/mchacher/solite.git` (renamed from mini-sowel on 2026-11-21), beside
  Sowel. CI: GitHub Actions, `.github/workflows/ci.yml`, runs `sh scripts/validate.sh` (cut on 2026-11-21 into three parallel jobs, `--only rust`,
  `--only ui`, `--only firmware`, so the slowest sets the time) on every
  pull request and on every push to `main` (without the slow checks, which run every night: D34), with the Rust version of `rust-toolchain.toml`, Node
  24, and the ESP32 toolchain (espup v0.19.0, ldproxy); ESP-IDF's download is cached. Pull
  requests are made with `gh pr create`; merges stay squash merges after the user's yes.
- **Why**: a backup and a public home for the open-source project (D5), and a CI that checks
  every change, the firmware build included, on a machine other than the author's.

## D10: Node tools in `tools/`

- **Date**: 2026-11-20
- **Choice**: the Node tools of D1 live in `tools/<name>/`, each with its own `package.json` and
  lock file, outside the interface; TypeScript run directly by Node 24 (type stripping, no build
  step), checked by `tsc` and `node:test`, formatted by Prettier with the interface's settings,
  and part of `sh scripts/validate.sh` and of the CI. A library a tool measures or exports is
  pinned to an exact version. The first one is `tools/z2m-coverage` (spec 002).
- **Why**: a tool's dependencies (Zigbee2MQTT's library, about 5 000 definitions) must not weigh
  on the interface's packages or budget; Node runs TypeScript the user already knows without a
  build step; pinning makes a measure repeatable.

## D11: Unsafe code in the firmware's adapters only

- **Date**: 2026-11-20
- **Choice**: the core and the host forbid `unsafe` code. The firmware denies it
  (`unsafe_code = "deny"` in `firmware/Cargo.toml`, instead of `forbid`), and allows it only on
  the small functions that call ESP-IDF's C functions with no safe wrapper in `esp-idf-svc` (the
  first: reading the heap sizes, spec 003), each with a `SAFETY` comment saying why the call is
  sound. The firmware targets ESP32 chips of revision 3 and later (`CONFIG_ESP32_REV_MIN_3`).
- **Why**: Rust cannot check C code, so every call into ESP-IDF's C API is `unsafe`; `forbid`
  cannot be lifted even on one function. Keeping such calls few, small and commented keeps the
  rest of the firmware checked by the compiler. Below revision 3 the PSRAM needs a workaround the
  C compiler applies and Rust code would not get; the Dongle Max's ESP32-D0WDR2-V3 is revision 3.

## D12: Small crates in the host when std cannot do it

- **Date**: 2026-11-21
- **Choice**: the host may use a small, widely used crate when the standard library cannot do
  the job portably; the first is `ctrlc` (spec 005), so that Ctrl-C during pairing closes the
  radio's joining. Randomness is read from the system (`/dev/urandom`) without a crate. The core
  stays free of operating-system crates; it uses `log` only.
- **Why**: leaving joining open on the radio after the user stopped the host would let a device
  join a network nobody watches; std has no signal handling. Each crate added is named in a
  spec and its review.

## D13: The device API on the Mac, and its divergences from Sowel

- **Date**: 2026-11-21
- **Choice**: the host serves Sowel's device routes (spec 008) on 127.0.0.1 only, without
  authentication, with a `Host` header check; Sowel's bearer token comes with the box's
  commissioning password (milestone E). The routing and the JSON live in the core, so the box
  reuses them; the host uses the `tiny_http` crate (the user's choice; it widens D12, which
  allowed a crate only where std cannot do the job). The core gains `serde` and `serde_json`
  (CLAUDE.md names them for JSON). Divergences from Sowel, kept on purpose: devices in pairing
  order (Sowel: by name), data in a fixed order (Sowel: by key), dates with `T` and milliseconds
  (Sowel's SQLite: a space, no milliseconds), data ids random (Sowel: derived), a stricter `PUT`,
  405 and 413 with `{"error"}` bodies, `zoneId` `null` until zones exist, no `rawExpose`. Values
  are written to disk every 10 minutes and on stop, definitions at once (the user's choice).
- **Why**: the Mac is a development host, reached from the same machine; a token without a
  commissioning flow would be a fake guard. The box's flash must last: writing every measure
  would wear it out within months. The divergences do not change what a Sowel client reads (the
  same fields, types and values).

## D14: Zones and equipments, and their divergences from Sowel (replaces D13's "zoneId null"; types and optional fields: replaced by D43)

- **Date**: 2026-11-21
- **Choice**: zones, equipments, bindings and the zone aggregation follow Sowel's types, routes,
  messages and rules, read from Sowel's code (spec 010). Devices now take a zone, so D13's "`zoneId`
  `null` until zones exist" no longer holds. Divergences kept on purpose: only the six equipment
  kinds of D3; no computed data, timed actions, energy flags, zone orders or reorder; bounds (32
  zones, 64 equipments, 16 bindings) and lengths (names 64 characters, Sowel 100); `PUT /devices`
  checks the zone (404) and deleting a zone returns its devices to no zone (Sowel does neither);
  `POST /equipments` always returns the details; validation errors as `{"error"}` texts; unknown
  fields refused on zone and binding routes, ignored on equipment routes (Sowel's clients send
  extra flags).
- **Why**: the box has bounded memory, and a Sowel client must read the same fields, values and
  rules; the stricter checks only refuse what would leave dangling references.

## D15: Long lists and files streamed in chunks

- **Date**: 2026-11-21
- **Choice**: the long API lists (`GET /devices`, `GET /equipments`) and the store's files are
  produced by a cursor in the core, a few items at a time (at most 4), each chunk under the lock
  and written out with the lock released (HTTP chunked transfer on the host; the box's HTTP server
  sends chunks the same way). The memory ceiling stays 200 KB for a realistic home (50 devices,
  10 zones, 50 equipments), model and largest response in flight included; measured 269 KB with
  whole responses, 150 KB with chunks, 124 KB once the model stopped storing what it can derive
  (parent ids, constant fields, shared aliases): the model itself went from 132 KB to 103 KB;
  128 KB with chunks of 4 items and the aggregation's index, so four slow clients holding a chunk
  each add about 48 KB.
- **Why**: building a whole response held the model plus a 143 KB string, and up to four requests
  run at once, so the peak grew with the home and with the clients; on the box's 2 MB of PSRAM,
  shared with WebSocket clients, recipes, TLS and OTA, that growth would end in a restart, against
  the true north (a month without intervention). Discussed with the user, who chose it.

## D16: Orders, and their divergences from Sowel

- **Date**: 2026-11-21
- **Choice**: equipment orders follow Sowel's route, messages and value rules (spec 011), and go
  through a queue the radio loop serves, so HTTP never touches the radio. Divergences kept on
  purpose: no order outcome events yet; a value Sowel would pass to its integration unchecked is
  refused here (400); every order is answered within 12 s and dropped, never sent late, once its
  deadline passed; a retry only for a missing answer or a busy radio; brightness 255 counts as
  254; after an order the state is read back from the device instead of being set from the order
  (Zigbee2MQTT sets it optimistically). At most 2 orders at once (one being sent, one waiting), so reads keep being served.
- **Why**: a light that switches after the client was told it failed is worse than no answer; the
  ZBMINIR2 is not set up for reporting by Zigbee2MQTT, so its state must be read; the box serves
  few HTTP clients at once and must stay readable while orders wait.

## D17: Recipes in native Rust first, and motion-light's divergences from Sowel

- **Date**: 2026-11-21
- **Choice**: until milestone F (recipes loaded at run time, `wasmi`, D1), recipes are written in
  Rust in the core, with Sowel's id, slots, messages, behaviour and routes; `motion-light` 1.1.2
  first, its quirks kept as Sowel has them and filed as Sowel issues. Divergences: recipes read
  compact, filtered engine events (not Sowel's full events); the zone aggregate is recomputed once
  per batch of measures, not per measure; orders from the API go before recipe orders, and the
  limit of 2 orders at once (D16) counts orders from the API only, recipe orders having their own
  limit (32); at most 16 instances, 16 lights and 16 buttons each, 50 log lines of at most 200
  bytes; logs and state were not kept across a restart (they are since D93); no 24.8-day timer limit; numbers Sowel
  would pass through (negative or fractional durations) are clamped; the body error text is
  `Invalid body`; `isDaylight` is always `null`; no `recipe.instance.*` events yet.
- **Why**: the milestone's demo needs one recipe now, and WebAssembly is a milestone of its own;
  the user is Sowel's author, so a quirk is fixed in Sowel first; the bounds keep the box's memory
  known; a person waiting at the API goes before an automation.

## D18: Live events, and their divergences from Sowel

- **Date**: 2026-11-21
- **Choice**: `GET /ws` follows Sowel's WebSocket (spec 013): the `bearer.` subprotocol echoed,
  subscribe by topics, arrays every 200 ms, Sowel's dedup and event fields. It replaces two
  points of D17: `recipe.instance.*` events are sent, and an order carries its source (the
  recipe) to its `equipment.order.executed` or `equipment.order.failed` event (D16's outcome
  events beyond these two stay unsent). Divergences: at most 4 clients (503); incoming messages
  of at most 1 KB (1009); a client's queue bounded (256 events, 8 KB), closed 1013 past it;
  pings every 30 s, a client silent for 60 s or unwritable for 5 s dropped; the token not
  checked (D13); the interface's development server accepted as an origin; not sent:
  `device.heartbeat`,
  `equipment.order.outcome|unconfirmed`, `equipment.timed_action.*`, `system.*`, `mode.*`,
  `activity.*`, and the optional `sourceTimestamp` and `startedAt`; deleting a device sends no
  `equipment.updated` for the bindings it drops; the aggregate is also recomputed every 60 s
  without a change (staleness), which can give the recipes a zone event too. Three small crates join the
  host (D12): `tungstenite` for the frames, `socket2` for the socket's buffer, `httparse` for a
  front door that keeps `/ws` on sockets the host owns (with their timeouts) and passes every
  other request to `tiny_http` on a loopback port: `tiny_http` cannot give an upgraded socket a
  timeout, and a listener timeout stops its accept loop on Linux. The box will use its own server
  (E), so this stays on the Mac.
- **Why**: Sowel's interface works unchanged against it; the bounds keep the box's memory known
  and a sleeping laptop from holding a slot for good; the host has no async runtime.

## D19: The interface ports Sowel's leaf components, not its pages

- **Date**: 2026-11-21
- **Choice**: the interface (spec 014) ports Sowel's small components and stores unchanged where
  possible (light control, sensor values, zone pills and lights line, status badge, the zone,
  equipment and aggregation stores, the API client) and writes its own page, WebSocket store and
  `t()` (French and English, Sowel's keys, `react-i18next` aliased to it); no router (the room in
  the address's hash); the host serves `ui/dist` from disk on the Mac. Target: first load at most
  80 KB gzip.
- **Why**: Sowel's home page pulls about 35 modules, an 11-store WebSocket, i18next with 67 KB of
  locales and a router, over the 170 KB budget; redrawing would break "ported, not redrawn" (D4);
  the box will embed the files (E).

## D20: The engine's memory ceiling is 300 KB for a realistic home

- **Date**: 2026-11-21
- **Choice**: the ceiling test of a realistic home (50 devices, 10 zones, 50 equipments, 3 recipe
  instances with full logs, a live client with a full queue, the largest answer in flight) allows
  300 KB, measured on the Mac; it replaces D15's 200 KB. Every optimisation found stays in the
  roadmap's inbox, and the figure is read again on the box (QEMU, then the Dongle Max).
- **Why**: milestone B brought the engine to 187 KB (198 KB in the worst case), with no room for
  the next feature. An estimate of the whole box (2026-11-21) leaves about 1.4 MB of PSRAM free in
  the likely case: the engine can take 300 KB, while the risks lie in the internal SRAM, the
  WebAssembly recipes and bounds no test checks together. Approved by the user.


## D21: The tool is named Solite

- **Date**: 2026-11-21
- **Choice**: the tool, until then mini-Sowel, is named **Solite**, pronounced "so-light": Sowel
  is "so well", Solite is "so light", the light version of Sowel that runs on its own (and its
  first recipe switches a light). Crates `solite-core`, `solite-host`, `solite-sim`,
  `solite-firmware`; skills `/solite-*`; the logo is Sowel's smiling house with three short rays
  above the roof, in the logo's own blues. A radio variant, if one comes, is "Solite Thread", not
  a new name. Earlier specs and decisions keep the old name: they are history.
- **Why**: "mini-Sowel" only said "a smaller Sowel"; Solite keeps Sowel's play on words and
  says what the box is. Checked on 2026-11-21: the crates are free; the common domains are taken
  (the site goes under Sowel's); trademarks named SOLITE exist in the United States in other
  classes (luggage, building materials; lighting abandoned or cancelled): a search in TMview and
  WIPO, classes 9 and 42, comes before a public release. Chosen by the user.

## D22: Solite's logo is Sowel's revised house with an antenna

- **Date**: 2026-11-21
- **Choice**: the logo is Sowel's revised mark (Sowel spec 210, commit `5da84dc1`: the house, the
  face and the wink, in its two weights) with an antenna on the roof, a ball and one radio wave on
  each side, and the lowercase wordmark "solite" in Nunito 700, outlined as paths. It replaces
  D21's "three short rays above the roof".
- **Why**: chosen by the user among five concepts: the antenna says what the box is (a small
  radio box) while the house and its smile stay Sowel's; outlined glyphs keep web fonts off the
  box. Nunito is under the SIL Open Font License (`ui/src/lib/NUNITO-OFL.txt`); the glyphs are
  outlined again from Google Fonts' file before a public release.

## D23: The worst case has its own ceiling of 1 MB, and small allocations go to internal RAM first

- **Date**: 2026-11-21
- **Choice**: a second test, `memory_worst_case.rs`, builds a home with every bound of the core at
  its maximum and keeps its peak under 1 MB (measured 987 KB with every recipe log entry at 200
  bytes); D20's 300 KB stays the ceiling of the realistic home, the two never added. A test fails
  when a `pub const MAX_*` of the core is missing from its header. In the firmware,
  `SPIRAM_MALLOC_ALWAYSINTERNAL=4096` keeps allocations of up to 4 KB in internal RAM,
  `SPIRAM_MALLOC_RESERVE_INTERNAL=65536` keeps 64 KB of it for the network and DMA, and mbedTLS
  takes its buffers from PSRAM.
- **Why**: the realistic home says nothing about the day every bound is reached, and a bound added
  later must not escape the budget. The placement is ESP-IDF's usual one for a Wi-Fi application
  with PSRAM; the budget (`docs/memory-budget.md`) shows it fits on paper, with the internal RAM
  as the tight resource (most of the engine's bytes are small allocations). The figures are
  estimates until the box measures them, as D20's are. Approved by the user.

## D24: One network link, chosen at boot, Wi-Fi first

- **Date**: 2026-11-21
- **Choice**: one image holds Wi-Fi and Ethernet, and only one link is active, chosen once at
  boot from the setting `{"link": "auto" | "wifi" | "ethernet"}` and the cable: `auto` (the
  default, and the fallback for a missing or wrong setting) means Ethernet with a cable at boot,
  else Wi-Fi; nothing switches while running. The choice is a function of the core
  (`network::choose`); the firmware starts the link. Values are case-sensitive, as Sowel's enums.
  Wi-Fi is built first.
- **Why**: two links at once would add their memory (the budget takes the larger, Wi-Fi), and a
  switch while running is a source of states nobody tests. Wi-Fi first because QEMU has no Wi-Fi
  to test against and the box needs one to be reachable without a cable. Approved by the user.

## D25: The partition table has two application slots and a data partition

- **Date**: 2026-11-21
- **Choice**: `firmware/partitions.csv`, 16 MB, no factory slot: `nvs` 24 KB, `otadata` 8 KB,
  `phy_init` 4 KB, `ota_0` and `ota_1` of 4 MB each, `storage` (FAT with wear levelling, built
  into ESP-IDF) of about 7.9 MB. With `otadata` empty the bootloader starts `ota_0`. The table is
  not set in `sdkconfig.defaults`: `esp-idf-sys` ignores a custom table there (its README says to
  leave `CONFIG_PARTITION_TABLE_*` out), so the table reaches the box through `espflash
  --partition-table` and QEMU through `scripts/qemu.sh`, which builds its image from the same
  file and places the application at the offset of `ota_0` that the built table gives.
- **Why**: two slots allow an update that can fall back, and a data partition holds the home's
  files. The slots are 4 MB because the firmware is about 1 to 2 MB and the interface and
  recipes need room. FAT rather than LittleFS: it is in ESP-IDF, with no extra component. The
  table is cheap to change before the first flash and needs a full re-flash after. Chosen in
  autonomy, to be confirmed by the user at the demo.

## D26: The engine's loop is in the core, and the simulator is built into the QEMU image

- **Date**: 2026-11-21
- **Choice**: the radio loop and the saver of the host move to `crates/core/src/engine/`, generic
  over the radio transport, a `Storage` trait (the engine's four named files, written chunk by
  chunk, D15), clock closures, a random closure and an output closure; the host (files in a
  folder) and the firmware (the FAT partition) implement `Storage`. `crates/sim` builds for the
  ESP32: the firmware has a cargo feature `sim`, which embeds the simulator, the realistic home
  of D20 and its scenario (`firmware/fixtures/`) and runs the engine on them in a thread of 32 KB
  of stack; without it the image is the box's and starts no radio. This replaces spec 007's "the
  simulator is never built for the ESP32": it is built for the image QEMU runs, not for the box.
  The engine's heap peak and the internal RAM minimum are read by the firmware with ESP-IDF's
  local-minimum monitor of the free heap, phase by phase (load the home, build the simulator,
  run), and `scripts/qemu.sh` fails above 350 KB (D27, first 300 KB of D20) or below 64 KB of internal RAM free
  (spec 015's reserve).
- **Why**: the loop had to run on the box before the box is flashed, and moving it keeps one loop
  for both programs (the host's tests are its safety net). D20 said the 300 KB is "read again on
  the box (QEMU, then the Dongle Max)": the QEMU figure is an upper bound, with the simulator
  inside, and the box measures it again in E3. The monitor's figures are the sum of the low
  watermarks of the internal RAM and the PSRAM, which may have been reached at different
  moments: over the whole run the sum gave 329 KB for the first run, phase by phase 287 KB; both
  readings are upper bounds of the true peak, the per-phase one the tighter and never below it,
  so the gate uses the phases. A bound holds for what the run exercised: the realistic home,
  the scenario of `firmware/fixtures/` (motion, light orders), no network. Final run: 312 KB
  by phases, heap 170 KB at the end. `SPIRAM_MALLOC_ALWAYSINTERNAL` was
  tried at 512 as the first remedy (D23's knob): the total heap does not shrink when allocations
  move between the two memories, and the peak read 359 KB (whole-run sum), so it stays at 4096.
  What the peak holds: the 32 KB stack, the home loaded from its files (text and parsed data,
  about 260 KB at the highest), then the simulator; the loading is the largest transient and
  is the first optimisation to make if the ceiling is crossed.

## D27: The engine's ceiling is 350 KB in QEMU, replacing D20's 300 KB as the gate

- **Date**: 2026-11-21
- **Choice**: the heap peak of the engine in QEMU (`scripts/qemu.sh`) may reach 350 KB; D20's
  300 KB was the gate until then. Approved by the user on 2026-11-21, pending optimisation: the
  inbox of `docs/roadmap.md` has the line to bring the engine back under 300 KB, loading the
  home by streaming first. The Mac test (`memory_ceiling.rs`: 182 KB, 194 KB with every log full)
  stays at 300 KB, and D23's 1 MB for the worst case is unchanged.
- **Why**: once the scenario plays at its own pace, with motion and light orders (spec 016
  review), the QEMU run reads 312 KB by phases: the second phase (the recipes' start and the
  simulator's build) is the largest at 312 KB, the load of the home 258 KB, the run 197 KB, the
  identification 186 KB. Both readings of the monitor (whole run, per phase) are upper bounds, the
  per-phase one the tighter, and the figure holds for what the run exercised. Internal RAM stays
  at 107 KB free at the lowest, above the 64 KB floor. The measured run differs from the box: its
  saves are dropped (the last one written to flash), the simulator's memory is kept in RAM, and the
  scenario is clocked by its waits, so no File buffer or wear-levelling write is in the figure.

## D28: Pairing while serving

- **Date**: 2026-11-22
- **Choice**: pairing opens and closes while serving (spec 017), through
  `GET` and `POST /api/v1/integrations/solite/permit-join`, under Sowel's integration namespace
  (Sowel has no pairing route: in Sowel, Zigbee2MQTT pairs). The body takes Zigbee2MQTT's `time`
  (seconds, 0 closes, 180 when missing); `POST` answers 202 with the state asked for
  (`permitJoin`, `remaining`, and `error` when the radio refused the last opening), the radio
  loop applies it at its next turn. One window at a time; a new `POST` restarts it. No live event
  for the window (only Sowel's events, D18: the interface reads the state with `GET`). `--serve`
  starts the network as `--pair` does, forming one on a radio that has none, so a fresh box or
  simulator is set up from the browser alone; D18's `device.discovered` is sent. The window is in
  the core (`home/pairing.rs`, `engine::run`), so the box gets it with the API it serves.
  **Constraint**: the route has no authentication (D13): on the box (E3) it stays disabled
  (404) until the password of J4 exists.
- **Why**: J1 of the roadmap: add a device from the interface with no terminal, where `--pair`
  could not run together with `--serve`. The route under `/integrations/solite` follows Sowel's
  grouping of what an integration does; 202 with the state asked for avoids a new wait mechanism
  for a rare action whose refusal is read with `GET`.

## D29: Equipments from the interface

- **Date**: 2026-11-22
- **Choice**: Sowel's zone and equipment screens are ported (spec 018) with D3's seven types and
  without bindings edited one by one. The equipment form creates the equipment and its bindings in
  one `POST /api/v1/equipments` with `deviceIds` (alias = data key, the core's auto-binding of
  spec 010), not as Sowel's interface does, which computes a binding plan in the browser
  (`autoCreateBindings`, `bindingUtils.ts`) and sends one request per binding. The zone form has
  no "None" parent: Solite's tree has one root (spec 010 R7.10), and `parentId: null` means the
  root on `POST` and is refused on `PUT`.
- **Why**: J2 of the roadmap: the garage and its equipments made with the mouse. One request is
  atomic (no half-made equipment when a request fails) and runs the core's tested rules; the
  browser-side plan is over 800 lines of Sowel code the box's interface has no room for (170 KB
  budget).

## D30: The equipment is the entry point

- **Date**: 2026-11-22
- **Choice**: replaces D29's way of binding (D29's screens and zone form stay). The interface never
  gives a device a room (`Device.zoneId` is kept in the API for Sowel's format, D3, and read by
  nothing). The equipment form needs at least one device, since Solite has no equipment page to
  complete one. It binds as Sowel's interface does, from a plan computed in the browser (Sowel's
  `bindingUtils.ts` and `binding-candidates.ts`, ported for D3's seven types) and one request per
  binding, the equipment deleted again if one is refused. `POST /equipments` with `deviceIds` keeps
  Sowel's `createWithAutoBindings` (every key) for the API's clients. Sowel's Administration section
  is ported, with a Discovery screen per integration in the place of Sowel's Integrations entry.
- **Why**: Sowel's model (`equipments.md`, "Equipment vs Device"); the plan sits beside the selector
  that uses the same rule (Sowel's architecture: one module decides compatibility and bindings); the
  core keeps Sowel's route as Sowel's server has it, and the realistic home of D20, its firmware
  fixtures and memory figures are untouched. **D29's two arguments, reversed**: (1) "the browser-side
  plan is over 800 lines of Sowel code the box's interface has no room for": only the part for D3's
  seven types is ported (about 250 lines, about 5 KB gzip), and the first load stays far under the 170 KB
  budget (51.8 KB gzip, checked with `npm run check:bundle`, against a gate of 60 KB for this spec);
  (2) "one request is atomic": atomicity is given up for Sowel's bindings; a refused binding deletes the
  equipment again, and the half-made equipment is visible for the time of the requests (as in Sowel).
  The equipment made by the old way, every key bound, was wrong for the type, which outweighs atomicity.
  **Risk on the box**: one creation sends up to 33 sequential requests (1 + 16 + 16), one connection
  each, to an ESP32 that answers 503 `Busy` past 4 requests at once; sequential requests stay under it,
  but neither the Mac tests nor QEMU measure the box's time or connection behaviour; the hardware demo
  (from the Mac) and E3 on the box are the checks.

## D31: The simulator runs on the box in a measuring image; esptool replaces espflash

- **Date**: 2026-11-22
- **Choice**: replaces the part of D26 that kept the simulator out of the box ("not for the box") and
  the part of D25 that gave the partition table to the box "through `espflash --partition-table`".
  The simulator now also runs on the Dongle Max, in a third image, the measuring image (cargo feature
  `flash-saves`, which turns on `sim`): the realistic home with every save written to the flash and
  timed, to measure on the real ESP32 what QEMU could only bound. The box's own image never holds the
  simulator. Every write to the box goes through `sh scripts/box.sh`, which uses `esptool.py` for each
  step (identify, backup, restore, flash) and refuses to flash without a backup that was restored once;
  espflash is dropped, and the `runner` line of `firmware/.cargo/config.toml` that flashed with it is
  removed, so `cargo run` in `firmware/` flashes nothing. The EFR32 radio stays wired but not driven
  (no file of `firmware/src/` names GPIO12 or GPIO15).
  The prompt of `box.sh` reads the end of the box's MAC from `/dev/tty`: that stops a pipe and a
  script's plain standard input, not a pseudo-terminal. The guarantee is the user's explicit yes
  in the conversation plus the MAC typed, not the terminal alone.
- **Why**: QEMU's flash takes a quarter of an hour for the saves the box does in seconds, and says
  nothing of the box's timing; a measuring image answers (free memory at boot, the engine's peak, the
  FAT partition, the save stall) without waiting for the radio's serial link. One tool to fake in the
  tests, the same image parts as `scripts/qemu.sh` (bootloader, table from `partitions.csv`, `ota_0`
  offset), and a runner that skipped every check was a write path to the box (D6).

## D32: The radio over the UART in a radio image, pairing at boot

- **Date**: 2026-11-22
- **Choice**: a fourth image (feature `radio`) drives the EFR32 over UART1 (TX GPIO17, RX GPIO13,
  8N1, no flow control), a 4 KB receive ring and the interrupt in internal RAM; the radio and the
  engine share one thread on core 1 with 32 KB of stack. The interrupt setting is in
  `sdkconfig.radio.defaults`, built in `target/radio`, so the other images keep their settings.
  The speed is probed at each boot, the fixed `RADIO_BAUD` first, then 115200, 460800, 921600.
  The core describes the pins by role (reset active low, bootloader active high, never set
  active) and the reset sequence; the firmware runs it after the ESP32's boot, each level written
  before the pin becomes an output, GPIO12 low before GPIO15 (both strapping pins). GPIO12 and
  GPIO15 are named in `firmware/src/radio_uart.rs` only (a test). Pairing opens for 180 s at a
  power-on boot when the marker `/data/booting` (in NVS since D165; removed after 10 minutes of running) is absent: a
  crash, a watchdog, a brown-out or a boot loop opens nothing. The Zigbee backup is
  `/data/zigbee.json`, the network and trust-centre keys in plain text on a flash that is not
  encrypted, accepted until flash encryption is decided. Only a radio error restarts the radio
  (reset, probe, resume, never a forming nor a window), at most 3 times in 10 minutes; a storage
  error stops the loop. The radio image is a development image, in no public release before J4.
  Replaces D31's "the EFR32 radio stays wired but not driven" and D26's "without it the image is
  the box's and starts no radio" for the radio image.
- **Why**: the simplest bounded way to pair without a network (a console command shares the log's
  port, the button's pull-up is unknown); the probe finds a radio at another speed for one try's
  cost; the ring holds more than the radio's ASH window, and the interrupt keeps the FIFO (11 ms at
  115200) drained while a flash write stalls the caches; logic in the core is tested on the Mac.

## D33: The radio image serves the API on the local network, over Wi-Fi

- **Date**: 2026-11-22
- **Choice**: the radio image (feature `radio`) joins the Wi-Fi network of `/data/wifi.json`
  (written by `box.sh wifi` through the firmware's serial console; never NVS, never git) and serves
  Sowel's API, `/ws` and the interface on port 80, with no authentication. A `Host` is
  accepted when it is a private IPv4 address (10/8, 172.16/12, 192.168/16, 127/8), `localhost` or
  the box's name `solite-<6 hex>` (alone or with `.local`, `.lan`, `.home`, `.home.arpa`); the
  pairing route answers 404 (D28). ESP-IDF's HTTP server through `esp-idf-svc`, 4 workers by its
  asynchronous requests (their stacks and 16 KB body buffers in PSRAM), at most 12 connections in
  a socket table of 16, TCP keep-alive; on `/ws` the refusals are close
  codes after the upgrade (4003, 1013), the development origins of `live::session::origin_allowed`
  (`http://localhost:5173`, `http://127.0.0.1:5173`) are accepted as the host does (decided by the
  user, 2026-11-22: a development page on a machine of the home's network can open the live events),
  only `bearer.none` is echoed, and a dead client is found by
  TCP keep-alive instead of 60 s of silence; a client that cannot be written to holds the server's
  task up to 5 s. The interface is embedded at build time, gzip only, from flash. Wi-Fi power save
  off; SNTP with `pool.ntp.org`; the engine's saves wait at most 20 s for the clock, the radio and
  the pairing window of a power-on do not. `flate2` is in the firmware's build (never its code).
  The setting `ethernet` starts no link in this image. Built in two specs: the rules in the core,
  the packing and the scripts (spec 022), the firmware (spec 023).
- **Why**: the true north's box is reached from the home's network; the radio image is a
  development image, in no public release (D32), so an open API on the local network is
  accepted, also while the box is the family's annex controller (the user, 2026-11-22), on two
  conditions: the box stays on the home's own network (not a guest network), and no router port is
  forwarded to it. The guards are the Mac host's (Host check against DNS rebinding, JSON-only
  bodies against forms, Origin on `/ws`), and the pairing route stays off. The settings file
  survives a flash with `--keep-storage`, which NVS would not.

## D34: The slow checks run every night and on the Mac, not on each pull request

- **Date**: 2026-11-22
- **Choice**: the slow checks are the Rust tests marked `#[ignore = "slow ..."]` (each waits a
  production delay: an order's 12 s deadline, the 10 s wait for the network, the 10 s limit of
  `measure-api.sh`, a minute of the garage at speed 10) and the engine's run in QEMU. No test is
  ignored for another reason. `sh scripts/validate.sh` runs them (`cargo test -- --include-ignored`
  and `scripts/qemu.sh`), so the Mac has the full verdict;
  `--skip-slow` leaves them out, and Claude's commit hook runs it. The CI (`.github/workflows/ci.yml`, D9) runs `--skip-slow` on
  pull requests and pushes to `main`, and the full verdict every night at 02:00 UTC on `main` and
  by hand (Run workflow). The git pre-commit hook stays `--fast`. The firmware job caches the Xtensa
  toolchain espup installs, keyed by espup's version and `firmware/rust-toolchain.toml`. The tests
  of `serve.rs` and `ws.rs` pair the garage once per file and copy its folder into each test.
- **Why**: the pull-request CI took about 8 minutes, most of it waiting (real pairing windows,
  production timeouts, QEMU's run); the user chose (2026-11-22) a fast verdict on each pull
  request and the slow checks every night and on the Mac, where each one still runs.

## D35: The backup of the original firmware is optional for `flash`

- **Date**: 2026-11-22
- **Choice**: replaces, for `box.sh flash`, the mandatory backup and the MAC confirmation that
  followed D6 (spec 020, D31's "refuses to flash without a backup that was restored once").
  `flash` takes `--backup <file>` as an option: a backup given is still checked (16 MB, the name
  holds this box's MAC, its SHA-256 in a row of `docs/hardware.md`'s backup table with a restore
  date); without it the plan says the way back is Sonoff's own reflash. `flash` asks no question
  beyond the command itself; `backup` and `restore` keep the question of the MAC's last 6 hex
  digits. D6's rule that the box is not flashed without the user's yes stays, as a rule for Claude
  in `CLAUDE.md`.
- **Why**: the user does not need the original firmware's backup: Sonoff supplies its own reflash
  (its web flasher, or its Home Assistant add-on), which brings the box back to its original
  firmware. The backup and its proven restore stay available for whoever wants them.

## D36: The pairing window also opens from the serial console, never from the network

- **Date**: 2026-11-22
- **Choice**: the radio image's serial console (spec 022 R9) takes a third line, `pair`, sent by
  `sh scripts/box.sh pair` over the USB cable: the engine opens the pairing window for 180 s
  (`PAIR_AT_BOOT_SECONDS`), whatever the boot was and whether the marker `/data/booting` (in NVS since D165) is there,
  and logs `pairing: open for 180 s` (or `pairing: failed: <reason>`). It completes D32's window
  at a power-on boot, which stays as it is, and keeps D28's rule for the box: the pairing route
  answers 404 on the network until J4's password. D32's "a console command shares the log's port"
  is no longer a reason against it: the console of D33 already reads that port. The window still
  opens only from what a person does by hand at the box (power, or the cable), never from the
  local network.
- **Why**: on the real box (2026-11-22), pairing the ZBMINIR2 needed a power-on more than 10
  minutes after the previous boot: opening the serial port resets the box and, within 10 minutes,
  the marker refuses the window; a software restart opens none. A line on the cable that already
  carries the Wi-Fi settings opens it at once, with no new input path and no exposure on the
  network (the API has no authentication, D13).

## D37: `/ws` is registered directly with ESP-IDF on the box

- **Date**: 2026-11-22
- **Choice**: the radio image registers `/ws` itself with `httpd_register_uri_handler`
  (`is_websocket`, the subprotocol `bearer.none`, `ws_post_handshake_cb`), with
  `CONFIG_HTTPD_WS_POST_HANDSHAKE_CB_SUPPORT=y` in `sdkconfig.radio.defaults` (checked by
  `validate.sh`), instead of `esp-idf-svc`'s `ws_handler`. The post-handshake callback, on the
  handshake's request, reads `Host` and `Origin`, takes a slot of the core's `LiveHub` or closes
  (4003, 4003, 1013), sets a session context released by ESP-IDF when it deletes the socket (which
  frees the slot) and sends the welcome. The live thread hands each frame to the server's task
  with `httpd_queue_work` and `httpd_ws_send_frame_async`, and waits for its result; a frame for a
  session already closed is not sent (its socket number may belong to a new connection), and a
  close asked by the live thread is a shutdown of the socket run on the server's task, for a
  session still open. The rest
  of the server stays `esp-idf-svc`'s. D33's other `/ws` rules are unchanged.
- **Why**: with ESP-IDF 5.5, the WebSocket handshake never calls the URI handler, only the frames
  that follow do, and `esp-idf-svc` 0.53 builds its session (its `New` case) on the handshake's
  call: on the box (2026-11-22) a browser got its 101 and then nothing, no welcome and no event.
  The post-handshake callback is ESP-IDF's own place for that work, on the request that still holds
  the headers.

## D38: A recipe settles when what it uses changes

- **Date**: 2026-11-23 (spec 024, decided in an autonomous run, for the user's review)
- **Choice**: right after an equipment is deleted or changed, a binding removed, a device removed
  or a zone deleted, the core settles the recipe instances: a deleted equipment's id leaves the
  settings of every instance that names it (warning line); every enabled instance is validated
  again and, when it fails, stopped and **disabled** (`Disabled: <reason>`, events `stopped` and
  `error`); a running one whose settings lost an id restarts with them; the instances of a deleted
  zone are deleted. `enable` refuses (400 `Invalid params: <reason>`) an instance that does not
  validate. It diverges from Sowel, which keeps the stale ids, lets the instance fail on each order
  and enables an instance that cannot start.
- **Why**: the box runs for a month with nobody reading its logs; an instance that looks enabled
  but sends orders to an equipment that is gone is a state the interface cannot show. Disabled
  with its reason, it shows as a switch off and a line in its journal, and it is never restarted
  in error at each boot. A deleted zone's instance could never be valid again (a new room has a
  new id) and would be shown nowhere, so it goes with its zone. The settle walks at most 16
  instances x 32 ids and never fails the request that caused it.

## D39: A budget of flash writes for the tests on the box

- **Date**: 2026-11-23, proposed in an autonomous run from the user's instruction; finalised
  2026-11-24 by spec 025, which gives it its means (D40)
- **Choice**: a test on the real box causes at most one flash write per file the flow changes, or
  one write and a restart to check that it persists. A run on the box is one pass of the flow being
  shown, never a loop: no repeated `measure-api.sh` (at most once per milestone), no burst or
  stress against the box. Loops, measures and stress run on the Mac (`--sim`) or under QEMU. The
  flow runs inside `sh scripts/box.sh saves --budget <n>` (saves held, one flush at the end), with
  `n` = 1 (the boot marker, written because opening the port resets the box) + the number of files
  the flow changes (4 at most: devices, zones, equipments, recipes) + 1 if the session lasts over
  10 minutes (the marker's removal); a restart to check persistence is one `box.sh log --budget 1`.
  Each spec that runs on the box writes in its result the `flash: <n> writes since boot` count of
  its run and the images it flashed.
- **Why**: the box's flash wears with writes (each save of a JSON file rewrites it, and a flash
  of an image rewrites megabytes); the box is meant to run for years in an annex, and the test
  runs should not spend its endurance. On 2026-11-22 eight runs of `measure-api.sh` and 60 zone
  creations and deletions cost hundreds of saves.

## D40: Saves held from the serial console, writes counted, definitions coalesced over 2 s

- **Date**: 2026-11-24 (spec 025, decided in an autonomous run, for the user's review)
- **Choice**: the radio image's serial console reads `saves hold` (nothing written, everything in
  RAM, forgotten at a restart) and `saves flush` (one write per changed file, then the hold ends),
  never from the network (as `pair`, D36). Because opening the serial port resets the box, the
  hold and its flush are sent in one session of the port by `box.sh saves`, which runs the test's
  command in between; there is no separate `flush` command. Every firmware image counts its writes
  to `/data` and logs `flash: <n> writes since boot`; `box.sh saves` and `box.sh log` check it
  against `--budget`. In the radio image and the host's `--serve`, a change of definitions is
  written 2 s (`DEFINITION_DELAY_MS`) after the saver first sees it unsaved, counted from the
  first change so that a stream of changes is still written every 2 s; a stop writes at once.
  This replaces D13's "definitions at once (the user's choice)": a power cut now loses at most the
  definitions of the last 2 s (and one loop turn), the values of the last 10 minutes as before, and
  everything since a hold. A delay of 0 gives back the former rule.
- **Why**: the 33 requests of the interface's largest creation gave 33 rewrites of
  `equipments.json`; with the delay they give one per 2 s, and inside a held test one in all. Two
  seconds is shorter than any action a person repeats by hand, and a power cut within two seconds
  of a change is rare; the hold and the counter make the budget of D39 something a script checks,
  not a promise.

## D41: The home's time zone is a setting picked from a fixed list, with POSIX rules in the core (the key: see D44)

- **Date**: 2026-11-24 (spec 026, decided in an autonomous run, for the user's review)
- **Choice**: Sowel's settings keys (`home.name`, `home.latitude`, `home.longitude`,
  `home.sunriseOffset`, `home.sunsetOffset`) plus Solite's own `home.timezone`, a name from a fixed
  list of 59 IANA names compiled in the core, each with its POSIX rule
  (`CET-1CEST,M3.5.0,M10.5.0/3`), served by Solite's own `GET /api/v1/settings/timezones`. The core
  parses the rule and converts UTC to local time itself; the sun times are a port of suncalc 2, as
  Sowel's sunlight manager uses, on the root zone only. Unknown keys and values that break a strict
  pattern are refused (Sowel accepts any key and parses with `parseFloat`); `""` is stored and reads as unset (as Sowel); a
  new location or time zone applies at once (no `system.restart_required`). Until this, the root
  zone's `isDaylight` was always `null` (D-history of spec 012).
- **Why**: Sowel takes its time zone from `TZ` or derives it from the location with `tz-lookup`,
  whose database does not fit the box, and the box has no `TZ` to set. A short list with today's
  rules covers the homes the box is for; a rule changed by law, or a zone without a fixed yearly
  rule (Casablanca, Cairo), is out until a list update. The sun times decide motion-light's
  "Inactive during day", the J6 test.

## D42: The backup is the home's settings and zones, as one JSON document of at most 16 KB (replaced by D56)

- **Date**: 2026-11-24 (spec 026, decided in an autonomous run, for the user's review)
- **Choice**: `GET /api/v1/backup` gives `{"version":1,"settings":{...},"zones":[...]}`;
  `POST /api/v1/backup` takes it as a JSON body, checks it whole, and only then replaces the
  settings whole and creates or updates the document's zones by id (none deleted; equipments,
  devices and recipes untouched; an unchanged zone not rewritten). Both ways at most
  `MAX_BODY_BYTES` (16384 bytes): an export beyond is refused with 413, so that every export can be
  imported back. Sowel's backup (its SQLite tables, a ZIP, a file upload) is not mirrored.
- **Why**: equipments, recipes and devices depend on the devices paired to one box and on its
  radio network's keys; a backup of them is a different feature (secrets, a body beyond the box's
  16 KB worker buffers, a streamed import). The settings and the rooms are what can be prepared on
  the Mac and moved to a box, and fit the existing bound. Merging zones rather than replacing them
  avoids deleting a room that holds equipments.

## D43: Solite is a checked subset of Sowel (replaces D3's equipment types and D14's kinds and flags) (superseded by D112)

- **Date**: 2026-11-24 (spec 027, decided in an autonomous run, for the user's review)
- **Choice**: every name and value Solite has is Sowel's (`src/shared/types.ts` wins), or a
  deviation listed with its decision in `docs/sowel-subset.md`; anything outside the subset is
  refused or kept untouched. A test (`crates/core/tests/sowel_contract.rs`, a step of
  `scripts/validate.sh`) checks it against a snapshot of Sowel checked in
  (`contract/sowel-snapshot.json`) and against Sowel's repository when present: a snapshot
  behind Sowel is a warning, Solite not fitting Sowel's repository a failure. `EquipmentType` has
  Sowel's 31 values; eight have Sowel's binding rules (D3's seven and `light_color`, the most
  common Zigbee light), the others none. Sowel's twelve optional equipment fields are kept as
  stored; `PUT` takes the four whose rules are shape only (`requireConfirmation`,
  `plugInHybrid`, `trackOrderOutcome`, `family`, with Sowel's `FamilyNotApplicable` and the
  separate-supply and local-production rules on the resulting type) and refuses the eight whose
  rules need what Solite lacks (`energyProfile`, `solarProfile`, `timedCommand`,
  `meteringParentId`, `usualVehicleId`, `separateSupply`, `localProduction`, and
  `invertDirection`, which Sowel applies to orders). The zone aggregation leaves out a `weather`
  equipment and a `water_valve`'s bindings as Sowel does, but has none of Sowel's own counts for
  the types without behaviour (`doorsTotal`, `displaysTotal`, `waterValvesTotal` stay 0), nor
  Sowel's stale rule for the electrical data of meters.
  Value-level differences kept: `null` not stored (Sowel's "absent / null = default"); the texts
  `Not supported: <field>` and `Invalid <field>` (Sowel answers with its schema validator's own
  body); a string field at most 64 characters; one equipment's fields at most 1024 bytes of JSON
  and all of them 8192 (Sowel has no bound), past which a `PUT` is refused and a field is dropped
  at load with a warning; an object compared by its bytes. Names kept as deviations: the routes
  of D28 (permit-join) and D41 (`/settings/timezones`); the backup document of D42 has Sowel's
  paths and its own body.
- **Why**: the user's rule (2026-11-24): Solite becomes an extension of the full Sowel, so a
  client, an export or a future import must read the same model; a check catches a drift that
  care alone misses. The bounds keep the worst case under D23's 1 MB (1004 KB with them).

## D44: Sowel's `GET /api/v1/system/timezone`, and `home.timezone` as a Sowel key (narrows D41)

- **Date**: 2026-11-24 (spec 027, decided in an autonomous run, for the user's review)
- **Choice**: Solite serves Sowel's `GET /api/v1/system/timezone` (`{tz, source, offsetHours}`).
  `home.timezone` is a name Sowel has (its `GLOBAL_READABLE_KEYS`, the keys every plugin may
  read), so it is no longer Solite's own key; Sowel's own time zone does not read it yet, and the
  Sowel issue asking it to stays open. Differences kept: with the setting, `source` is `env` (the
  setting holds the POSIX rule a `TZ` variable would hold; Sowel's three values are `env`, `auto`,
  `fallback`); without it, `fallback` even with a location (Sowel's `auto` needs `tz-lookup`'s
  database, too large for the box); `offsetHours` is the offset now, Sowel's is taken at start.
  `GET /api/v1/settings/timezones` stays (D41).
- **Why**: Sowel's interface reads that route (its current-time pill, the rain summary); the
  list route has no Sowel counterpart, and moving the list into the interface would duplicate the
  core's table of POSIX rules.

## D45: Device dates taken before the clock is set are moved by its jump

- **Date**: 2026-11-25 (spec 028, decided in an autonomous run, for the user's review)
- **Choice**: the home keeps the last wall time it was given (by each turn of the radio loop and
  each tick of the saver). When it was before 2020 and the time given is after, every device date
  before 2020 (`lastSeen`, `createdAt`, `updatedAt`, the data's `lastUpdated` and `lastChanged`)
  is moved forward by the difference. A `lastSeen`, `lastUpdated` or `lastChanged` read in 1970
  from storage is `null`. The shift marks the values as changed, never the definitions.
- **Why**: the box starts in 1970 and gets the time 20 s later; a device heard in between showed
  1970, turned `offline` at the jump and wrote 1970 to the flash. Shifted, its date is right
  within one turn of the loop and it stays `online`; `null` would lose the last message. The last
  wall time lives in the home, not in the loop, so a radio restart (which calls the loop again)
  does not lose the crossing. Marking only the values adds no flash write at boot. Other dates
  taken during the wait (recipe logs and state keys, equipments and zones) are not moved.

## D46: A motion-light keeps running when a button goes stale, and follows its zone's sensors (narrows D38)

- **Date**: 2026-11-25 (spec 028, decided in an autonomous run, for the user's review)
- **Choice**: when the recipes settle, a motion-light button whose equipment no longer has an
  `action` data binding leaves the settings (`Button removed from settings: <name>`), instead of
  the instance being disabled. A running instance restarts only when its lights lost an id; a
  change of its buttons alone, and the motion sources of its zone, are taken in place
  (`Runner::refresh`), its timers and state kept. The settle also runs after an equipment is
  created, a data binding added and a zone updated. Diverges from Sowel's motion-light, which
  resolves its sources once at its start.
- **Why**: a box that runs a month alone must not stop lighting the garage because a button's
  device was removed, nor switch a lit garage off (a restart's start sync) for it; and a motion
  sensor replaced, unbound or moved must count, or stop counting, for the safety auto-off without
  anyone restarting the recipe. Creation and the form still refuse a button without `action`.

## D47: One account, opaque tokens in RAM, PBKDF2-HMAC-SHA256 (narrows D13 and D33)

- **Date**: 2026-11-25 (spec 029, decided in an autonomous run, for the user's review)
- **Choice**: the home has one account, Sowel's admin, set up at first start (no default
  password, EN 18031-1). The password is hashed with PBKDF2-HMAC-SHA256 (RFC 8018), a 16-byte salt
  from the caller's random source, 10 000 iterations (stored with the hash, so a later change still
  checks the old ones), a 32-byte result, compared in constant time; 8 to 128 characters and at
  most 512 bytes (Sowel asks 6: 8 is NIST SP 800-63B's floor). The hash and the user are in
  `auth.json`, written by the saver like `settings.json` (one write per setup or reset, none per
  login); a file that cannot be read stops the start, it is never read as "no account", which would
  open the setup to anyone. A login or a setup opens a session: an access token (900 s) and a
  refresh token (30 days), each 16 random bytes as 32 hex characters, opaque (not a JWT), kept in
  RAM only, at most 8 (a 9th drops the first), lost at a restart. Sowel's five `/auth` routes and
  its gate's three errors are mirrored; setup and login together are limited to 10 attempts per
  minute for the whole box (the core does not see addresses), a 429 beyond, without hashing. Three
  RustCrypto crates enter the core (`sha2`, `hmac`, `pbkdf2`, no default features): std has no hash
  (D12), and a hash written by hand is worse than three audited crates.
- **Why**: a box on the home's network (D33) with no authentication is not acceptable for a product
  (EN 18031-1: no common default password, protection against brute force). The cost is reasoned
  for the ESP32: one iteration is two SHA-256 compressions of about 25 to 50 µs in software at 240
  MHz, so a hash takes 0.5 to 1 s on the HTTP worker that asked, never under the home's lock; the
  ESP32's SHA accelerator (more iterations) is an adapter for later. Tokens in RAM cost no flash
  write and a restart only asks the owner to log in again; opaque tokens need no JWT library, no
  clock agreement with a client and can be closed at logout (stricter than Sowel's JWT). One rate
  limit for the box accepts that a device of the home network can keep the owner from logging in
  while it tries, open sessions and their refresh working: accepted for a home network. Sowel's
  users, roles, API tokens, MFA and password change stay out (password change: roadmap inbox).

## D48: The confirmation at the box is an adapter, and the factory reset is Solite's route

- **Date**: 2026-11-25 (spec 029, decided in an autonomous run, for the user's review)
- **Choice**: the setup and the factory reset need a person at the box. The core defines the
  adapter `Presence` (`confirmed()`, `hint()`), held by the home (`Home::set_presence`), counting
  time on a monotonic uptime clock given to it, never the wall clock, which jumps when it is set;
  the default never confirms. The Mac host confirms always (`AlwaysConfirmed`: it serves on
  loopback, the person at the Mac is at the host). Until the box's button is wired, the box
  confirms during the 10 minutes after a power-on boot (`BootPresence`, the reset reasons of D32's
  pairing window, never after a software restart or a crash). `ButtonPresence` (press, confirmed
  for 120 s) is in the core for the firmware's button later. A refusal is 403
  `{"error": <hint>, "confirmRequired": true}`. `POST /api/v1/system/factory-reset` (Solite's, no
  Sowel counterpart) erases the recipe instances, equipments, devices, zones but the root (its name
  and description back to a first start's), the settings, the account and the sessions, as the
  API's deletions do (with their live events), and answers 409 while a pairing window is open. It
  keeps the Zigbee network and its keys (`zigbee.json`), the Wi-Fi settings and the network
  setting. `Home::factory_reset` is what the button's long press will call.
- **Why**: EN 18031-2 asks that the user can delete their data, and the first person on the home's
  network must not be able to take a box that was not set up. Confirmation by a physical action
  at the box is the answer; the real button (pin, short and long press) needs the box in hand, so
  the core takes the decision behind an adapter, tested here, and the box's 10 minutes after a
  power-on stand in for it. The factory reset leaves the radio network: forgetting its keys would
  make every paired device unreachable, and the forgotten devices come back when they announce
  themselves during a pairing window, so the deletion is partial (an inbox line).

## D49: The box's pairing route behind the token, and `/ws`'s token in the second subprotocol (replaces D28's constraint and D36's "never from the network", narrows D13 and D33)

- **Date**: 2026-11-25 (spec 029, decided in an autonomous run, for the user's review)
- **Choice**: every route of the API and `/ws` need Sowel's bearer token on the Mac host and on
  the box alike; the interface's files stay public. The box's pairing route
  (`/api/v1/integrations/solite/permit-join`) answers as on the Mac, behind the token: D28's
  "stays disabled (404) until J4's password exists" and D36's "never from the network" are
  replaced. The power-on window (D32) and the console's `pair` (D36) stay until the button is
  wired. On `/ws` the token is read from the `Authorization` header or from the first offered
  subprotocol `bearer.<token>` other than `bearer.none`; the interface offers `bearer.none` then
  `bearer.<access token>`, because ESP-IDF echoes only a fixed subprotocol and reads at most 49
  characters of the header: the box echoes `bearer.none` and reads the whole header itself. After
  the upgrade, no token closes 4001 `Authentication required`, a token that is not a live access
  token closes 4001 `Invalid token`; a session that ends later does not close an open socket (as
  Sowel, which checks the token at the handshake). A client that offers only `bearer.<token>`, as
  Sowel's own interface does, gets no subprotocol echoed on the box and its browser drops the
  socket (a deviation, `docs/sowel-subset.md`). The firmware sets ESP-IDF's `httpd_ws` log to
  errors only, so the offered subprotocols (the token) are never written to the serial log.
- **Why**: with a password and a token the reason for D28's and D36's rule (an API open to the
  home network) is gone, and the interface can open pairing from "Add a device" on the box as on
  the Mac. The token goes where a browser can put it (the subprotocol: a browser cannot set
  headers on a WebSocket), and the fixed echo is the one thing the box's server allows.

## D50: The equipment and device pages, Solite's Enabled row, an equipment created without a device (narrows D19 and D30)

- **Date**: 2026-11-25 (spec 030, decided in an autonomous run, for the user's review)
- **Choice**: Sowel's `EquipmentDetailPage` and `DeviceDetailPage` are ported, cut to what Solite
  serves (no history, no type panels, no raw expose), at `#/equipments/<id>` and `#/devices/<id>`
  (no router, D19's hash); D19's "leaf components, not its pages" is narrowed: whole pages are
  ported when they fit the budget. The equipment page adds one row Sowel's interface does not
  have, **Activation** (titled so, its summary "Enabled" or "Disabled"; Sowel's `ConfigRow` and `Switch`, `PUT {"enabled"}`, which Sowel's API
  takes), so a disabled equipment is enabled again without `curl`. The creation form no longer
  needs a device (D30's "at least one device, since Solite has no equipment page" goes): with none,
  the equipment is created alone and its page opens. "Change devices" removes the bindings then
  writes the creation form's plan, stopping at the first refusal (Sowel skips a refused removal),
  not atomic, as Sowel's.
- **Why**: J2: an equipment completed, trimmed or moved to another device from the mouse; Sowel's
  form allows an equipment without device; a refused removal skipped could leave a binding under
  an alias the new plan then fails to write.

## D51: The colour of a bulb as Zigbee2MQTT's object, Sowel's `json` type

- **Date**: 2026-11-25 (spec 031, decided in an autonomous run, for the user's review)
- **Choice**: a device with the Color Control cluster (`0x0300`) gets the data `color_temp`
  (number, `light_color_temp`, mired) and `color` (Sowel's `json` type, `light_color`), and the
  orders `color_temp` (`set_color_temp`, 150 to 500 mireds, Zigbee2MQTT's default range, not read
  from the bulb) and `color` (`json`, `set_color`). The `color` value is Zigbee2MQTT's object, at
  most `x`, `y` (0 to 1), `hue` (0 to 360), `saturation` (0 to 100), in two groups: the colour
  measures of one frame replace their fields, and a frame of one group drops the other group (no
  `color_mode` is kept). A `color` order takes `{x, y}` (Move to Color) or `{hue, saturation}`
  (Move to Hue and Saturation), options 0 as Zigbee2MQTT (a bulb that is off may ignore it).
  Reporting is set up for the colour temperature and X/Y; hue and saturation are read back after a
  hue and saturation order; a read-back carries up to four attributes in one request, so a colour
  comes back in one update. Every `0x0300` device gets both colour data and orders:
  `ColorCapabilities` is not read, so a tunable white bulb has a `color` that its bulb refuses.
  The memory worst case puts the four-field object (632 bytes on the Mac) on its 16 lights, not on
  its 64 devices: a colour bulb has 4 data where the test's devices have 16, and the 12 it lacks
  weigh more than its object. A `devices.json` holding `"type":"json"` is not read by an older
  release (the host stops, the file is kept): going back needs the device paired again or the file
  removed.
- **Why**: Sowel's model names the colour `color`, `light_color`, typed `json`
  (`src/shared/constants.ts`, `binding-candidates.test.ts`), with Zigbee2MQTT's payload; one
  update per colour keeps clients and recipes from seeing a half-changed colour; reading the
  capabilities is a new step of the pairing setup, left for later (inbox).

## D52: Updates are signed with Ed25519 over a header carrying the image's SHA-256; the key is given at build time

- **Date**: 2026-11-25 (spec 032, decided in an autonomous run, for the user's review)
- **Choice**: an update is one file (`.sup`): a 128-byte header (magic `SOLITEUP`, format 1,
  version as three u16, image length, the image's SHA-256), whose first 64 bytes are signed with
  Ed25519 (RFC 8032, checked with `ed25519-dalek`'s `verify_strict`, small-order keys refused),
  then the image. The program checks the signature and the version before writing anything, then
  hashes the image as it streams it into the inactive slot, and marks it bootable only when the
  digest matches. The public key is the build-time variable `SOLITE_UPDATE_PUBLIC_KEY` (64 hex),
  read by the host and the firmware with `option_env!`; a build without it refuses updates (503).
  The private key is made by `solite-host --update-keygen` into a file outside any git working
  tree, and used by `--update-sign`; it is never in the repository, and the tests make their key
  pairs at run time.
- **Why**: signing a small header rather than the image lets the box refuse a forged file before
  erasing a byte and verify a 4 MB image with a 4 KB buffer (Ed25519 needs its whole message;
  the prehashed variant brings nothing over a signed digest). Ed25519: small keys and signatures,
  fast verification without tables, a pure-Rust crate that builds for the Xtensa target, and
  `sha2` already in the core. The key at build time, not in a file of the box, so that a reset
  data partition cannot swap it. ESP-IDF's Secure Boot V2 (and flash encryption) would also
  protect against a USB flash, but it burns eFuses irreversibly and would end the Dongle Max's
  return to its original firmware (D6): it stays in the inbox, the update's own signature protects
  the channel the true north opens (updates from afar).
- **Rejected**: RSA-PSS (keys and signatures ten times larger, slower on the ESP32); ESP-IDF's
  signed app verification without Secure Boot (needs the ECDSA/RSA scheme tied to the
  bootloader's settings, and a flash to change); a key file on the data partition (a factory
  reset or a lost partition would change who can update the box).

## D53: Sowel's `POST /api/v1/system/update` takes the signed file as its body; `GET /api/v1/system/version` as a subset

- **Date**: 2026-11-25 (spec 032, decided in an autonomous run, for the user's review)
- **Choice**: the update is uploaded to Sowel's route `POST /api/v1/system/update`, behind the
  token of spec 029, with the signed file as its body (`application/octet-stream`), streamed
  without the 16 KB body limit of the other routes; it answers Sowel's `{success, message}`, and
  Sowel's errors `{error}` (409 `Update already in progress`, 503 when updates cannot run). One
  installation at a time; none while the running image is on probation (the inactive slot holds the
  image to fall back to) or while an installed update waits for the restart. A version equal to or
  older than the running one is refused (no downgrade through the API). `GET
  /api/v1/system/version` answers Sowel's `VersionInfo` without its two Docker fields, `latest`
  `null` and `updateAvailable` `false` (no release poll yet). Every refusal of the upload route
  closes the connection, so the image's bytes are never read as a next request.
- **Why**: the same path and answer as Sowel keeps one API for both (D3); Sowel's route takes no
  body because it pulls its Docker image itself, which a box without a release feed cannot do yet:
  the body is the deviation, recorded in `docs/sowel-subset.md`. A downgrade would let a stolen
  token reinstall an old signed image with a known flaw; going back is a USB flash with the
  user's yes (D6).

## D54: An updated image confirms itself after a healthy minute, or rolls back after five; a release reads what its successor wrote

- **Date**: 2026-11-25 (spec 032, decided in an autonomous run, for the user's review)
- **Choice**: an image booted from an update is on probation. Healthy means the engine's loop is
  running and the API server is listening (not the Wi-Fi link). Healthy for 60 s without a break:
  the image confirms itself; not confirmed 300 s after the start (monotonic clock): it is marked
  bad and the previous image becomes the next boot (the box restarts). A crash, a restart or a
  power cut before the confirmation rolls back at the next boot, by ESP-IDF's bootloader
  (`CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE`); that setting lives in the bootloader, which an update
  never replaces, so it reaches a box through one USB flash of a spec 032 image. From now on, a
  change of a stored file's format stays readable by the previous release (it adds, it does not
  rename or retype), because a rollback runs the previous release on the data its successor
  wrote. The first image that can roll back is spec 032's, which already reads `json` data (D51).
- **Why**: a running engine and a reachable API are what the user needs from the box; requiring
  the Wi-Fi link would roll back a good update when the router is off. A minute catches an image
  that crashes or stalls at start; five minutes leave room for a slow radio start. Without a USB
  flash first, a box keeps working and accepts updates but cannot roll back: said in the box run.

## D55: The box session's `--yes-flash` is the user's yes, given once on the command line, for that run (refines D6 and D39)

- **Date**: 2026-11-25 (spec 033, decided in an autonomous run, for the user's review)
- **Choice**: `scripts/box-session.sh` runs the roadmap's box checks in one pass. The user typing
  `--yes-flash` in their own terminal is their D6 yes for that run only: one USB flash of the radio
  image with `--keep-storage`, the API writes of the checks inside `box.sh saves` with D39's
  budgets, two signed updates and the rollback they cause. Claude never adds the flag to a command
  it runs, no agent message is the yes, and the script refuses the flag when `/dev/tty` cannot be
  opened. Without it, the script flashes nothing and writes nothing through the API (the read-only
  steps only). With it, the original firmware's backup is required (`--backup`, checked by
  `box.sh flash`), although `box.sh flash` alone keeps it optional (D35): an unattended run flashes
  only a box whose way back is proven. `storage` is never erased; no step is repeated or looped;
  a `saves` over its budget stops the run. The factory reset, which erases the user's home, needs
  its own flag, `--factory-reset`. The update key is made at run time and removed when the run
  ends; a password the run creates is kept in `$HOME/.config/solite/box-password` (0600), outside
  the repository, and `SOLITE_PASSWORD` overrides it. The home check sets the user's real location
  and time zone from `SOLITE_HOME_LATITUDE`, `SOLITE_HOME_LONGITUDE` and `SOLITE_HOME_TIMEZONE`
  (environment only, never in the repository), so specs 026 and 027 are checked end to end.
- **Why**: the checks of a session were run one command at a time from a conversation, each with
  its own yes; one yes for one pass keeps D6's intent (nothing is flashed without the user's
  decision) and D39's (one pass, counted writes) while the session costs one command and one
  report.

## D56: The full backup is one encrypted archive at `/api/v1/system/backup` (replaces D42)

- **Date**: 2026-11-25 (spec 035, decided in an autonomous run, for the user's review)
- **Choice**: `GET /api/v1/system/backup` streams one file, `POST` of it restores it; the password
  is in the header `X-Backup-Password` (percent-encoded UTF-8, 8 to 128 characters), never in the
  address or a body. `/api/v1/backup` (D42's document of the settings and zones, at Sowel's path
  with another shape) is removed and answers 404; Sowel's own backup (a ZIP of its SQLite tables)
  is not mirrored, and the sentence of D43 that the backup document "has Sowel's paths" no longer
  holds. The archive holds `devices.json`, `zones.json`, `equipments.json`, `recipes.json` and
  `settings.json` (plain), and the Zigbee network file and `wifi.json` (encrypted); never
  `auth.json` (the account belongs to the box at hand: a restore keeps it) nor the network setting
  (the box's hardware link); the Wi-Fi settings are restored only with `?wifi=true`, else the box
  keeps its own. Format 1: the magic `SOLITEBK`, the format, the iterations, a salt, a nonce and a
  key check; the files as chunks of at most 4096 bytes; a manifest (names, sizes, SHA-256 of the
  stored bytes) and an HMAC-SHA256 over everything before it. Keys: PBKDF2-HMAC-SHA256 of the
  password, 100,000 iterations at export (a restore accepts 10,000 to 400,000), split by two
  HMACs into an encryption key and an authentication key; ChaCha20 for the secrets, encrypt then
  MAC. Both ways are streamed through one 4 KB buffer (the archive is never held whole); a restore
  is validated whole into staged copies (`<name>.restore`) and refuses a wrong password, a
  truncated, altered, oversized or newer file with the live files untouched; the staged files
  replace the live ones at the next start (`restore.pending` names them), so the Saver, which
  writes the home in memory until the restart, never overwrites them. Bounds: 2 MiB the archive, 1
  MiB a file, 7 files, 120 s an export, one job at a time; the key derivation pauses every 5,000
  iterations for the box's watchdog.
- **Why**: devices, equipments and recipes depend on the devices paired to one box and on its
  radio network's keys: D42's document left all of them out, so a replaced box or a lost
  partition meant pairing everything again; D42 itself said that a full backup was "a different
  feature" (secrets, a body beyond the 16 KB buffers, a streamed import), and this is it. The file
  leaves the box and can be attacked offline, so the key takes ten times the account's iterations
  (D47) and the keys of the radio and the Wi-Fi password are encrypted. No AEAD (an authenticated
  cipher) is among the dependencies: `chacha20` of RustCrypto is pure Rust, `no_std`, and pulls
  only two small crates (`cipher`, `inout`) beside the `sha2` and `hmac` the core already has, and
  HMAC over the ciphertext (encrypt then MAC) gives the authentication that a hand-made AEAD
  would; AES would need a hardware driver or a larger crate. A path of Solite's own under
  `/system`, like the update's (D53), ends the use of Sowel's path with a different shape (the
  inbox line on D42's alignment). A restore applied at the start, not in place, keeps the
  running engine and its Saver out of the way and lets an interruption finish at the next start. The account is kept because its hash and tokens are the box's, and a restore must not
  lock the user out with a password they forgot.

## D57: A restore's Zigbee network: the radio leaves the network it runs and forms the restored one

- **Date**: 2026-11-25 (spec 035, decided in an autonomous run, for the user's review)
- **Choice**: a restore that brings the network file writes a one-shot mark, `zigbee.restore`
  (in the data folder, on the box and on the Mac). At the network start, with the mark, a radio that runs
  another network **leaves it** (EZSP `leaveNetwork`, then the stack's network-down status) and
  forms the restored one with the file's PAN, extended PAN, channel and keys (the extended PAN id
  of the file is in display order, the reverse of the frame's); a radio already on the restored
  network resumes it. The mark is removed once the network is up and kept when the start fails.
  The network left keeps its keys in `zigbee-<PAN>.json` (`network-<PAN>.json` on the Mac), set
  aside when the restore is applied. Without the mark, a radio on a network resumes it and is
  never left, as before; a radio with no network and a parsable file forms the file's network
  instead of a random one. This is **the one exception** to the rule (the living spec's "Pairs a device") that a network is never left: the user's
  restore asks for it. Not carried: the radio's address (EUI64: Zigbee 3.0 devices keep the trust
  centre's address; on an EmberZNet radio it is a token written once and never undone, so Solite
  does not write it), its NWK frame counter (a new radio starts at 0, and a device that remembers a
  higher one may drop its commands until it passes it) and its child table (end devices whose
  parent was the coordinator rejoin by themselves or need pairing again). It is a best effort:
  the box check of the full backup counts the devices that report again without pairing, and
  the roadmap keeps the frame counter and the child table as a line.
- **Why**: the point of a full backup is that the paired devices keep talking to the restored box;
  a box forms its own network at its first start, and a factory reset keeps it, so without
  leaving it the restored keys would sit unused. Setting the old network's keys aside rather
  than discarding them keeps the rule that a network's keys are never lost. The
  EUI64 is left alone because writing it cannot be undone; the counter and the child table need
  EZSP values Solite does not read today, so the measure on the box decides what is worth adding.

## D58: The radio image supervises its engine: a last rung that restarts the box, a boot-loop guard, a safe mode, a watchdog

- **Date**: 2026-11-25 (spec 036, decided in an autonomous run, for the user's review)
- **Choice**: everything below is decided in the spec; the user reviews it.
  - **The last rung**: when the engine thread ends on an error (the radio's ladder refused a 4th
    restart, no speed answers, the start failed, a storage or data error), the box restarts, one
    second after its log line, with the reason kept across the restart. A stop asked by the
    console or an update is not an error and wins over it.
  - **The reason lives in RTC slow memory, not in the flash**: 24 words in `.rtc_noinit`, with a
    checksum; it survives a software restart, a panic and a watchdog reset, and a power-on makes
    it garbage, which is the intended reset (a power cut is itself the reason). No NVS write, so
    a restart loop wears no flash (D39's spirit). Plain loads and stores only on the RTC words
    (the atomic read-modify-write instructions work on internal SRAM only).
  - **The budgets**: 3 counted restarts in an hour or 6 in a day (the supervisor clock, which
    counts the milliseconds run since the last power-on across restarts, because the wall clock is
    not set at boot) enter the safe mode. A **brown-out is shown and not counted** (a restart does
    not mend a power supply, and the safe mode would only stop the automations), nor are the
    restarts asked on purpose and the safe mode's own retry.
  - **The safe mode** keeps the way in (Wi-Fi, API, update) with the engine stopped, and is retried
    after **1 h, then 4 h, then 24 h** (24 h for every later one) by one restart with the cause
    `safe-mode-retry`. 3 counted restarts since it began make it the **bare safe mode**: the
    home's files are not even read (a home whose load crashes cannot loop); an empty home is
    served in RAM and the files are never touched.
  - **The 503 gate**: in safe mode every request that is not a `GET` answers 503 `{"error": "Safe
    mode: the engine is stopped"}`, except the account's routes and `/system/update`: nothing is
    accepted that would never run or never be saved. A restore and a factory reset need a
    person's presence, which only a power-on gives, so they are not ways out of it. Presence
    counted from the last power-on across restarts is an inbox line.
  - **Solite's own route**: `GET /api/v1/system/supervisor` (`mode`, `bootCause`, `lastIncident`,
    `restartsLastHour`, `restartsLastDay`), a deviation from Sowel, which has no supervisor, listed in
    `docs/sowel-subset.md`. The interface shows nothing of it in this spec.
  - **The watchdog**: the engine thread is subscribed to ESP-IDF's task watchdog with a **20 s**
    timeout that restarts the chip (`CONFIG_ESP_TASK_WDT_TIMEOUT_S=20`,
    `CONFIG_ESP_TASK_WDT_PANIC=y`, in the radio image's defaults only). It is fed at every radio read
    (every 50 ms), each turn of the loop, before each file the saver writes and before each step
    of the radio's ladder. The longest stall that cannot be fed is one file's flash write, the
    3.8 s save of a 98 KB `devices.json`: 20 s is over five times it, checked by a test. The idle
    tasks stay watched with the same timeout and now restart the chip.
  - **Panics**: the policy kept is the target's: `xtensa-esp32-espidf` aborts on a panic and
    ESP-IDF's panic handler prints and restarts the chip; the next boot reads the reset reason
    `panic` and counts it. No `catch_unwind` (it cannot catch under `abort`), no profile change.
    The console's `panic` line panics on purpose, to check this on the box: it is **the one
    exception** to the rule of no `panic!` outside tests and start-up code.
- **Why**: the true north asks a month in an annex without intervention. An engine that ended and
  left the ESP32 up doing nothing, or one stuck in a loop, is a box that looks alive and does
  nothing, and nobody is there to unplug it. A restart mends most such faults; a boot-loop guard
  keeps a persistent fault from restarting the box for ever and wearing the radio and the flash,
  and the safe mode keeps the one way to replace a bad image over the network (the update), which
  a restart loop would make unreachable.
- **Alternatives**: the reason in NVS or a file (a flash write per incident, for a reason a power
  cut erases anyway); a watchdog around each radio call only (the saver's flash writes are what
  blocks); a shorter timeout (the 3.8 s save leaves little margin under 5 s); restarting without a
  budget (a loop on a persistent fault); a safe mode with no retry (a transient fault would need a
  person).

## D59: The box's backup jobs run on a thread whose stack is in internal RAM, and its files sit behind a guard (refines D56)

- **Date**: 2026-11-25 (fix of spec 035, decided in an autonomous run, for the user's review)
- **Choice**: on the radio image, `GET` and `POST /api/v1/system/backup` run their whole answer
  (the key derivation, the files read or staged, the marker) on a `backup` thread started for the
  job, its 10 KB stack in internal RAM, pinned to core 0 with the API workers; the worker that took
  the request lends it and waits. The box's `BackupFiles` reach the core only behind the core's
  `backup::Guarded`, which asks before every call, and every read or write of a file it opened,
  whether the calling stack is in internal RAM, and turns a "no" into an error, never a flash
  access. Each derivation logs `backup: key derived in <n> ms`.
- **Why**: the export of spec 035 ran on an API worker, whose stack is in PSRAM
  (`CONFIG_SPIRAM_ALLOW_STACK_EXTERNAL_MEMORY`, spec 023). Every flash access, a read too, turns
  the caches off, and ESP-IDF stops the chip when the calling stack is in PSRAM (`assert failed:
  spi_flash_disable_interrupts_caches_and_other_cpu cache_utils.c:127`): the box answered 200,
  then restarted at its first file read; a restore would have done the same at its first staged
  write. The rule spec 032 kept for writes (the OTA thread) holds for reads too. The request
  also took 70 to 88 s before the panic against 11 to 14 s expected from the login's rate (same
  algorithm, equal on the Mac, the login on the same kind of PSRAM stack): the cause of that gap
  is not known, and the logged line measures the derivation alone on the box.
- **Alternatives**: a permanent thread (10 KB of internal RAM for the whole run, for a job of a
  few seconds a month); the OTA thread (6 KB, and its one-second probation tick would wait for a
  derivation of seconds); copying the files to RAM on a flash thread before the stream (up to
  2 MiB, against the streaming of D56); the workers' stacks in internal RAM (40 KB for every
  request, against D33's budget).

## D60: The box's update installation runs on a thread of 16 KB in internal RAM, checked in QEMU (refines D54, follows D59)

- **Date**: 2026-11-25 (fix of spec 032, decided in an autonomous run, for the user's review)
- **Choice**: on the radio image, `POST /api/v1/system/update` runs its whole answer (the body
  read, `Updates::install` with the header's signature check and the image's hash, the answer) on
  an `update` thread started for the request, its 16 KB stack in internal RAM, pinned to core 0
  with the API workers; the worker that took the request lends it and waits (`job_thread.rs`,
  shared with D59's `backup` thread). The flash calls still go to the OTA thread. The thread logs
  `update: thread stack <n> of 16384 bytes never used` after every attempt. The image QEMU runs
  installs three update files (valid, one image byte changed, one signature byte changed) on the
  same thread at boot, and `scripts/qemu.sh` fails when a status differs or fewer than 2048 bytes
  of its stack stay unused.
- **Why**: the box restarted on `A stack overflow in task http-worker` at an upload. The
  installation ran on an API worker, 10 KB of stack with the request's own frames. Without
  `precomputed-tables` (the core takes `ed25519-dalek` without default features), the Ed25519
  check builds two lookup tables of 1280 bytes and two 256-byte digit arrays on the stack: on the
  ESP32 (measured in QEMU, release build) the check alone uses 9.2 KB of a stack and the whole
  installation 9.8 KB, against 0.76 KB for a bare thread; on a thread of 10 KB the installation
  uses all of it and the chip stops. Every upload with a well-formed header ran the check, so
  every upload overflowed, a valid one too. 16 KB leaves about 6 KB for the request's frames (the
  body reader and the answer never nest under the check) and for the compiler's drift; the QEMU
  check catches a drift below 2 KB on every validate run. Internal RAM, as for D59: the job is
  short, and a stack in PSRAM is slower for the hash of a 2 MB image.
- **Alternatives**: larger worker stacks in PSRAM (4 × 6 KB more for every request, for a job of a
  few seconds a release; a worker's own frames vary by route); the check on the OTA thread (6 KB,
  its probation tick would wait, and it would need 16 KB for the whole run); `precomputed-tables`
  (saves one table, about 1.3 KB of stack, and adds a static table to the image: not enough
  alone); a Mac test of the stack (a Mac thread has at least 16 KB and other frame sizes: it
  proves nothing about the ESP32).

## D61: No equipment is created from a device (replaces spec 019's "Create equipment" on a device's row)

- **Date**: 2026-11-25 (spec 037, decided in an autonomous run on the author's note from the box)
- **Choice**: the Devices page's rows, which Discovery also shows, offer no "Create equipment": a
  device with no equipment shows "—" in the Equipment column and delete is its only action, as
  Sowel's `DeviceList` (`EquipmentCell`). An equipment is created from the Equipments page or a
  room's "Add equipment", whose form picks the devices. The form's props that only the device's
  button used (type, name and devices given, the type guessed from the devices read) go with it.
  D30's "the equipment is the entry point" now holds without exception. Discovery offers no next
  step after pairing (an inbox line asks for a hint toward Equipments).
- **Why**: the author, on the box (2026-11-25): in Sowel a device is never the entry point; two
  paths to the same form made the interface differ from Sowel's for no gain the true north needs.
- **Alternatives**: keep the button (refused by the author); a link from the row to the
  Equipments page (not Sowel's; left to the inbox line).

## D62: Sowel's top bar, with Solite's switch point and a location link

- **Date**: 2026-11-25 (spec 037, decided in an autonomous run)
- **Choice**: Sowel's top bar is ported (`TopBarFrame`, the header of `AppLayout` with its
  breadcrumb and phone title, `SunTimes`, `HomeTimeNote`, `ConnectionStatus`, `useTopBarState`,
  `useTimezone`, Sowel commit `2d360726`), fed by `GET /settings` (`home.name`, the location),
  `GET /system/timezone` and the root zone's sun times. Differences from Sowel: the switch point is
  `md` (Solite's sidebar, design-system.md), not `lg`; the link indicator replaces Solite's
  "Connection lost" strip (`Banner`) with the same 3 s rule, and `useLive` now says `connecting`
  at each attempt; where Sowel shows nothing without sun times, Solite shows a "Set the location"
  link to Settings when no location is set (nothing when only the clock is missing); no alarms,
  updates or restart pills, no user block (Solite has no data behind them; Log out stays under
  Administration). The home's time is Sowel's `HomeTimeNote`: shown only when the browser sits in
  another time zone than the home's; the `CurrentTimePill` named in the inbox no longer exists in
  Sowel.
- **Why**: the author noted the missing bar on the box; a box ships without a location, which
  "Inactive during day" needs, so the bar says where to set it; Sowel's quiet clock rule avoids a
  second clock beside the device's own.
- **Alternatives**: an always-shown clock (Sowel's older `CurrentTimePill`, which Sowel replaced);
  keeping the Banner beside the indicator (two signals for one fact); Sowel's `lg` switch point
  (would change Solite's sidebar too).
## D63: A release is made by one script and published by a tag-triggered workflow (spec 038)

- **Date**: 2026-11-25 (decided in an autonomous run, for the user's review)
- **Choice**: `scripts/release.sh` turns a version, a signing key and the public key into the files
  of a release (the signed `.sup`, a full-flash image, `SHA256SUMS`, `manifest.json`), refusing a
  release that is not signed, not signed by the key matching the public key, or whose version is
  not the tree's (the three version files). `.github/workflows/release.yml` runs it on a pushed tag
  `vX.Y.Z` and publishes the GitHub release; run by hand it is a dry run with a throwaway key that
  publishes nothing. Details:
  - the public key is a committed file, `release/update-key.pub` (not a repository variable);
  - the notes are the section of `docs/release-notes.md` for the version (also the annotated tag's
    message), not read from the tag;
  - one full-flash image (`esptool merge_bin`, written at `0x0`) rather than three files with
    offsets;
  - the release is built in `firmware/target/release-radio`, so its key never lands in
    `target/radio`, which `box.sh flash` takes;
  - the private key is an environment secret (`release`, deployment rule: tags `v*`), read by the
    `sign` job only; that job builds only the host program, whose Rust dependencies' `build.rs`
    are far fewer than the radio image's npm, ESP-IDF, cmake and pip, and they run in an earlier
    step than the one that holds the secret (on Linux a build tool of the same user could read a
    running step's environment); the radio image is built by the `firmware` job, which has no secret, and handed
    over as an artifact that `sign` accepts only if it carries the committed public key; the job
    that writes the release has no secret and the only `contents: write`; the caches are restored,
    never saved, by a release run (no `setup-node` `cache: npm`, which saves on a miss, and no npm
    cache at all);
    one concurrency group per kind of run (tag, manual), so a dry run never cancels a tag run;
  - the tag must be on `main` (checked by the `firmware` job before its build, and again by `sign`), put on the merge commit of the release's
    pull request;
  - `SHA256SUMS` is not signed (the `.sup` is, and the box checks it); signing it is in the inbox;
  - `solite-host --update-verify` proves the script's output with the box's own checks.
- **Why**: a release that exists, is signed and is reproducible from a tag is what the true north
  asks ("signed binaries", users flashing from a public release). Each rule closes a way to publish
  a wrong or unsigned file: a key that does not match the image's public key would give a release no
  box accepts.
- **Alternatives**: the public key as a repository variable (not reproducible from the tag, not
  nameable in the docs); the notes from the tag message (not reviewed in the release commit); three
  files with offsets (mistypeable); a repository secret instead of an environment secret (a branch's
  workflow could read it).

## D64: Key custody, and what a rotation means (spec 038)

- **Date**: 2026-11-25 (decided in an autonomous run, for the user's review)
- **Choice**: the key is made outside the repository (`--update-keygen`), its public half committed,
  its private half kept in a password manager and an offline copy and given to the CI as the
  environment secret (`docs/release.md`). The update file's format 1 has one key per build and no
  field for a next key: its reserved bytes (18-19 and 56-63) are checked to be zero. A rotation is
  therefore a **bridging release** signed with the old key and carrying the new public key; from it
  on, releases are signed with the new key. A leaked key means a new key and the same bridge, or a
  USB flash. The format and the order of the bridge are designed in step 3 of the roadmap's J5b.
- **Why**: the public key is compiled into the image (D52), so only a release signed by the old key
  can bring the new one to a running box; writing that now would fix a format nothing reads yet.
- **Alternatives**: several public keys per build and a revocation list (a larger image and a
  format change, for a need not yet met); a rotation field in format 1 (the reserved bytes are
  refused today, so a box that has not the new reader would reject the file).

## D65: The update route has two forms, and the box checks and pulls a release itself (spec 039, refines D53, D58)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: `POST /api/v1/system/update` takes the signed file as its body (spec 032's upload,
  `application/octet-stream`) **or** an empty body, which pulls the latest release: the manifest
  (cached ten minutes), the `.sup` it names, installed through the same pipeline. `POST
  /api/v1/system/version/check` (Sowel's route) checks now; `GET /api/v1/system/version` answers
  the last check. Differences of value from Sowel: the check's interval is 60 s (Sowel 10 s) and no
  `Retry-After` header is sent; the pull answers when it is installed (Sowel answers at once and
  reports progress by events); `updateAvailable` is false when the release's `minVersion` is above
  the running version. The safe mode's exceptions (D58) become the account's routes,
  `/system/update` and `/system/version/check`. The core decides the form from a new field of its
  request, `content_length` (the declared length, `Some(0)` for a request with neither
  `Content-Length` nor `Transfer-Encoding`, `None` for a chunked body): `Some(0)` is the pull. The
  box's server gives that value on the update route only (a missing length there is the pull; a
  chunked update stays 411; the backup restore keeps its 411), and the two tests that sent an
  empty upload to the core moved to a declared length.
- **Why**: one route for the interface and for Sowel's clients; a box in safe mode must still be
  able to find the release that fixes it.
- **Alternatives**: a new route for the pull (Sowel's clients call `/system/update` with no body);
  events for the progress (Solite has none yet).

## D66: Where the box may fetch from (spec 039)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: `https://` to any host; `http://` only to an IPv4 literal of `10/8`, `172.16/12`,
  `192.168/16` or `127/8`, or to `localhost`. Redirects are followed by the core (five at most,
  never from `https` to `http`), not by the platform's client (the box's `EspHttpConnection` is
  set to follow none): one rule, tested on the Mac, for both adapters. The file is signed and its
  hash checked, so its integrity does not rest on TLS. The box verifies the server with ESP-IDF's
  certificate bundle, set to its common list (the authorities of most of the web, GitHub's
  included) rather than the full one, which keeps the image smaller.
- **Why**: TLS keeps a public network from seeing or blocking which version a box takes; a name
  could resolve to the Internet, hence the literal-only rule for plain http, which a test server on
  the local network uses.
- **Alternatives**: any scheme to any host (an `http://` name on the Internet); only `https` (no
  test server on the local network).

## D67: The automatic check is off by default, and its two settings are Solite's own (spec 039)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: the settings `update.manifestUrl` (default the GitHub address of the latest release's
  manifest) and `update.autoCheck` (`"true"` turns it on; off by default) join the settings of spec
  026. The automatic check runs 10 minutes after the start, then every 24 hours, only reports and
  never installs.
- **Why**: a box contacts the Internet only when its user asked, until the TLS session's memory has
  been measured on the box.
- **Alternatives**: on by default (the box talks to GitHub unasked); no automatic check (a user who
  wants it has no way).

## D68: The check and the pull run on a thread of 20 KB in internal RAM (spec 039, follows D59, D60)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: on the box, a check and a pull run on a thread started for the job (`update-check`,
  `update-pull`), 20 KB of internal RAM each, one at a time. ESP-IDF's `esp-tls` runs mbedTLS in the
  calling task and its HTTPS examples give such a task 8 KB; the installation's Ed25519 check takes
  9.2 KB (D60) and runs after the handshake returned. The HTTP client's buffers are 4096 bytes to
  receive (GitHub's redirect `Location`, a signed address of several hundred characters, is over
  the default 512) and 1024 to send, both in internal RAM. The API worker that took the request
  lends it and waits, as for D59 and D60; the automatic check's thread (started once a minute at
  most, from the console watch thread) is not waited for.
- **Measured** (2026-11-26): QEMU's pull of a 64 KB file through one redirect, from an in-memory
  fetcher on this thread, leaves 9412 of 20480 bytes unused; `scripts/qemu.sh` fails below 8192,
  the room left for the handshake, which QEMU cannot run. The radio image's application grows from
  2,193,632 to 2,328,192 bytes (+134,560, 52 % to 55 % of the slot): the TLS client, the
  certificate bundle and the release code, the split not measured. The handshake's share of the
  stack and the internal RAM minimum during a check are read on the box (the roadmap's list).
- **Why**: the API's workers and the engine keep their stacks; a deep handshake never runs on a
  stack that was not sized for it.
- **Alternatives**: the API worker's own stack (not sized for TLS); a larger stack (internal RAM is
  the tight resource).

## D69: The host fetches `https` through the system's `curl`, no TLS library (spec 039)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: the host's fetch adapter does `http://` with the standard library and `https://`
  through the `curl` program (`-q`, `-g` so `[ ] { }` in a URL are never expanded, HTTP/1.1, no redirect followed, the same timeouts; a `chunked` header in its output is ignored, the body being decoded); without it
  the error reads `https needs the curl program`. No TLS library joins the workspace.
- **Why**: the host is a development and demo tool; a TLS library adds a large dependency tree to
  audit for a path the box does not use (it has ESP-IDF's mbedTLS).
- **Alternatives**: `rustls` or `native-tls` in the host (a dependency tree and a build time for
  a development tool).

## D70: A key rotation is a bridging release declared by a committed file (spec 040, refines D64)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: the bridge is declared by `release/update-key.bridge` (`version` and `previous`, the old
  public key) committed in the release's pull request beside the new `release/update-key.pub`. The
  image carries the new public key; the `.sup` is signed with the old private key; the new private
  key is given too (`--next-key-file` or `--next-key-env`) and must match `release/update-key.pub`,
  so that boxes never move to a key nobody holds. The script checks, after signing, that the old key
  accepts the file and the new key refuses it. The manifest has no field for a bridge: a box accepts
  the file by its compiled (old) key and trusts the key its new image carries once confirmed. The CI
  holds two secrets for the time of the bridge, `SOLITE_UPDATE_KEY_PREVIOUS` (old) and
  `SOLITE_UPDATE_KEY` (new), read by the `sign` job only. The procedure and the leaked-key case are
  in `docs/release.md`; the Mac's chain test (`crates/host/tests/rotation.rs`, two host builds) checks
  the logic, the on-box run (two test-key images, a USB flash) the compiled key.
- **Why**: a committed file makes the bridge reviewable in the pull request and refusable by its
  version when it is left behind; a flag or a secret alone would leave no trace in the tree. The box
  needs nothing new, so no format changes and no old box is left behind by one.
- **Alternatives**: a next-key field in the manifest or the update file (a format change that a box
  without the new reader rejects, D64); several public keys per build and a revocation list (a
  larger image for a need a bridge meets); the bridge decided by the tag name (nothing to review).

## D71: The update card links to the release page, and the settings are always sent whole (spec 040)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: the Settings page's update card shows the check, the latest version, "Update to vX"
  with a confirmation, and a link to `releaseUrl` for the release notes: the API does not expose the
  notes (the cache keeps none, a manifest's notes could take 16 KB) and `VersionInfo` is unchanged.
  After the click the card polls `GET /api/v1/system/version` every 3 s, never two at once, each
  with a 5 s timeout; it ends at 3 minutes (the pull answered 200) or 11 minutes (the connection
  dropped during the request: the 600 s download and a restart), from the **last** poll: the same
  version means the update was not kept, no answer means "reload the page". Every save of the page
  (the Home card, the automatic check, the manifest's address) reads `GET /api/v1/settings` and
  sends the whole map with its own keys changed.
- **Why**: the pull's request waits for the whole install, unlike Sowel's overlay, so the card
  counts seconds rather than a countdown and ends on what the last answer said. The whole-map save
  does not rely on the server's merge rule: the first run of spec 039 on the box saw keys vanish
  after a PUT of one key (not reproduced on the Mac, `settings_merge.rs`; the storage-loss line of the
  roadmap is the likelier cause), and Sowel's own Settings page sends its whole form. It costs one
  GET per save, and a value changed in another tab in the same second can be written back.
- **Alternatives**: the notes in `VersionInfo` or in the card (a field Sowel does not have, memory
  held for text); a full-screen overlay as Sowel's (the sessions end at the restart, the card keeps
  the context); a PUT of the changed keys only (relies on the merge).

## D72: A cut download resumes with a Range request, at most three times (spec 040, refines D65)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: during a pull, a read that fails or a body that ends before `image.size` bytes is
  resumed: the cut body is dropped (one TLS session at a time), the core waits 2, 4 then 8 s
  (`RESUME_WAIT_MS` doubled, through `Pacing::wait_ms`), fetches `image.url` again from the start of
  its redirects (a GitHub asset's signed address expires within minutes) with `Range: bytes=<count>-`,
  and continues the same reader (the same hash, count and slot) when the 206's `Content-Range` is
  exactly the rest, its `Content-Length` too and its `ETag` (when both answers have one, at most 256
  characters) the first one's. At most 3 attempts within the 600 s; a resumed request that fails
  (adapter error) or answers a 5xx counts as one attempt. A 200, a 416, a changed range, size or
  `ETag` fails cleanly (`the server does not resume (200 to a range request)`, `the file changed on
  the server`, the cached manifest dropped for the last two), as any other status. A read error
  once the count already equals `image.size` is the end of the body, not a cut. The QEMU rule for
  the pull thread becomes `resumes 1` and 1024 unused bytes (it was 8192, D68), the resumed request
  touching an 8 KB array for the handshake; 8336 unused measured.
- **Why**: a Wi-Fi blip or an access point's roam lasts seconds and the pull of 2 MB takes about
  35 s, which should not be lost; three tries over 14 s cover that, and a longer outage is better
  met by a later pull than by a request holding the update thread and the TLS memory. Nothing is
  kept on flash across pulls, and the final count, hash and signature checks decide as before. The
  pull does not restart from byte 0 inside the request: that would erase and rewrite the 4 MB slot a
  second time on a server that just proved unreliable; a clean failure is shorter to reason about
  and the user's next click starts over.
- **Alternatives**: no resume (spec 039); a resume kept across pulls in flash (flash wear and a
  state to invalidate); an unbounded retry (holds the thread and the memory); a restart from byte 0
  in the request (above).

## D73: Recipes outside the firmware are JavaScript scripts run by QuickJS (spec 041, replaces D1's `wasmi`)

- **Date**: 2026-11-26 (decided with the user)
- **Choice**: a recipe that is not built in is one JavaScript text in Sowel's script-recipe format
  (Sowel's `roadmap/ai-script-recipes/spec.md`: `recipe({ api: 1, slots, start({ on, get, order,
  after, now, state, log }) })`), run by QuickJS-ng through the crate `rquickjs` (0.14.0, its C
  compiled by the build), behind the core's feature `script-recipes`. Solite adds `id`, `version`,
  `onMotionReport`, `cancel`, `console.log` and an optional `validate` to the draft; the differences
  are in `docs/sowel-subset.md` and proposed to Sowel. D1's "recipes run in `wasmi`" no longer holds.
- **Why**: measured (spec 041's `research.md`), a WebAssembly recipe costs about 1.1 MB in `wasmi`
  as built and 376 KB after a week of shrinking (its interpreter triples the code), 150 to 215 KB
  in WAMR (a C runtime of its own); a QuickJS recipe costs about 60 KB of PSRAM and 0.5 KB of internal
  RAM on the 32-bit target, its limits (memory, time, stack) work there, and Sowel runs its own
  script recipes in QuickJS, so one recipe can run in both (the true north's "extension of Sowel").
  JavaScript is the author's language and the one AI writes best.
- **Alternatives**: `wasmi` (too much memory); WAMR (half the memory of `wasmi`, still three times
  QuickJS's per recipe, a C runtime, modules to shrink by hand); Berry (10 KB per recipe, but a niche
  language Sowel does not run); Rhai (pure Rust, about 120 KB per recipe); a declarative JSON format
  (cannot hold motion-light's state machine; rejected by Sowel's own draft); native recipes delivered
  by firmware updates only (no recipe without a release).

## D74: One QuickJS runtime per script recipe, its bounds and where it lives on the box (spec 041; the `script` thread's internal stack: replaced by D83; 16 KB of source, 2 recipes and 8 instances: replaced by D85; the calls on the `script` thread on core 1 with no lock: amended by D124)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: one runtime and one context per script recipe, shared by its instances (Sowel's draft:
  one per instance). Bounds: 2 script recipes (at most 8 instances of each, a ninth is refused with 400), 16 KB of
  source, a memory limit of 224 KB per runtime on the box (448 KB on the Mac, whose 64-bit pointers
  make everything larger; QuickJS's own limit, counting with the allocator's usable size; 448 KB for
  the two, under a 512 KB ceiling), 1000 ms to load a script, 200 ms per call (the interrupt handler
  on a monotonic clock the engine is given; 100 ms at first, raised on the box's measure, 24 ms on average and
  83 ms at the most for `motion-light-script` at 160 MHz, with the user's agreement), 300 ms of script calls per turn of the engine's loop, 16 KB of
  JavaScript stack; QuickJS's small-object arena is off (`rquickjs-sys` vendored under
  `vendor/rquickjs-sys` with a two-line `#ifndef` patch: about 85 KB per runtime saved); the garbage
  collector's threshold kept under ¾ of the limit, and a collection after a call that leaves more than
  85 % of the limit held or 32 KB more than the last collection left (what the runtime holds is the
  box's allocator's own count, read after each call; on the Mac, where the system's allocator
  counts nothing, QuickJS's accounting, which walks the heap); QuickJS is built with `JS_NO_FUNCTION_SOURCE`, a patch of the same vendored
  crate: a script's functions do not keep their source text (`Function.prototype.toString` answers
  `function f() { [native code] }`), which saves the source of every function of every runtime and
  of the shim. On the box the firmware's allocator puts the
  runtime in PSRAM (`heap_caps_*`, its `unsafe` under D11), holds each runtime to its limit itself and
  tells a refusal in a flag of that runtime (QuickJS has no limit of its own on the box); every call
  into a script runs on a stack in internal RAM: the engine thread's, and a `script` thread for the
  API's non-`GET` requests (but the account's `/api/v1/auth/*`, which reach no script and stay on the worker, so that a login's password hash holds no other write), made once at boot (D59, D60's lesson; a thread per request needed a
  free 32 KB block each time, which fragmentation could refuse for every write). A call over its time, an allocation refused (caught or not), a stack overflow
  or a forged handle fails the whole recipe: its instances stop, and it restarts after 1 minute, at
  most 3 times in 24 hours, then on a person's action. The core reaches the call's home from QuickJS's
  callbacks through the crate `scoped-tls-hkt` (no `unsafe` in the core: D11 kept).
- **Why**: a runtime per instance costs about 60 KB each where a shared one costs about 5 KB per
  extra instance; the price is that one instance's runaway stops the recipe's other instances, which
  the restart brings back. PSRAM keeps the internal RAM (the tight resource) free; the measures of
  spec 041 set the figures: measured in QEMU, `motion-light-script` loaded holds 107 KB and each
  instance 8-10 KB, so 8 instances need about 190 KB; the first limit, 128 KB, ran out of memory at
  load, and the load takes 212 ms in QEMU (a clock slowed 50 times) whence its own limit. Limits are
  not raised again without the user.
- **Alternatives**: a runtime per instance (memory); the default allocator on the box (every QuickJS
  block is under 4 KB and lands in internal RAM: three runtimes exhaust it); a counting allocator in
  the core (needs `unsafe`, against D11).

## D75: A script reaches only the equipments of its own settings (spec 041)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: `on`, `get` and `order` take a slot name, never an id; the engine maps the name to the
  ids of that instance's validated settings; the engine's functions are captured by the shim and not
  reachable from the script's globals; a handle that is not one of the recipe's instances fails the
  recipe; the ids a script's `validate` may read the facts of are the ones the params under check
  name, kept in Rust (any other text a `validate` looks up, a zone id, a time or an option, gives nothing and fails nothing); the end of each call (state, listen set, timers, log lines) is checked in Rust
  whatever the script did to the objects the shim builds it from. Instances of one script recipe
  share its runtime and its handles, so they can reach each other: the isolation is between recipes
  and from the equipments outside an instance's settings. The settings are checked by the engine
  from the slots before the script runs, with Solite's own texts (Sowel has no generic check).
- **Why**: Sowel's draft rule ("a script cannot reach an equipment the user did not put in a slot"),
  enforced by the host, not by trust; it holds before scripts are downloaded (F2), so a script from
  outside meets it from the first day.
- **Alternatives**: ids in the API (no isolation); isolation left to F2 (a script written now would
  break then).

## D76: Where scripts come from before they are downloaded (spec 041)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: on the Mac, `--recipe-script <file.js>` (a developer's flag, unsigned); on the box,
  the scripts of `recipes/scripts/` built into the radio image, so every release carries QuickJS
  (about 752 KB of flash, measured) and `motion-light-script`. Downloading, signing (with a key of its own,
  not the firmware's) and removing a script are F2.
- **Why**: the box test needs the scripts on the box, and the radio image is the one the box and the
  releases run; a second image only for the test would be a variant to keep. The flash fits (the
  4 MB slot stays under the 75 % warning: the radio image takes 69 % of it).
- **Alternatives**: scripts out of releases until F2 (a box image of its own for the test); a route
  to upload a script now (it is F2's, with its signature).

## D77: The box's CPU at 240 MHz, its flash and PSRAM at 80 MHz (spec 041)

- **Date**: 2026-11-26 (decided in an autonomous run, the user away, with their leave to flash)
- **Choice**: every firmware image sets the CPU to 240 MHz (ESP-IDF's default 160), the flash to
  80 MHz and the PSRAM to 80 MHz (40 each by default), in `firmware/sdkconfig.defaults`. The flash
  stays in DIO mode. The chip is an ESP32-D0WDR2-V3, whose PSRAM ESP-IDF drives at 80 MHz with the
  flash at 80 MHz.
- **Why**: QuickJS interprets the script recipes from the flash, through the cache, with its heap in
  PSRAM: on the box, a call of `motion-light-script` took 24 ms on average and 83 ms at the most at
  160 MHz and 40 MHz; 13.9 ms and 36 ms after the change (with the RAM fixes of spec 041). The
  application's PSRAM start-up sets the flash's clock too (ESP-IDF's `psram_gpio_config`, its mode with
  the flash and the PSRAM at 80 MHz), so an image installed over the air runs both at 80 MHz whatever
  the bootloader's setting. The risk: `CONFIG_SPIRAM_IGNORE_NOTFOUND` lets a box whose PSRAM fails
  at 80 MHz boot without it, and the update's probation does not look at the PSRAM (an inbox item
  of the roadmap); the box's boot log of 2026-11-26 shows the PSRAM found at 80 MHz, its memory test
  passed, and the CPU at 240 MHz.
- **Alternatives**: QIO flash (faster still, but it needs the flash's write-protect and hold pins
  wired as data lines, not checked on the Dongle Max); QuickJS compiled at `-O2` (a larger image,
  more cache misses; not measured); keeping 160 MHz and a slower limit per call.

## D78: Script recipes installed from a catalogue or a signed file, checked at every start (spec 042; the per-job `recipe` thread on the box: replaced by D83; the 16 KB file: replaced by D85)

- **Date**: 2026-11-27
- **Choice**: refines D76. A script recipe is installed from a catalogue (`recipes.json`, at
  `mchacher/solite-recipes`' latest release by default, the setting `recipes.catalogue`) or from an
  upload, as a file of at most 16 KB signed with a recipe key of its own (magic `SOLITERS`, never the
  firmware's key: a leak of one does not give the other), kept as `scripts/<id>.srs`, checked at
  install and again at every start, admitted by the PSRAM free now (a runtime's 224 KB limit plus a
  512 KB reserve) and by the internal RAM's largest block (a job thread and its TLS session; the uninstall, since 2026-11-27, needs only the thread's 20 KB). One
  job at a time, with the release check and pull (one TLS session). No flash access from a task whose
  stack is in PSRAM: the download, the write and the removal run on a `recipe` thread in internal
  RAM, the load and unload on the `script` thread. No script is built into the radio image. Not in
  the backup (D54's old releases refuse an unknown file). The uninstall is allowed in safe mode (the
  way out of a script that breaks the engine, as D79's restart). It deletes the recipe's instances
  (settings and logs) with the file, as a delete does: kept and stopped, an instance stayed in its
  zone as a ghost (the second box demo, 2026-11-27); the page's confirmation names their count. The routes are Solite's own, under
  `/recipes/*`, and the ids `store` and `install` are reserved so that they never meet Sowel's
  `/recipes/:recipeId`. The factory reset removes the installed recipes.
- **Why**: a new recipe needed a new firmware (D76); the user ranked its removal first. Sowel's
  plugin store serves TypeScript packages, not scripts, so its routes are not reused. A key of its
  own lets a catalogue's CI sign recipes without holding the firmware's key.
- **Alternatives**: scripts in the firmware's release (a release per recipe); one key for both
  (a leaked recipe key would sign firmware); the signed file streamed (a new streamed route, which
  the API's workers cannot take: their stacks are in PSRAM); the memory checked by the lowest free
  since boot (it never comes back up after a passing peak); the scripts in the backup (D54).
- **Deviations from Sowel**: the routes and the setting above (`docs/sowel-subset.md`); `GET
  /api/v1/system/resources` (the Resources card).

## D79: A restart route, allowed in safe mode, refused during a probation; the probation checks the PSRAM (spec 043)

- **Date**: 2026-11-26 (decided in an autonomous run, for the user's review)
- **Choice**: `POST /api/v1/system/restart`, the administrator's, Sowel's route name with Solite's values
  (Sowel restarts its container): Sowel's answer, 200 `{"success": true, "message": "Restarting"}`, then the update's restart path (`restart_after_update`, the boot's cause `asked`). It is
  one more exception to the safe mode's 503, beside D58's and D65's (`auth/*`, `system/update`,
  `system/version/check`): restarting is the way out, and the cause `asked` clears the count. It is
  refused with 409 during an update, a check or a backup (their texts) and during a probation (a reset
  would make the bootloader roll the update back); allowed when an update or a restore already waits
  for its restart. The probation's health becomes `{ engine, api, psram }`: an image without its PSRAM
  is rolled back at 300 s; the OTA thread starts without its chunk buffer so that the probation ticks.
- **Why**: the person in front of the interface had no way to restart the box; since D77 (PSRAM at
  80 MHz, `CONFIG_SPIRAM_IGNORE_NOTFOUND`) a box could boot without its PSRAM, be confirmed, and
  never run the memory budget.
- **Alternatives**: a restart during a probation that confirms it first (hides a bad image); the
  restart refused in safe mode (the person would need a USB flash or a power-on to leave it); the
  PSRAM read once at boot instead of in the probation (a confirmed image is not the probation's case).

## D80: Tighter bounds: 8 data a device, 8 + 8 bindings an equipment, 20 log lines an instance (spec 044)

- **Date**: 2026-11-27
- **Choice**: `devices::MAX_DATA` 16 to 8, `equipments::MAX_BINDINGS` 16 to 8 (8 data and 8 order
  bindings; the interface's own bound too), `recipes::MAX_LOG_ENTRIES` 50 to 20. Unchanged: 4 orders
  a device, 2 KB of params an instance, 200 bytes a log message, the counts of devices, equipments,
  zones and instances. A home stored with the old bounds is cut at load and the cut is logged once
  per device or equipment: a device keeps its first 8 data; an equipment first loses its dangling
  bindings (data or order gone, alias taken), then keeps its first 8 valid ones of each kind, and is
  written once. The "more than 8 data, <key> not added" line is logged once per device and key, for the last 16 such pairs remembered (a pair forgotten past them, or a device deleted, is said again). A
  value a Sowel equipment holds beyond these bounds cannot be held by the box as is (a difference of
  value, beside D13, D14).
- **Why**: the worst case (every bound at its maximum) measured 1,042,032 bytes against the 1 MiB
  ceiling, 6.5 KB of room, and went over once on a loaded Mac; the coming features (I1, the modes,
  the history) add to it. A real device has 3 to 8 data and a light 1 to 4 bindings of each kind;
  the last 20 lines say what a recipe did. The worst case falls to 676 KB, measured on the Mac (693,067 bytes, every log entry at 200 bytes). The richest device
  of today's catalog, an IAS motion multi-sensor, has exactly 8 data (occupancy, temperature,
  humidity, illuminance, battery, voltage, tamper, battery low): its margin is zero, accepted.
- **Alternatives**: params 2 KB to 1 KB (about 16 KB gained, but `motion-light` would have been cut
  to 8 lights and 8 buttons and the script recipes' list slots to 8: refused, params stay at 2 KB);
  raising the 1 MiB ceiling (the PSRAM is shared with the radio's and the script recipes' shares);
  a bound of 12 (about half the gain).

## D81: No recipe is built in: `motion-light` is a script recipe, Sowel's 1.1.2 (replaces D17's native recipes and D46's pruned button, spec 046; the 8 instances: replaced by D85)

- **Date**: 2026-11-27
- **Choice**: the native (Rust) `motion-light` recipe and its crate are removed; the engine
  provides no recipe, every recipe is a script loaded at start (installed from the catalogue or a
  signed file, or given to the Mac's host by `--recipe-script`). The recipe SDK stays (the
  engine's contract). `motion-light` is the script `recipes/scripts/motion-light.js`, version
  `1.1.2`: Sowel's id, slots, info (French included, served byte for byte as the native served it,
  a whole `min` written `0`) and validation texts, the script's own `validate` run before the
  host's check of the slots (a `validate` that throws or runs out of time gives way to the host's
  text; it reads, of what the params name, an equipment's `name`, `type`, `zoneId` and binding
  aliases and whether a zone exists, so that `Zone not found`, `... is type "<type>" but this
  recipe requires light_onoff` and `... does not belong to the selected zone` are Sowel's, in
  Sowel's order). The principle: **the recipes are Sowel's, only adapted for performance to Solite's
  context**. Five behaviours are the engine's own and stay as the script does them (they replace
  D17's "the native settle" and D46's pruned button): a deleted equipment leaves the settings by
  the generic settle; a button that loses its `action` binding disables the instance (D46 kept
  running and dropped the button); the legacy `light` key is not read; a refused order's reason is
  logged; the 2 s echo window is counted on the wall clock. At most 8 instances of `motion-light`
  (D74's bound of one script recipe; D17's 16); `MAX_INSTANCES` (16) still bounds all recipes.
  A home saved with native instances finds its recipe again once the script is installed: until
  then they stay stopped with `Failed to restore: Recipe not found: motion-light`, settings kept.
  What the memory ceilings measure (effect on D20 and D27): the Mac's tests (`memory_ceiling.rs`,
  300 KB, `memory_worst_case.rs`, 1 MiB) run script instances and count the Rust side (QuickJS
  allocates through the C library and is not seen): the realistic home peaks at 238 KB, 243 KB
  with every log entry at 200 bytes (163 and 173 KB with the native recipe), the worst case at 880
  KB with every log entry at 200 bytes (804 KB), 16 instances over two script recipes; the
  runtimes are a line of their own in `docs/memory-budget.md` (224 KB each on the box). The QEMU
  gate of D27 (350 KB, the `engine:` line) still runs before any script is loaded, so it measures
  the home with its three `motion-light` instances kept stopped (peak 274 KB, 312 KB with the
  native recipe running); the script phase then loads
  `motion-light`, starts the three kept instances, plays the scenario and measures them running
  (`recipes: script motion-light ...`, `script sizes: ...`). A second gate holds that running
  case: the whole heap (internal RAM and PSRAM, from before the engine started) with the script
  loaded and the three instances running is at most 574 KB, D27's 350 KB plus the 224 KB ceiling of
  one script runtime (`heap peak` of the `recipes: script` line, checked in `fw_check_script_phase`;
  measured 535 KB, 565 KB with the depth script's runtime added); D27 itself is unchanged. The radio image is 34 KB smaller (2932 KB, 71 % of its slot).
- **Why**: since F2 (spec 042) the radio image carried no script but still carried the native
  recipe's code, and two implementations of one behaviour were tested against each other. One
  recipe, one place it comes from, and a box that gets its recipes from the catalogue; the native
  code and its 16-instance bound would have kept a second set of rules alive. The script's
  differences are what Solite's engine needs, none a rule of the recipe.
- **Alternatives**: an id alias `motion-light-script` to `motion-light` at load (no box but the
  author's runs a script instance, F2 not being released); keeping the native recipe as the
  fallback (the two would drift); the box installing on its own the recipes it proposes (a roadmap
  line, not part of this change).

## D82: The operator's secrets have an encrypted copy in a private repository (completes D64)

- **Date**: 2026-11-27
- **Choice**: the two private keys (`~/keys/solite.update-key`, `~/keys/solite.recipe-key`), the
  box's password and its Wi-Fi settings (`~/.config/solite/box-password`, `wifi.env`) are kept as one
  archive encrypted with `gpg` (symmetric, AES-256) in the private repository `mchacher/solite-ops`.
  Its passphrase lives only in the operator's password manager; its README says how to restore the
  files (mode 600) on a new computer and how to update the archive. This repository holds none of
  them, encrypted or not; the release CI does not read `solite-ops` (its secrets are typed into
  GitHub, D64). The archive is D64's offline copy.
- **Why**: a second computer had to sign recipes and reach the box; the password manager alone
  does not restore files with their paths and modes, and a copy that needs both the repository and
  the passphrase survives the loss of one computer without exposing a key.
- **Alternatives**: an encrypted volume on a disk (D64's first wording: one copy, in one place);
  the keys in the password manager only (typed back by hand, mode and path by hand); a secret store
  of a cloud service (one more account holding the keys).

## D83: The `script` thread's stack in PSRAM, the `recipe` thread made once (replaces D74's internal stack for the script thread and D78's per-job recipe thread on the box, spec 045; the thread's role and core: amended by D124)

- **Date**: 2026-11-27
- **Choice**: the permanent `script` thread's 32 KB stack is in PSRAM (`MALLOC_CAP_SPIRAM`, as the
  API workers', spec 023), and the `recipe` thread (20 KB, internal RAM) is made once at start and
  runs the recipe jobs and the catalogue refreshes one at a time, instead of one thread per job.
  The core's admission (`RecipeInstalls::job_thread_kept`) then counts only the TLS session's 16 KB
  for an install, an update or a refresh, and nothing for an uninstall; the Mac and the QEMU run,
  which make a thread per job, keep the 36 KB and the 20 KB. A thread that cannot be made at start
  is logged and a recipe job then runs on a thread made for it (internal RAM), the admission counting its 20 KB as before. A PSRAM stack is allowed because nothing the
  `script` thread runs touches the flash (D59: a flash access, a read too, turns the caches and so
  the PSRAM off): the core's router for every non-`GET` request but `/auth/*` reaches no `Storage`
  (the saves are written by the engine's saver; since spec 071 the modes' impact routes do,
  through `JobStorage`, which runs each call on an internal-RAM thread, see D98), and the recipe jobs' load, swap and unload steps
  are memory only. As a guard, every flash call of the box's storage (`storage.rs`) first checks
  that the caller's stack is not in PSRAM (`esp_ptr_external_ram`) and returns the error `flash
  access from a PSRAM stack refused`, logged once per boot, instead of the chip stopping.
  `job_thread::run` and `spawn` take where the stack lives (`StackPlace`); every other thread stays
  internal. `CONFIG_SPIRAM_ALLOW_STACK_EXTERNAL_MEMORY` is set in `sdkconfig.defaults` too, so the
  QEMU run measures the same PSRAM stack.
- **Why**: measured on the box with two script recipes, the internal RAM fell to 44 KB (floor
  64 KB, D27) and, after installs and uninstalls, the largest free block fell to 27 KB and an install
  was refused (36 KB needed: the per-job 20 KB stack and 16 KB of TLS session). The `script` thread's
  32 KB was the largest permanent share; the per-job 20 KB block the one that fragmentation refused.
- **Alternatives**: the Rust side's small blocks of a script recipe or an instance in PSRAM
  (`SPIRAM_MALLOC_ALWAYSINTERNAL`), only if the minimum falls under about 80 KB; the engine thread's
  stack in PSRAM (it writes the flash: refused, D59).

## D84: The CI's caches survive a version bump; the release workflow builds in `target/radio`

- **Date**: 2026-11-28
- **Choice**: the ESP-IDF download cache (`firmware/.embuild`) keeps its exact key (the IDF's
  settings and `firmware/Cargo.lock`) but falls back (`restore-keys`) to the last download of the
  same `firmware/.cargo/config.toml`, so a release's version bump, which changes `Cargo.lock`,
  no longer downloads ESP-IDF again; the Rust cache of the firmware also holds `target/radio`,
  the radio image's own folder, which had none. The release workflow's runner builds the radio
  image in `target/radio` (`SOLITE_RELEASE_TARGET_DIR`) to restore that cache; on a computer
  `scripts/release.sh` keeps `target/release-radio` (D63's reason: `box.sh flash` takes
  `target/radio`, and the runner has no box).
- **Why**: the firmware job took about 7 minutes, mostly in builds with no cache for the radio
  image, and the release of 0.2.0 found no ESP-IDF cache after its version bump (and failed in
  the window that left, #71).
- **Alternatives**: a cache key without `Cargo.lock` (a new `esp-idf-sys` could need tools the
  old download lacks: the fallback restores, the build completes the download, the exact key is
  saved); the release built from the CI's artifact (the build must stay in the job with no
  secret, D63).


## D85: Script recipes up to 32 KB, 4 recipes of 4 instances each (replaces D74's and D78's 16 KB, and D74's 2 recipes and 8 instances, spec 053)

- **Date**: 2026-11-28
- **Choice**: a script recipe's source is at most 32 KB (`MAX_SCRIPT_BYTES`); a request body at most
  32 KB and the 128 bytes of the signed file's header (`MAX_BODY_BYTES` = 32 KB + `HEADER_BYTES`,
  so that a signed file of 32 KB of source passes; `MAX_FILE_BYTES` is the body bound and
  `MAX_SOURCE_BYTES` 32 KB), the catalogue's `size` at most that file; at most 4 script recipes
  loaded (`MAX_SCRIPT_RECIPES`, 2 before), each with at most 4 instances
  (`MAX_INSTANCES_PER_SCRIPT`, 8 before), 16 in all (`MAX_INSTANCES`, unchanged = 4 x 4). The memory
  limit of one runtime stays 224 KB (D74).
- **Why**: Sowel's larger recipes ported to scripts are about 17 to 26 KB (`motion-light` is 15.3 KB,
  at the old bound). More, larger scripts with fewer instances each is the user's choice
  (2026-11-28). The limit was tried at 208 KB, to make 4 runtimes fit the PSRAM budget (4 x 224 KB
  is 54 KB over on paper): the 32 KB script then ran out of memory when loaded (QEMU), though it
  holds 139,992 bytes once loaded and 180,668 (peak 183,828) with 4 instances, so the load itself
  peaks between 208 and 224 KB.
- **Measured**: the engine's worst case (16 instances, 4 bodies of 32 KB, installs estimated at
  152 KB) 842 KB peak, 1019 KB with the log entries and the estimates, under the 1 MiB ceiling by
  4.9 KB (the installs' estimate, a sum of 146 KB, was rounded to 160 KB at first, which crossed the
  ceiling); the PSRAM arithmetic of the 4 runtimes at their limit: `docs/memory-budget.md`.
- **Alternatives**: a limit under 224 KB (the load of a 32 KB script needs more); 3 recipes (the
  arithmetic would fit: 3 x 224 KB); the installs' admission rule (a runtime's limit and a 512 KB
  reserve free in PSRAM) keeps the real PSRAM from running out meanwhile.


## D86: Allocations over 512 bytes go to PSRAM (replaces D23's 4096-byte threshold, spec 056)

- **Date**: 2026-11-28
- **Choice**: `CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL=512` (4096 before). A `malloc` of at most 512 bytes
  stays in internal RAM, a larger one goes to PSRAM. The 64 KB reserve (`RESERVE_INTERNAL`) is
  unchanged. The recipe catalogue is held as typed entries, once per read, instead of a JSON block
  parsed at each request. Each step of a recipe job logs the internal RAM (`recipe install: ...`).
- **Why**: on the box with 4 script recipes the internal RAM fell to 28 KB at its lowest across
  installs (85 KB at rest), under the 64 KB floor. QuickJS and mbedTLS were already in PSRAM; what
  remained was the Rust heap's small blocks (the engine's data, each recipe's Rust side, an
  install's transient blocks), all internal at 4096.
- **Review of what must stay internal** (spec 056, D59): the UART driver's rings, its object and
  its semaphores take `MALLOC_CAP_INTERNAL` when `CONFIG_UART_ISR_IN_IRAM=y` (the radio image sets
  it), whatever the threshold; Wi-Fi's own buffers, FreeRTOS objects, thread stacks (pthread's
  default caps) and the job threads (`MallocCap::Internal`) are allocated with explicit caps;
  lwIP and the FAT layer already prefer PSRAM (`SPIRAM_TRY_ALLOCATE_WIFI_LWIP`, `ff_memalloc`);
  the flash read and write copy a buffer outside the internal RAM through a bounce buffer
  (`esp_flash_read` and `esp_flash_write`), as they already did for the 32 KB files. No buffer given
  to a driver by `malloc` was found; nothing needed a new explicit capability.
- **Alternatives**: 256 (the next step if 512 is not enough); a custom allocator in Rust for the
  install only (unstable `allocator_api`); a shared QuickJS runtime (saves PSRAM, not internal RAM:
  spec 056's part 2).
- **Measured**: QEMU, 50 devices and 3 recipes: internal free after the engine's load 233 KB
  (min 135) at 4096, 276 KB (min 166) at 512. The box's figures: spec 056's result.

## D87: Tests by stage, scaled to the change

- **Date**: 2026-11-28
- **Context**: on 2026-11-28 the full verdict (10 to 13 minutes, QEMU included) ran about twelve
  times on the Mac, the run without the slow checks (4 to 5 minutes) about ten times, and each QEMU
  probe cost 4 minutes of emulation: most of a change's time went to checks that its files could
  not fail. The pull request's CI (5 to 6 minutes, three jobs side by side) was not the cost.
- **Choice**: three stages. While developing: targeted tests, then `validate.sh --changed` (the quick
  checks and the tests of the touched groups; no firmware build, no QEMU). Before the merge:
  `validate.sh --pre-merge`, run by the pull request's CI, scaled by `scripts/scope.sh` from the
  change's files: docs only, the quick checks; normal, the touched groups without the slow checks;
  critical (firmware, memory tests, update, backup, radio, storage, recipe installs and scripts,
  dependencies, CI and release scripts), the touched groups in full, QEMU included. main (`--skip-slow`)
  and the nightly run (full) keep every group, the net for what the scope misses; the full run also
  comes before a box session. The git hook stays `--fast`; Claude's commit hook runs `--changed`
  (it ran `--skip-slow`, about 5 minutes and four firmware builds per commit).
- **Rejected**: the full verdict before every commit (D9's first form): its cost grew with the
  firmware images and QEMU until it set the pace of the work.

## D88: One runtime, a context per recipe, a share per recipe, no installed source kept (replaces D74's runtime per recipe and D85's 4 recipes, spec 058; 896 KB: replaced by D115)

- **Date**: 2026-11-28
- **Context**: spec 057 measured, in QEMU, a QuickJS runtime at about 19 KB, a context with the
  engine's intrinsics at 34 KB and the shim at 35 KB; four recipes held 474 KB with a runtime each
  and 354 KB with a context each in one runtime. The user chose "8 to 11, one engine" the same day.
- **Choice**: the engine holds one QuickJS runtime (`SHARED_MEMORY_LIMIT`, 896 KB on the box, the
  scripts' line of the memory budget, unchanged; twice that on the Mac) and each of up to 8 script
  recipes (`MAX_SCRIPT_RECIPES`; 4 instances of each, 16 in all) has a context of its own, made at
  load, dropped at removal or failure. Each recipe has a share of 224 KB: the bytes allocated while
  its code runs, less those freed then, are counted to it (a "current recipe" slot set by the core
  around each load and call); past its share an allocation is refused and the recipe fails alone,
  as a runtime that ran out of memory did. On the box the allocator writes the owner in a 4-byte
  header before each block (a side table would cost 8 bytes or more an entry and a lookup for each
  allocation and free) and gives a freed block back to its owner; on the Mac, where rquickjs's
  allocator trait is `unsafe` and the core forbids `unsafe`, the core counts what the runtime
  gained around each call and sets QuickJS's own limit to the share for the call. An install is
  admitted when the runtime holds at most its limit less 160 KB and the PSRAM keeps its 512 KB
  reserve. An installed script's source is no longer kept in RAM (it was 15 to 32 KB a recipe,
  and eight of them took the worst case over the 1 MiB ceiling, which stays): a rebuild after a
  failure and an update's rollback read `scripts/<id>.srs` again, its signature and version checked
  again before it is loaded (below). A script given by `--recipe-script`
  keeps its text.
- **Lost**: a hard bound per recipe. The share is counted, not exact. On the box each block names
  its owner in its header (in three bytes of QuickJS's own block header, D123; a 4-byte header of the allocator before spec 098) and goes back to that owner when freed, but: a block that grows
  (`realloc`) keeps its first owner, so a table of the runtime grown in another recipe's call stays
  charged to the first; owner numbers are never given twice (24 bits, given again after 16,777,215 claims: D123), and the blocks that outlive their
  recipe (atoms it created) count for nobody once it is gone, so a later recipe is not credited
  with them (the runtime's total still counts them). On the Mac, where rquickjs's allocator trait
  is `unsafe` and the core forbids `unsafe`, the share is what the runtime gained around each call:
  a collection run inside one recipe's call frees another's garbage and is subtracted from the
  caller only, so the other's count stays high until its own next collection; approximate on the
  Mac only (the box's header is exact for what it counts). rquickjs keeps a prototype cache tied to
  the first context that needs it, which is never freed: an empty context made first takes its
  place (QEMU: 26,308 bytes, the `script phase: runtime anchor` line; about 36 KB on the Mac). The QEMU heap gate of the script phase is 350 + 224 + 26 + 11 (the owners' headers at a full share) = 612 KB, against the 596 KB read. The runtime's job
  queue is shared by all contexts: every entry into a recipe (load, stop, call, validation)
  drains it under its own slot, deadline and share, so no job outlives the entry that queued it.
  A definition (`RecipeInfo` text) is bounded (`MAX_INFO_BYTES`, 8 KB: the catalogue's largest is
  8,005 bytes; 12 KB took the worst case over the ceiling) and kept once. A re-read file is checked
  again (signature with the recipe key, and the version that was loaded) before a rebuild or an
  update's rollback.
- **Alternatives**: several recipes in one context (spec 057's third layout, 213 KB for four, but
  recipes reach each other's globals and the info of one differed); keeping 4 recipes (D85).

## D89: The recipes under Sowel's `/plugins`, the backup at `/backup`, the old paths removed (replaces D78's and D56's routes, not their designs, spec 059)

- **Date**: 2026-11-28
- **Context**: Solite served its script-recipe store at five routes of its own (`/recipes/store`,
  `/recipes/store/refresh`, `/recipes/install`, `/recipes/:id/update`, `/recipes/:id/uninstall`,
  D78) and the full backup at `/system/backup` (D56), where Sowel serves the same jobs for the same
  packages at `/plugins/*` and `/backup`. A tool made for Sowel could not install a recipe on the
  box. The user's aim: the API as close to 100 % as possible to Sowel's.
- **Choice**: the routes move to Sowel's paths with Sowel's shapes: `GET /plugins` (`PluginInfo`),
  `GET /plugins/store` (the bare list of store entries, the installed ones left out),
  `POST /plugins/store/refresh` (`{count, source}`), `POST /plugins/install` (`{repo}`, or the
  signed file as the body, Solite's), `POST /plugins/:id/update` and `/uninstall`, all answering
  `{"success": true}`; `GET` and `POST /backup`, with Solite's encrypted file (D56). The catalogue's
  entries gain an optional `repo` (`owner/name`, `solite-recipes/<id>` when absent), `category`,
  `author` and `tags`. The catalogue's read date and error move to `GET /system/resources` and the
  Resources card. The old paths are removed, with no alias: the interface is embedded in the same
  image and moves with the firmware.
- **Rejected**: an alias of the old paths for one release (a second set of routes, both answer
  shapes built on a box short of internal RAM, and a deviation row to remember to remove); keeping
  `readAt` and `error` in the store's answer (Sowel's is a bare list).
- **Consequence**: a browser tab opened before the update gets 404 on the old paths until reloaded.
  `installedAt` is the install's time while the box runs (`null` when the clock was not set or the
  box restarted since); the file's modification time is not read.

## D90: The proposals after a pairing, two read routes of Solite's own and a hint in the catalogue (spec 063)

- **Date**: 2026-11-29
- **Context**: the true north is "pair a sensor and pick the room, it proposes a relevant recipe".
  `equipments::propose` (spec 027) was internal, a new box holds no recipe (spec 046), and a
  recipe's script says what it controls (a light), not what triggers it (motion).
- **Choice**: `GET /devices/:id/equipment-proposal` and `GET /zones/:id/recipe-proposals`, read-only,
  with no Sowel counterpart (a Sowel issue is in the roadmap). A catalogue entry carries an
  optional `needs` (an AND of ORs of equipment types and `data:<category>`), so an uninstalled
  recipe can be matched; for an installed recipe the slots then fill the settings from the room and
  drop a recipe the room cannot fill. The interface sequences the existing routes (create the
  equipment and its bindings, install, create the instance), so the install job and the firmware
  do not change. The user's yes is the click on "Add".
- **Rejected**: deriving the match from the slots alone (no trigger, nothing for an uninstalled
  recipe); one server route that installs and creates (the install is a streamed job); a field in
  the script's info (not Sowel's `RecipeInfo`); counting sub-zones (a plainer rule first).
- **Consequence**: proposals appear once the catalogue (`mchacher/solite-recipes`) carries `needs`
  on its entries.

## D91: Attached to Sowel: a pairing code, a hashed token, an interface that reads only (spec 064)

- **Date**: 2026-11-29
- **Context**: milestone G (the design in `docs/roadmap.md`): Sowel attaches the box as an annex
  and becomes its master; the box needs to know nothing of Sowel but the pairing.
- **Choice**:
  - **Pairing**: the admin (logged in) asks `POST /system/sowel/pairing-code` for a 6-digit code,
    valid 5 minutes, one at a time (a new code replaces the old one), kept in RAM. Sowel posts
    `{code, name, url?}` to `POST /system/sowel/pair` (no session; the code is the proof) and gets
    `{token, name, version}` once. The attempts are rate limited as the login is (10 a minute) in
    their own window, so a guess never locks the admin out; a wrong, an ended or an absent code is
    the same 401.
  - **The token**: `swl_` and 64 hex characters (Sowel's own API tokens have this shape), long-lived,
    revoked by `DELETE /system/sowel`. The box keeps its SHA-256 only, in `sowel.json`
    (`tokenHash`, `name`, `url`, `attachedAt`), a file of its own: `auth.json` keeps its shape, and
    the file is not in the `/backup` archive: the token has 256 random bits, so no slow hash is
    needed, and the check runs on every request. It opens the same gate as an access token (the API
    and the live stream). One link at most; a second pairing or code is 409 until a detach.
  - **Attached**: `GET /system/sowel` says so. The interface is read-only, enforced in the
    interface's client (a configuration write is refused with the text "attached to Sowel"; orders,
    the recipe actions, login, update and restart stay), with a banner and a Detach button. The
    **API keeps accepting the box's own admin session**: the read-only rule is the interface's,
    because a box whose Sowel is gone or lost must stay recoverable without the interface (a
    script, `curl`), and Sowel's token is revoked from the box in any case. Sowel is the master by
    convention; the box does not police its own admin.
  - **Revocation is at once**: a detach (or a factory reset) closes every live connection opened
    with Sowel's token (the hub notes them; close code 4001 `Invalid token`, read by the host's and
    the box's loops within a second), and `system.sowel.changed` `{attached}` (topic `system`,
    Solite's own, listed in `docs/sowel-subset.md`) tells the open pages, which turn read-only or
    editable. The link in `sowel.json` carries the id of the account it was made under: a link of
    another account is dropped at the load, the file emptied (a reset by an older build, then a new
    setup, must not leave the old token valid).
  - **A factory reset** erases the link with the account. `sowel.json` is emptied. A
    restore leaves the box's own link (the file is not in the archive, so a restore on another box
    never carries the token).
  - **mDNS is left out** of this spec: it needs the ESP-IDF `mdns` component (a managed
    component fetched at build time), whose size and internal RAM are not measured, and the
    address path works (Sowel is given the box's address). A later spec, with its measure.
- **Rejected**: a PBKDF2 hash of the token (the cost per request, no gain on 256 random bits); the
  token in RAM only (a restart would detach); a refusal of the admin's writes in the API (no way
  back without Sowel); the code in a file (a restart ends it); the link in `auth.json` (an older build refuses an
  unknown field and stops at the start after a rollback).
- **Consequence**: an older build never reads `sowel.json`: after a rollback the box works,
  detached. A `sowel.json` that is missing, unreadable or invalid is "not attached", logged, never a
  failure to start. Four Solite-only routes (`docs/sowel-subset.md`).

- **Superseded in part by D125**: the "Attached" bullet (the interface reads only, the API keeps the
  administrator's writes by convention) and "Sowel is the master by convention"; the token is a
  standard session plus its detach.

## D92: Monitoring finishes: Sowel's `/health`, the update events, a supervisor card (spec 065)

- **Date**: 2026-11-29. The user was asleep: the session decided, each point with its reason.
- **Context**: three lines of the inbox since spec 036 (Sowel's `GET /health`, a supervisor card, and
  the update events that D65 listed as missing).
- **Decided**:
  - **`GET /api/v1/health` is Sowel's route with its two answers** (`src/api/routes/health.ts`,
    `docs/technical/api-reference.md`, Health). Public and never 401, a bad token degrades to the
    anonymous answer, as Sowel's. The one integration is `solite` (Sowel lists its integrations by id;
    the box has one). Its status is `connected`, or `error` in safe mode, because that is the one
    state where the engine is stopped. The device counts come from the registry's stored status,
    refreshed first as the device routes do, so a silent device is `offline` as in `GET /devices`.
    The uptime is read from `std::time::Instant` taken when the home is built: the core already
    runs on `std` in both programs, and the wall clock jumps when it is set. The home is built once at
    start, so the count is the program's uptime.
  - **The three `system.update.*` events with Sowel's shapes**, in `EngineEvent`, topic `system`
    (`src/shared/types.ts`). They are emitted by the core's update path, not by the host or the
    firmware: the check (`ReleaseTicket::refresh`) sends `available`, the installation
    (`Updates::run`, the one pipeline of the upload and the pull) sends `progress`, and the two
    entry points (`Updates::install`, `ReleaseTicket::pull`) send `error`, once per failed attempt.
    So the host and the box needed no change, and the firmware is untouched.
  - **No event storm**: `progress` at each 10 % written (ten at most) plus the check and the end,
    so about twelve events per update; `available` once per successful check (paced at 60 s, daily
    when automatic); `error` once per attempt. An event is built only when a client listens, and a
    client's queue is bounded already (256 events, 8 KB). No new collection, no new bound.
  - **`operation: "restart"` is never sent**: the box's restart route has no failure to report
    after its gate, so the type allows it and nothing emits it.
  - **The supervisor card** shows `GET /system/supervisor` (Solite's own, kept as a deviation, D58)
    in Settings, laid out as the Resources card. The Firmware update card reads the events: the
    box's last message beside the elapsed count, its failure text, and the version line read again
    on `available`.
- **Rejected**: emitting from the host and the firmware's update jobs (two places to keep equal,
  one is enough in the core); a progress event per chunk (a thousand a download); the health route
  behind the token (an uptime monitor could not use it, and Sowel's `install.sh` polls it
  anonymously); a health route that answers 503 in safe mode (Sowel's is always 200).
- **Consequence**: `docs/sowel-subset.md` lists the route and the three events, and the Deviations
  table loses none (they are Sowel's names). The interface of a box older than this spec shows no
  progress line and no supervisor card error beyond its generic text. The firmware needs no change; the
  CI builds the same images.

## D93: The recipes' state and log are kept across a restart, in a file of their own, every 10 minutes (spec 066; cadence superseded by D113)

- **Date**: 2026-11-29. The user was asleep: the session decided, each point with its reason.
- **Context**: the roadmap's "recipe logs and state kept across a restart". Sowel keeps both in
  SQLite (`recipe_state`, `recipe_log`) and serves them after a restart; its recipes read `ctx.state`
  again if they want to, but do **not** re-arm timers from it ("the core keeps nothing across a
  restart", `recipe-development.md`).
- **Decided**:
  - **What**: each instance's state text (at most 512 bytes) and its log (the last 20 entries,
    `MAX_LOG_ENTRIES`, kept), in Sowel's JSON. Nothing about timers: QuickJS closures cannot be saved
    and Sowel does not either. The brief's "an expiry in the past fires at once, as Sowel does" is
    not what Sowel does (it leaves the stale key until the recipe rewrites it); here too the script
    reads its own expiry key at `start` (`api.state.get`) and decides.
  - **Where**: `recipe-state.json`, a new array file `[{id, state, log}]`. `recipes.json` is not
    changed: its bytes stay those of every release, and an older release never opens the new file
    (D54), so a rollback cannot stop the box at start. A field in `recipes.json` would have been
    ignored by an older build too, but it would have rewritten the 16 params (up to 32 KB) at every
    log line.
  - **When**: at most every 10 minutes (`RECIPE_STATE_INTERVAL_MS`, the devices' values' scale, D13),
    only when something changed, at once on a stop or a flush; outside D40's 2 s definition delay
    (a log line is not a definition). At most 6 writes an hour, each at most about 111 KB; a power
    cut loses the last 10 minutes of state and log. A failed write is tried again at the next
    interval. Not in the `/backup` archive: it is the run's state, not the home's configuration,
    and the archive's list of files (D54) stays as it is.
  - **How it reads**: tolerantly. A file that is missing, unreadable, over 128 KiB or not an array is
    no state; an entry that is not whole or names no instance is dropped; a state over its bound or not
    an object is dropped; the log is cut to 20 entries of 200 bytes; the log ids go on after the
    highest read (clamped, so a hostile id cannot overflow the counter). The start never stops for it.
  - **How the script gets it**: a defaulted `Recipe::start_with_state` in the SDK (other recipes
    unchanged); the shim loads the keys into `api.state` before the script's `start` runs, once, at
    the first start after the restart. A later disable/enable or update starts empty, as before.
  - **The cap holds at save** (review of 066): the 128 KiB is counted on the written text, escapes
    included (a 200-byte line of quotes is 400 bytes); while it would be over, the oldest log lines
    of all instances go (in RAM too), so the file is never written over the cap. The storages
    check the file's size before reading it whole (`Storage::read_capped`: the host's and the
    firmware's), so an oversized file is never loaded.
  - **One entry per id**: an id seen twice in the file keeps its last entry, so the 20-line bound holds.
  - **D39's budget**: every boot logs a line, so a `box.sh saves` flush writes one file more when
    an instance exists (devices, zones, equipments, recipes and `recipe-state.json`: 5 at most):
    the budgets of B4, B7, B10 and B11 in `box-session.sh` are one higher.
  - **A rollback then a new upgrade** reads the `recipe-state.json` left before the rollback (an
    older release does not touch it): the state and log of that moment come back.
- **Memory**: the file is read once at the start (text and raw array, at most 2 x 128 KB, freed when
  the start ends), before any script or request; the 1 MiB ceiling is not raised.

## D94: The last 24 hours of the numeric data, in RAM: 8 series of half-hour means (spec 067)

- **Date**: 2026-11-29. The user was asleep: the session decided, each point with its reason.
- **Context**: the roadmap's "24 h history (bounded by constants)". Sowel keeps its history in
  InfluxDB and serves it on `/history` (`src/api/routes/history.ts`, `src/history/history-query.ts`).
  The box's engine worst case sat 4.5 KB under the 1 MiB ceiling, which is not raised (D23).
- **Choice**: the numeric data of the categories `temperature`, `humidity`, `pressure`,
  `luminosity`, `power`, `current` and the aliases `setpoint` and `power` (Sowel's defaults ON that the
  box has, without the cumulative `energy` and the slow `battery`, `voltage`, `shutter_position`)
  are recorded as the **mean of each half hour**, in a ring of 48 buckets (24 hours), for **8
  series** at most (`MAX_HISTORY_SERIES`, `MAX_HISTORY_BUCKETS`): a series packed in about 230 bytes (48
  `f32` means in a ring), about 1.9 KB in the worst case, the first 8 (equipment, alias) to report keep their place, stale ones are
  dropped when a place is wanted. Three of Sowel's routes are served in Sowel's shapes (the aliases
  of an equipment, the 24 h sparkline, the series with `from`, `to`, `aggregation`); `status`,
  `retention`, `bindings`, the `PUT` flag and the zone sparkline are not.
- **Why 30 minutes and the mean**: Sowel's sparkline is `aggregateWindow(every: 30m, fn: mean)`, 48
  points: the box's bucket is exactly it. Min and max per bucket would double the bytes (and keeping them is not affordable); the min
  and max of an hour or a day are those of its half-hour means.
- **Deviations from Sowel, written**: (1) `aggregation=raw` (and `auto` up to 6 h) answers the
  half-hour buckets, with `resolution: "raw"`: Sowel's raw is every reading, the box keeps none;
  (2) a `1h` or `1d` point's `value` is the mean of the half-hour means, its `min` and `max` are
  those of the means, not of the readings; (3) days are UTC, not the server's zone; (4) booleans
  and texts are not recorded, an alias with no series answers an empty list, as Sowel does for an
  unrecorded one.
- **RAM only**: a 4 KB file every half hour is 48 flash writes a day (D39) and a loader and a
  repair for a chart that fills again within a day; spec 066's state, which cannot be rebuilt, is
  written every 10 minutes. A restart empties the chart. To revisit if it is a nuisance.
- **The interface**: Sowel's `Sparkline` (pure SVG, 60 lines) unchanged in the equipment page's
  Values card; no chart library (recharts is far over the 170 KB first-load budget).
- **Memory**: the worst case counts the 8 full series (16 wanted, 50 half hours of reports):
  1,046,882 bytes against 1,048,576, **1.7 KB left** (a first version with 8-byte buckets and
  an `f64` sum left 1.6 KB, so the series were packed; the fixture's nine `temperature` devices
  have the catalog's short key, which saves about 600 bytes, added back by a 1 KB ballast so the
  worst case is never lighter than before). The next feature that needs memory in the
  worst case must free some first.


## D95: Settings as Sowel's: two tabs, the version badge and the update overlay, the Resources as four bars (spec 068)

- **Date**: 2026-11-29. The user asked for it and approved a mock-up the same day.
- **Context**: Settings mixed every card on one page and drifted from Sowel's (tabs, badges, the
  update's UX); the Resources card was too technical to read.
- **Choice**: Sowel's tab bar and `?tab=` with two tabs only, General and System; Sowel's version
  badge, update pill, sidebar dot, confirmation and full-screen update overlay, ported through
  `preact/compat`; the Backup on its own page `#/backup`.
- **Divergences from Sowel**: a System tab of Solite's own (Resources, Health, Updates, Restart and
  reset; Sowel has none); the Resources as four bars in % (green below 70, orange up to 85, red
  above) with a summary badge and the detail one click away; the overlay opens at the click because
  the box's update request blocks until the image is installed; a restart overlay and its strings;
  `minVersion` (Sowel has none); an "Up to date" line after a check; the failure text shown to
  everyone (one account, no roles); `internal.total` and `runtime.recipes` in `/system/resources`
  (Solite's route; the total is read once from ESP-IDF, nothing stored, the memory worst case does
  not change).
- **Out**: Sowel's Account, Energy, Solar and Administration tabs, its local backups, its RestartToast
  and its UpdatesSheet: the box lacks what they serve.
- **Superseded in part** by D100 (spec 073): the tabs, the Settings page and the dot on its icon.
- **Texts**: no middle dot and no em dash in these pages (a test checks the messages).


## D96: The zone page as Sowel's: two columns, the rows with their controls, the zone tree (spec 069)

- **Date**: 2026-11-29. The user asked for it: the same UI and UX as Sowel everywhere it can be.
- **Context**: the room's page was one column, its rows had no control for a dimmable light, a
  switch, a shutter or a thermostat although the box serves their orders, only the name was a
  link, and the zone tree was flat.
- **Choice**: Sowel's `HomePage` layout (header, pills, `1.5fr / 1fr` columns, the "+" in the
  Equipments panel, its empty states), Sowel's `CompactEquipmentCard` and its row parts (stretched
  link, readings that give way, controls that never go), `ShutterControl`, `ThermostatCard`,
  `SetpointStepper` and `SidebarZoneTree`, ported through `preact/compat`; sliders send on release
  and the setpoint stepper after Sowel's pause between clicks, as Sowel's hooks do.
- **Divergences from Sowel**: the rows are cut to the box's types (no door, gate, awning, pool
  cover or the others); the thermostat has no power button (`toggle_power` is not served, spec
  051) and no mode selector or extras; the text of a refused order stays under the row for 5 s
  (the box answers with a reason Sowel's engine has not); the links are hash links (D19); the
  zone commands, the modes, the Activity panel and the pills' sparkline are not there (the box
  has no zone orders, mode impacts, activity feed or zone history); the Recipes panel is
  Solite's until spec 070; a power reading is judged by a reduced rule (offline, missing, older
  than its binding's freshness budget or ten minutes) in place of Sowel's backend module
  `shared/reading-freshness`; a disabled equipment is no longer dimmed, as Sowel's; no low-battery
  alert feed (a sensor's battery shows from its own binding); the middle dots and em dashes of
  these pages are replaced by commas or an empty cell (Sowel issue #1343); the Resources' internal
  RAM bar is coloured by its free RAM against the 64 KB floor (green from 80 KB, orange from
  64 KB, red under), not by its % (Wi-Fi, the radio and the system hold about 74 % of it at rest).
- **Budget**: the first load went from about 90 KB to 100 KB gzip (budget 170 KB, lazy split above
  110 KB); no lazy chunk.

## D97: A zone's recipes as Sowel's: the Behaviours panel, the groups, the settings dialog (spec 070)

- **Date**: 2026-11-29. The user asked for it: the same UI and UX as Sowel everywhere it can be.
- **Context**: the room's Recipes panel was Solite's own (spec 024): a panel of its own with no
  group, no alarm, no summary, no cycle pill, the settings and the add form as Solite's forms, a
  plain list for the picker, and the journal inline on a phone.
- **Choice**: Sowel's `ZoneRecipesSection` in a Behaviours panel (its Recipes slice), the rows
  (`RecipeInstanceRow`, `RecipeGroup`, `RecipeIconTile`, the second line of `recipe-rows`, the
  cycle pills of `recipe-cycle`), the journal in `BottomSheet` on a phone (`useIsMobile`), the
  settings (`RecipeSettings`: a dialog, a full page on a phone) with `DuplicateRecipeModal` and
  Delete, `RecipePickerPopover` filtered by what the room's own equipments can serve
  (`matchesEquipmentType`), `AddRecipeForm` in a dialog; ported through `preact/compat`. The
  fields inside the dialogs stay Solite's `RecipeForm` (spec 060).
- **Divergences from Sowel**: the "Recipe not installed" row and the "No recipe is installed"
  line stay (the box installs its recipes, Sowel ships them); no Modes slice in the panel until
  spec 071 (it came: D98), and no Activity panel; every user is treated as an administrator (the box has one
  account); the recipe icons are the two Solite knows (a lightbulb and the chef hat), not Sowel's
  closed set of twenty; the settings keep Solite's form (no rail of sections, no changed-field
  marks) and the picker does not hide a recipe whose only light another instance drives (Sowel's
  `usedLightIds`; the spec asks for the equipments the room holds only); Duplicate leaves an equipment slot the target room cannot
  fill empty (Sowel keeps the source's equipment) and lets the box refuse a required one; the
  texts have no middle dot or em dash.
- **Budget**: the first load went from 100.4 KB to 105.2 KB gzip (budget 170 KB, lazy split above
  110 KB); no lazy chunk.

## D98: A zone's modes: Sowel's impacts, kept in a file and never held in RAM (spec 071)

- **Date**: 2026-11-29. The user asked for it: the Modes slice of the zone's Behaviours panel as
  Sowel's, which needs what a mode does in a zone when it turns on.
- **Context**: a mode was a name and a flag (spec 061); the worst case had 1.7 KB left under the
  1 MiB ceiling, which is not raised, so a table of impacts in RAM did not fit.
- **Choice**: Sowel's `ZoneModeImpact` and its four routes; the impacts live in `mode-impacts.json`
  (a JSON array of at most 32 impacts, 8 actions each, 8 KiB) and a route or an activation reads
  the file (its size first), works and drops it; an impact's actions stay the JSON text they were
  written as, parsed only for the impact that is set or run. The core does no I/O: `Home` keeps a
  handle on the program's `Storage` (`set_impact_storage`, as it keeps the script files' reader),
  and writes in the request's own call, in chunks of one impact, refused while a backup reads the
  files. On the box every call of that handle (`firmware/src/storage.rs::JobStorage`) runs
  `FatStorage`'s on a thread started for it, its stack in internal RAM (`job_thread::run`, as the
  backup, D59): the API workers' and the `script` thread's stacks are in PSRAM (D83) and a flash
  access from there is refused. The core asks through `Storage` (`read_capped`, `write`, `remove`
  only; a test double refuses any other call) and does not know where the call runs; a write
  collects its chunks (8 KiB at most) before the thread writes them. Orphan impacts (the mode or
  the zone is gone, the file could not be written then) are ignored on every read and dropped at
  the next write; the factory reset deletes the file. Turning a mode on switches its group's others off, runs its impacts, then sends
  `mode.activated`; an order goes through the equipment route's validation and the core's own
  queue; turning off or on again runs nothing. The file is in the backup (nine files, D54: an
  older release refuses an archive that holds it).
- **Divergences from Sowel**: the bounds (400 for more than 8 actions or a value over 256 bytes,
  409 `Mode impacts are full` for a 33rd pair or a file past 8 KiB), a `PUT` on an existing pair
  keeps its `id`, an order's source is not recorded (the box has the recipe source only), the file
  is written in the request's call and not by the saver (so `saves hold` does not hold it), no
  existence check of an equipment or an instance at `PUT` (skipped when run, as Sowel's).
- **Memory**: the worst case did not move (1,046,882 bytes): the test fills the file to its cap on
  the disk and reads, lists, replaces, refuses and runs it with everything else alive.

## D100: The menu, Administration and Settings as Sowel's v1.92.0, without My account (spec 073)

- **Date**: 2026-11-29. The user asked for it (Sowel spec 220, issue #1345).
- **Context**: Sowel split its menu: the daily pages on top (Home with the zone tree, Modes), an
  Administration block in four captioned groups, and "My account" for what concerns the person.
  Solite's sidebar still held Settings and Modes in Administration, and its Settings page had two
  tabs (spec 068, D95).
- **Choice**: Sowel's `Sidebar` and `ADMIN_NAV_GROUPS` with the box's items (Property, Connections,
  System); Home heading the tree and Modes out of Administration; the Settings page and its tabs
  removed, each card on its page (Property, Sowel, Version, Resources, Backup); Sowel's dot rules
  (Version item, Administration title) and the pill linking to Version; `#/settings` lands on
  Property, `?tab=system` on Version.
- **Divergences from Sowel**: no My account entry and no Settings page (one account, no profile,
  no preferences, no push, no password change, no two-factor, no API token; Log out stays at the
  bottom); no Energy group and none of the pages of features the box lacks (Calendar,
  Integrations, MQTT and notification publishers, Users, Logs); Solite's own items in Sowel's groups
  (Discovery and Sowel under Connections, Resources under System); the Factory reset on the Backup
  page, and the Restart, the manifest address and the signed file on the Version page (Sowel's holds
  the version card only); no collapsed sidebar (Solite has none), so the Administration title does
  not link to Property.
- **Texts**: no middle dot and no em dash (a test checks the messages).
## D99: A zone's orders served, sent one at a time (spec 072)

- **Date**: 2026-11-29. The user asked for it: the same UI and UX as Sowel everywhere it can be.
- **Context**: Sowel's zone page has a Global commands toolbar that calls `POST
  /zones/:id/orders/:orderKey`. D38 left zone orders out; the box's order path validates under the
  home's lock, queues at most `MAX_ORDERS` (2) orders of the API and waits for the radio's answer
  without the lock.
- **Choice**: the route and its keys as Sowel's `ZONE_ORDERS` and `executeZoneOrder`, answering
  `{executed, errors}`; the targets listed under the lock (the zone and every zone under it, each
  enabled equipment of the key's types, its bindings of the key's category: every alias for the
  lights' on and off, the first otherwise), then each sent as an equipment's order is, one at a time:
  the home's lock taken only to prepare and queue it, released while its answer is awaited. The
  toolbar is Sowel's `ZoneCommands`, a failure silent as Sowel's.
- **Divergences from Sowel**: the orders go one after the other (Sowel's run in turn too, but the
  box's queue holds two), at most 32 per request (the extra ones count in `errors`) and 30 s for the
  whole request (an order not sent by then counts in `errors`); an alias is sent once, so a
  two-device equipment under one alias counts one; the keys of types the box lacks (`allAwnings*`,
  `allThermostatsPowerOn|Off`, `allHeatersMode`) are accepted and reach nothing, so a heater mode is
  checked and sent to no one; the toolbar has no heaters' mode menu.
- **Supersedes**: D38's "no zone orders", for the route.
- **Busy queue and workers** (the review, 2026-11-29): a target that meets a full queue (another
  request's order holds a slot) is tried again every 50 ms for up to 1.5 s within the deadline, so
  two clients' commands do not count each other as failures. The wait runs on the HTTP worker that
  took the request (the script thread only builds the ticket): a zone order holds one of the four
  workers for its time, about a second for a room of a few lights, 30 s at worst; accepted.


## D101: The roadmap is one page, `docs/roadmap.html`, pushed to `main` directly

- **Date**: 2026-11-29. The user asked for it: `roadmap.md` was updated and `roadmap.html` was not (the local users milestone had no row on the page), and a second file doubled the upkeep.
- **Context**: `docs/roadmap.md` (621 lines) held the working roadmap, the inbox and a log; `docs/roadmap.html` (191 lines) held the table for users. Most of the Markdown was history (the log, the finished milestones E and J, the tables of what was done), which git keeps.
- **Choice**: `docs/roadmap.html` is the only roadmap. The table for users stays on top; below it, the work notes as `<details>` sections: the later milestones in detail, the design of the link with Sowel, the inbox, the Sowel issues to open, the tests to run with the box in hand. No log and no `roadmap.md` (their history is in git). The skills `solite-roadmap` and `solite-feature`, `CLAUDE.md`, `README.md`, the spec reviewer and `scripts/check-docs.sh` name the page.
- **Git**: the page is committed on `main` and pushed directly when it is the only file changed: no branch, no pull request. The commit hook no longer asks on `main` in that case, and the CI ignores a push that touches only this file (`paths-ignore` in `ci.yml`), because a page builds nothing. `pages.yml` still deploys it on every such push. Anything else on `main` keeps its rules (a branch, a pull request, the user's yes).
- **Supersedes**: the earlier decisions that name `docs/roadmap.md` stay as written: they record what was true then.

## D102: The CI by what each check protects: QEMU in its own job, the test binaries side by side (spec 074, amends D87 and D34)

- **Date**: 2026-11-29. The user asked for it ("ras le bol" of 13 to 17.5 minute pull requests).
- **Context**: two read-only audits of the CI (logs of 9 and of 312 runs). The tests are not too
  many: 89 of 115 Rust test binaries take under a second, the 726 interface tests 36 s, the 4 real
  faults caught were caught by fast tests. The time went to the engine's run in QEMU (350 to 524 s,
  computing) after the five firmware builds in one job, to the ~115 test binaries run one after
  another (467 s, 75 % of it in 7 binaries that wait), and to `scope.sh` choosing badly: an
  interface change built five firmware images, a release change ran QEMU, while a change of the
  engine, the zones, the devices or the home (but its saves) never ran QEMU on a pull request,
  with 16 KB of margin on the script phase's heap gate (D88). The Actions caches held 10.96 GB, over
  GitHub's 10 GB.
- **Choice**:
  - **Four groups and four jobs**: `rust`, `ui`, `firmware`, and `qemu` (the engine's run in QEMU,
    which builds its own `sim,scripts` image). The full run on the Mac is unchanged, QEMU last.
  - **`scope.sh` prints four lines** (`groups`, `level`, `images`, `tools`) from a table of paths
    (spec 074 R3). QEMU runs on a pull request whenever its group is touched, whatever the level:
    the whole core and simulator (sources and manifests), the firmware, the dependencies, the script
    recipes, the memory tests, the verdict's own scripts and `ci.yml`. The level decides the slow
    Rust tests only (D34's list, D87's paths). `images` builds what the change can alter: `all`
    (the five images with the firmware's clippy) for the firmware, the dependencies and the
    verdict's scripts; `code` (box, measuring, radio, no firmware clippy) for the core, the
    simulator, the SDK and the recipes; `radio` alone for the interface; none for the interface's
    tests. The tests of the box's shell scripts (`box_script`, `box_session_script`,
    `demo_script`, `measure_script`) run on a pull request only when those scripts change.
  - **Release files** (`release/`, `scripts/release.sh`, `release.yml`) run their Rust tests in
    full, slow ones included, but neither QEMU nor the images: no image a pull request builds
    carries anything of them; the release workflow builds its own from the tag. The user approved
    it (2026-11-29).
  - **The Rust test binaries three at a time** (`scripts/lib/rust-tests.sh`), each from its
    package's folder, the longest first; not cargo-nextest, which runs a process per test and
    breaks the per-file preparations of `serve.rs`, `ws.rs` and `update.rs` (D34).
  - **Caches saved on `main` only** (the Rust caches, the ESP-IDF download); the toolchain and
    QEMU caches keep their save on a miss.
  - **A failed job cancels a pull request's run**; on `main` and at night every job runs to its end.
- **Lost**: on a pull request that changes the core but not `firmware/`, the firmware's clippy does
  not run: a core change that only makes a firmware warning shows on `main` and every night. A core
  change at the normal level now waits for QEMU (about 9 to 12 minutes instead of 7).
- **Amends**: D87's "critical ... the touched groups in full, QEMU included" (QEMU now follows its
  own group) and its release and CI paths; D34's "QEMU in the firmware job".

## D103: QEMU's data partition made on the host, the four-instance replays merged and gated (spec 076)

- **Date**: 2026-11-29. The user asked for the shortest QEMU run ("lot B", full autonomy).
- **Context**: after D102 the CI's qemu job set a critical pull request's time (10.5 of 10.6 min).
  Of its 421 s of emulation, 124 s went to formatting the blank data partition and writing the
  realistic home's five files to the emulator's slow flash, before any measure; and two replays
  (four `motion-light` instances, then a 32 KB script with four) took about 40 s each, the first
  read by no check (161.5 KB of the 224 KB share).
- **Choice**: `scripts/qemu.sh` makes the sim image's data partition on the host with ESP-IDF's
  `wl_fatfsgen.py` from the firmware's `SEED` files and merges it into the flash image; the
  firmware, unchanged, mounts it and seeds nothing, and the run fails if the log shows a format or
  a seed. The script phase plays the four `motion-light` instances and the 32 KB script's four in
  one replay (each share is its own recipe's, D88), and `qemu.sh` holds the four instances' peak
  under the script memory limit. The box's image (`--box`) keeps its blank partition: it checks the
  first boot. Measured on the Mac: the engine's and the scripts' figures unchanged to the byte.
- **Rejected**: a faster scenario for the replays (the peaks could fall: not without proof); the
  engine study out of the image (about 5 s, for a feature flag).
## D104: The dashboard as Sowel's: equipment and zone tiles, the widgets in a file never held in RAM (spec 075)

- **Date**: 2026-11-29. The user asked for it: Sowel's home page, "strictly Sowel's, no more",
  only for the equipments the box serves, the zone tiles in, no recipe tile, the edit mode as
  Sowel's.
- **Context**: the box had no overview (its home was the first room's page); the engine's worst
  case had 1.7 KB left under the 1 MiB ceiling (D23), which is not raised.
- **Choice**: Sowel's `DashboardWidget` and its five routes (`src/api/routes/dashboard.ts`, Sowel
  commit `e706a146`), the page and its components ported from Sowel's `DashboardPage.tsx` and
  `components/dashboard/` with their classes, cut to the eight types with rules and the four
  families Sowel's route accepts (`lights`, `shutters`, `heating`, `sensors`). The widgets live in
  `dashboard-widgets.json` and go through the impacts' storage handle (D98): read on demand, never
  held, on the box from a thread whose stack is in internal RAM. The edit mode (with Sowel's
  `@dnd-kit` for drag and drop), the Add window and the phone's sheet are a lazy chunk.
- **Divergences from Sowel**: at most 16 widgets and a 4 KiB file (409 `Dashboard is full`), a
  label of 64 characters, an icon of 32, 8 shown values of 32 characters (400); an equipment of a
  type without rules is refused (400 `Equipment type not supported on the dashboard`; Sowel pins
  any type but `display`); a recipe widget is never stored (no recipe of the box declares a
  `tile`, so Sowel's own answers, 400, are the only ones; Sowel hides the Recipe tab in that
  case too); no timed tile. Unknown body fields are ignored, as Sowel's, unlike Solite's other
  routes.
- **Attached to Sowel**: the guard stays in the interface's client (D91): the widget writes were
  already refused there; the zone orders join the writes it allows, as the equipment orders (they
  had been refused since spec 072, against the living spec).
- **Memory**: the worst case went from 1,046,882 to 1,047,343 bytes (1,233 under the ceiling)
  with the file at its cap; with the impacts' 32 and 8 KiB it read 1,052,382, over it, hence 16
  and 4 KiB.
- **Not done**: a live event for widget changes (Sowel has none); recipe tiles, timed tiles and
  unserved types wait in the roadmap's inbox.

- **Superseded in part by D125**: the "Attached to Sowel" bullet (the guard stays in the client).

## D105: Local users as Sowel's: two roles, the first account fixed, the others in a file never held in RAM (spec 077)

- **Date**: 2026-11-29. The user asked for it (roadmap milestone U, placed right after the
  dashboard), "strictly Sowel's", decided in autonomy while the user was away.
- **Context**: the box had one account, its administrator (D47 to D49); a family needs several
  people who operate the home without changing it. The engine's worst case had 1,233 bytes left
  under the 1 MiB ceiling (D23, D103).
- **Choice**: Sowel's `User` and its two roles (`admin`, `standard`, Sowel's names on the wire),
  Sowel's allow-list of a standard user's writes (`STANDARD_WRITE_ALLOWLIST` cut to the routes the
  box serves) and its `Admin access required`, Sowel's `/users` and `/me` routes, and Sowel
  v1.92.0's Users page and My account (Profile, Security). The first account stays in `auth.json`,
  unchanged in shape (a rollback reads it), always an administrator: the way back, and the
  account the link with Sowel is bound to (D91). The other accounts are in `users.json`, bound to
  the first account's id, read on demand through the impacts' storage handle (D98) and never held;
  sessions carry their account's id and role, so a request never reads the file, and a change of
  role or `enabled`, a deletion or a password change closes that account's sessions and its open
  live connections (4001 within a second, as v1.92.0's `onSessionsRevoked`; the live hub notes
  the account of each client at its handshake, as it notes Sowel's token for a detach). The login's
  third phase refuses an account whose password record changed while it hashed, and a password
  change refuses an account disabled meanwhile (401).
- **Divergences from Sowel**: at most 8 accounts and a 4 KiB file (409 `Too many users`; 7 accounts
  of ordinary names fit, 7 at the longest names may not); the first account cannot be demoted,
  disabled or deleted (400 `Cannot change the first account`); `Account disabled` is answered
  after the password is checked (Sowel answers it first, which tells a stranger the name exists);
  passwords of 8 to 128 characters (Sowel's 6); preferences limited to `language`; the box's own
  administration reads (`/system/resources`, `/system/supervisor`, the permit-join `GET`) are for
  administrators, `/system/sowel` stays open so everyone sees the link's banner; a corrupt
  `users.json`, or one past its read cap, refuses the `/users` writes rather than being
  overwritten, and its parser ignores unknown fields (a rollback from a later release keeps the
  accounts; the next write drops those fields); the `PUT /users/:id`, `/me`, `/me/preferences`
  and `/me/password` writes answer 409 `Users file is full` when the file would pass 4 KiB; `lastLoginAt` of every
  account is kept in RAM since the start, never written (D47's flash budget); the 8 sessions are
  shared by every account (memory).
- **What a standard user sees** is Sowel's, with no divergence: on a desktop no Administration
  block, in the phone's drawer Topology and Equipments as plain links, the Topology page
  unchanged, the update failure's reason for administrators only.
- **Not done**: a password reset by an administrator (Sowel has none: delete the account and make
  it again; the factory reset stays the last resort for the first account); Sowel's notifications,
  two-factor authentication, API tokens and shared access; the language picker, the next feature
  (its route `PUT /me/preferences` is served here).
- **Attached to Sowel**: the interface's client also lets `/me`, `/me/preferences` and
  `/me/password` through (a person's own account is not the home's configuration); the API keeps
  every administrator's writes (D91).
- **Memory, freed**: the worst case read 1,049,605 bytes with the accounts counted (1,029 over the
  ceiling); the aggregation's `Index` (data by id, rebuilt on every recompute and on `GET
  /zones/aggregation`) is now sized once instead of growing by doubling, which held two tables
  at once: 4,104 bytes freed, 1,045,501 bytes, 3,075 under the ceiling (not raised).

- **Superseded in part by D125**: the "Attached to Sowel" bullet (the client lets `/me` through).

## D106: The language picker as Sowel's: the theme kept in the browser, the language applied at login (spec 078)

- **Date**: 2026-11-30. The user asked for it (roadmap, after the local users): "each person picks
  French or English in their settings, exactly as in Sowel; the choice follows them from one
  browser to another."
- **Context**: Sowel v1.92.0's `PreferencesSection` (My account, Profile) sets the language and
  the theme and sends both to `PUT /me/preferences`; Sowel keeps the theme in the account but
  applies it from the browser's `sowel_theme`, and applies the language from the browser too.
- **Choice**: the card is ported unchanged, with its eight keys, in French and English. The
  language is kept in the account (spec 077's field: the first account's in `auth.json`, the
  others' in `users.json`) and the interface applies it at login, at setup and at the first
  refresh of a page load, storing it in `solite_language`: so it follows the person. The later
  refreshes (every 15 minutes) apply nothing, so a choice whose request failed is not reverted
  until the next reload or login (which applies the account's language).
  The theme stays in the browser (`sowel_theme`, applied at start by `main.tsx`, Sowel's line);
  `PUT /me/preferences` accepts `theme` and ignores it.
- **Why the theme is not kept in the account**: it would need a new field in the first account,
  whose `auth.json` an older image must still read (D54: a release reads what its successor
  wrote, and an update that fails rolls back to an image that knows no new field); and Sowel does
  not apply it from the account either.
- **Divergences from Sowel**: the theme is accepted and not kept; the language is applied at
  login (Sowel applies it from the browser only); a failed preferences request is caught (Sowel's
  click leaves an unhandled rejection), shows nothing and the choice stays in this browser until the next reload or login.
- **Cost**: 0.8 KB gzip in the first load; no memory (nothing new is stored).

## D107: The dependencies audited on every run, Dependabot with a two-week wait, every action pinned by hash (spec 079, amends D102)

- **Date**: 2026-11-30. Increment K1 of milestone K, from `inputs/note-durcissement-ci.md`; built
  in autonomy, the user's review afterwards.
- **Context**: Solite publishes a signed firmware others flash, and its CI checked no dependency
  for a known flaw; 27 action references followed a moving tag (`@v4`), `release.yml` included,
  which runs with the signing key. A first audit found two advisories, neither reachable by
  Solite.
- **Choice**: an `audit` group of `validate.sh` (`--only audit`): cargo-deny on both Rust trees
  with one `deny.toml` (advisories, unmaintained and unsound crates transitive included, yanked
  versions; licences compatible with AGPL-3.0-only; no `*` version; crates.io only), then
  `npm audit --audit-level=high` in the three npm folders, development packages included. It runs
  alone, whatever the change and the other options, and in a fifth CI job on every event (D102's
  four groups and jobs are unchanged): it reads online databases, so it is no part of the other
  runs, and its failure cancels no other job; a red audit blocks the merge. cargo-deny is the
  release archive, its version and SHA-256 written once in `ci.yml` and checked before it runs.
  An advisory Solite cannot reach is ignored in `deny.toml` with its reason (RUSTSEC-2026-0620,
  the AVX-512 backend of `curve25519-dalek`; RUSTSEC-2026-0543, `chrono` at build time only).
  Dependabot watches the two Rust trees, the three npm folders and the actions weekly, with a
  14-day cooldown: a tool or version is taken two weeks after its release (cargo-deny 0.21.0 for
  that reason); security updates have no wait. Every action is pinned by its commit hash, a test
  refusing any other form. `SECURITY.md` names GitHub's private vulnerability reporting as the
  channel, and the code review gets a security list.
- **Rejected**: `taiki-e/install-action` to install cargo-deny (one third-party action more, with
  the runner's token); the audit in the full run (it would make the verdict depend on the network);
  `curve25519-dalek` 5.1.0 at once (one day old, for a backend Solite never selects: Dependabot's
  security update brings it); Renovate (an app to install); allowing wildcards rather than marking
  Solite's crates `publish = false`.

## D108: The engine's load meter: a `load:` line of its own, maxima since boot, the stretch away from the radio (spec 080)

2026-11-30. The engine's loop measures, since boot, its longest wait for the home lock, its
longest hold of it, its longest stretch between two reads of the radio and its longest save, and
the box logs them in a `load:` line right after each `heap:` line (the QEMU image and the host once
at the end of a run). A line of its own, not fields added to `heap:`: that line has five parsers
(`scripts/lib/firmware.sh`, `scripts/box-session.sh`, tests) and none moves. Maxima since boot, as
the `heap:` line's `(min ...)`: a baseline is the worst seen; the means come from the Mac's
`lock_time` tests. "Away from the radio" rather than a whole turn: a turn includes the radio's read
and its timeout, idle time; what K4 to K6 must shorten is the time the loop reads nothing. Four
`AtomicU32` of microseconds (the ESP32 has no 64-bit atomics), saturating at 71 minutes. No burst
against the box (D39): the 16-instance burst runs on the Mac.

## D109: Every permanent thread watched by liveness counters, limits in ticks, proved on the box (spec 081, amends D58; a sixth reason `api-stuck`: amended by D124)

2026-11-30. Besides the engine (D58's task watchdog), the radio image watches its `script`,
`recipe`, `live` and HTTP worker threads by a beat counter and a count of the work waiting for
each, and its HTTP server by a call of its own `GET /api/v1/health` over `127.0.0.1` every 30 s
from a `health` thread (6 KB in PSRAM). The supervisor's one-second tick restarts the box when a
thread has work waiting and no beat for its limit (script 300, recipe 900, live 120, workers 120
ticks, the workers counted only when all four slots are taken and no script or recipe job is
pending), or when the health call fails 4 times in a row after a first success. Five reasons,
codes 11 to 15 (`script-stuck`, `recipe-stuck`, `live-stuck`, `workers-stuck`, `server-stuck`),
counted toward the safe mode; no save before the restart (the stuck thread may hold the home lock).
A task watchdog per thread was refused: a thread idle on its queue would trip it. Limits in ticks,
not in time: a late tick (an update chunk on the `ota` thread) counts once. The roadmap's "done
when, in QEMU" is replaced by a proof on the box with a `watch-hooks` image flashed by USB (the
QEMU image has neither these threads, nor the supervisor, nor a network); the feature is refused
in release builds by `crates/host/tests/release_workflow.rs`. The `ota` thread, which hosts the
tick, stays unwatched (roadmap inbox).

## D110: The devices' readings in a file of their own, `devices.json` only at a definition change (spec 082, replaces the write cadence of D13 and D40; cadence superseded by D113)

2026-12-01. The devices' readings (status, last seen, `updatedAt`, each data's value and times) are
written to `device-values.json` every 10 minutes and at a stop or a flush; `devices.json` is
written when a definition changes (after D40's 2 s coalesce) and at a stop or a flush only when one
is unsaved. A write of `devices.json` counts as a write of the readings (it carries them). At boot
the readings' file is applied over `devices.json`, the newer winning per device (`lastSeen` then
`updatedAt`) and per data (`lastUpdated`); a file that cannot be read is ignored, never stops the
boot. Why: the readings changed every 10 minutes, so the whole 98 KB file was rewritten for them
(3.8 s on the box, the radio deaf meanwhile); the readings' file is about 7 % of it (6.9 KB of
94.6 KB in the realistic home). `devices.json` keeps its full format, readings included, so a
rollback (D54) reads a whole home, with readings as old as its last definition change (stale until
the radio speaks). The readings' file stays out of the backup, as `recipe-state.json` (D93), and a
restore removes it so the replaced home's readings never apply to the restored one. A restore
marker written by this build (a `remove device-values.json` line, 11 steps for a full archive) is
refused by an older release: only reachable when the restart that applies a restore boots an older
image (an unconfirmed update rolled back at that very restart); the current home then stays.

## D111: On the box the saves run on a `saver` thread, before the recipes leave the home lock (spec 083; the recipes have left it: D124)

2026-12-01. The periodic saves of the radio image run on a `saver` thread of their own (12 KB in
internal RAM, the task watchdog's, ticking the shared `Saver` every 200 ms); the engine's loop no
longer waits for them, and the stop, the last rung and the radio ladder save through the same
saver behind its mutex (bounded to 5 s for the last two). Why, and why now: K2 to K4's measures on
the box show that a save costs about 1 s whatever its size (spec 082: write 93 ms, sync 368 ms, the
renames and removal 490 ms), twice every 10 minutes, during which the loop read nothing from the
radio, while the recipes hold the home lock 12.8 ms at the most (spec 080). So step 2 of the task
note (a storage task) comes before its step 1 (the recipes out of the home lock, K6). The host
and the QEMU image keep the saves in their loop. The task watchdog's subscription becomes per task
(it was one flag for the engine thread). A hung `saver` thread restarts the chip as `watchdog`
rather than with a reason of spec 081 (D109): accepted.

## D112: Eleven equipment types with behaviour: water heater, heater (relay wiring), water valve (spec 084, supersedes D43's "eight types" and "water valve counts stay 0")

2026-12-01. `water_heater`, `heater` and `water_valve` get Sowel's binding rules and aliases
(`bindingUtils.ts`), their controls (the heater as Sowel's relay `HeaterControl`: relay on = eco,
off = comfort, an unknown reading assumes nothing) and a dashboard tile; a zone counts its water
valves (`waterValvesTotal`, `waterValvesOpen`, an offline valve not counted, as Sowel's
`accumulateWaterValve`); Sowel's `presence-heater` recipe joins the catalogue. Recognition never
proposes them: they are picked by hand. A named deviation: the heater's pilot wire
(`pilot_wire_mode`, `set_pilot_wire_mode`, its category aliases) is not ported, no device of
Solite produces it yet; `vmc`, the valve's irrigation and flow, and the other 20 types wait for a
real device.

## D113: Save by kind of data: states 10 minutes, measures and recipe state 60 minutes (spec 085)

2026-12-01. `device-values.json` is written 10 minutes after the last write of the readings when a
state changed (a data whose Sowel `type` is not `number`: on/off, contact, presence, an action, a
colour; a device's status), and every 60 minutes when only measures (numbers, `lastSeen`) are
unsaved; a write carries all the readings. `recipe-state.json` is written at most every 60
minutes when changed. Stop, flush, the update, the last rung and the definitions (2 s) are
unchanged; the retry backoff's cap stays 10 minutes. This replaces the cadences of D110 (readings
every 10 minutes) and D93 (recipe state every 10 minutes). Why: on the box a save costs about 1 s
and rewrites about 10 flash sectors, 9 of them the FAT's directory and table whatever the file's
size, and each rewrite of the sector that lists every file risks the whole home on a power cut;
what a sensor reports again by itself (a temperature, a battery level) comes back within the hour,
and no recipe reads its state back at start. A power cut now loses at most 10 minutes of state
changes, 60 minutes of measures and last-seen times, 60 minutes of recipe state and logs. Source:
`inputs/note-sauvegardes.md`, step 1 of the save plan.

## D114: A partition that does not mount is formatted only when blank (spec 087)

2026-12-01. At start the box tries the mount of `/data` three times, 200 ms apart. When it still
fails, the data region of the partition (all of it but the wear-levelling's trailer, 0x11000 bytes
at the end for the box's 0x7E0000 partition) is read raw: all `0xFF` means a partition never
written, formatted (`storage: formatted (blank partition)`); any other byte means the home may be
in it, so the partition is kept, never formatted, nothing else is started (no Wi-Fi, console,
engine or radio, they need the partition) and the serial log says so every 60 seconds with the way
out (backup, then flash; or `erase_flash`). A read error counts as data. Why: the mount's error
code cannot tell a never-written partition from a damaged one, and the wear-levelling writes its
trailer at the first mount attempt, so only the data region tells. Before, any failed mount erased
the devices, the Zigbee keys (the only copy once the network is formed), the recipes and the Wi-Fi
setting. Accepted: a first flash over Sonoff's firmware without an erase is kept (the way-out line
says `erase_flash`); an OTA image just installed then a kept start may roll back to a slot older
than 087, which formats; with both wear-levelling state copies torn, ESP-IDF's mount rewrites a
fresh state before the decision, so on a used box the partition is kept but its old position is
lost (the backup does not hold it). Source: `inputs/note-sauvegardes.md`, step 2 of the save plan.

## D115: The shim's bookkeeping in Rust, the scripts' line lowered by the net saving (spec 088; replaces D88's 896 KB; formula amended by D123)

- **Date**: 2026-12-01 (the user's decision; the figures are those of the build's last measure).
- **Context**: the shim cost about 31 KB in each context after the first in QEMU (Rust-side bytes
  included; 42 KB in the first), with 54 functions. The worst-case PSRAM budget was -54 KB because of
  the scripts' 896 KB ceiling.
- **Choice**:
  - Each instance's handlers, timers and state, `now()`'s fields and time, the argument checks and
    the end of each call are kept in Rust (`book.rs`, `runtime/native.rs`), behind one native
    function per context, `N(handle, generation, callbacks, operation, ...)`. The engine chooses the
    handlers and the timers a call runs, and builds the end of the call itself (no JSON text back
    and forth).
  - A thin JavaScript layer stays in each context: the API objects (methods bound to the instance's
    native function), `Date`, `console`, `recipe()`, the coercions that run the script's own code
    (`String(x)`, `JSON.stringify`, `Number()`: from native code, deeper in the stack, they overflow
    the 16 KB limit in a debug build), `at`'s split, the callbacks by id (never held by Rust), the
    handling of a callback's error and of the rejected promises. 23 functions, against 54.
  - The book is bounded and counted on the scripts' line. New bounds, approved by the user on
    2026-12-01: 32 handlers per instance (`Too many handlers (at most 32)`) and 512 bytes in all for
    an instance's distinct aliases (`Too many alias bytes (at most 512)`; each alias is kept once,
    the text and the state grow by exactly what is added). The aliases were 33 KB of the 52 KB the
    book held at 32 aliases of 64 bytes.
  - Also approved on 2026-12-01: functions keep no line table (`JS_NO_PC2LINE`, vendored
    `rquickjs-sys`); a native call deeper than the script's stack less 1.5 KB fails as a stack
    overflow (the box's 32-bit build; `depth-host` looks over 90 levels for the deepest that fits);
    above 85 % the runtime is collected after a call only when it grew by 8 KB, and always above 90 %.
  - The scripts' line `C = 896 KB - L`, with `L = floor16(min(8 x S, D) - B)` and
    `SHARED_MEMORY_LIMIT = C - B`. Measured (QEMU for S and D, the Mac for B): S = 16,040 B (31,244
    before, 15,204 after), D = 183,392 B (the 8 scripts' runtime: the step-2 baseline 779,064 B
    before, 595,672 B after), G = 128,320 B. B = 36,864 B, measured as spec 088's R7 defines it: the
    engine's peak with the 16 instances at every bound (95,012 B) less the same instances with
    empty books (61,272 B), rounded up to 4 KB. It counts what the engine keeps for them too (their
    state, their listen entries): the conservative reading; the sum of the books' own capacities
    (`Book::heap_bytes`, 27,632 B, 1,728 B an instance) is the unit check. L = floor16(91,456 B =
    89.3 KB) = 80 KB, C = 816 KB, `SHARED_MEMORY_LIMIT` = 780 KB, `BOOK_BYTES` 36 KB. The worst-case
    margin is `L - 54` = +26 KB. The room above the 8 scripts goes from 138,440 B to 203,048 B.
    Before the alias bound, B was 65,536 B and L = 48 KB: the stop rule of the spec fired, and the
    ceiling stayed 896 KB until the alias bound brought B down.
  - Kept in JavaScript, with their measure: `String(x)` and `isWellFormed` of `on`'s alias, `onZone`'s
    alias, `get`'s and `order`'s alias, `stringify` of `order` and `state.set`, `at`'s split and
    `Number()`, `home.equipment(id)`'s coercion, the 400-unit cut of a log line, `toWellFormed`: each
    runs the script's own code (a `toString`, a `toJSON`) and must not run from native code, whose
    frames are deeper (a debug build's 16 KB stack overflowed on them). `toISOString` went to Rust
    (`now().time`, one function less in every context). Two further trims (the slot lookup inlined,
    `stop` merged into `call`) saved 592 B per context in QEMU and were reverted: the engine thread's
    stack fell to 1,872 B, under the gate.
  - A stale API object (its instance stopped, its handle given again; approved by the user,
    2026-12-01): `after`, `every` and `at` answer 0, `cancel` and `state.delete` answer `false`,
    `state.get` answers `undefined`, and nothing the engine keeps changes. Before, the dead object
    answered from its own bookkeeping (a counter, its timers, its state), which the engine no longer
    holds.
  - The engine thread's stack with `depth-host` calling `state.set`, `log` and `now()` at its
    deepest: 1,984 bytes unused at main (under the gate of 2,048), 2,880 after (the frames live
    during a script, `call` and `run_op`, were cut into functions of one job each, and the native
    stack check keeps the native frames off the last 1.5 KB); the `script` thread 7,372 then 8,268.
  - Unchanged: the 224 KB share, 8 recipes, 4 instances, the 160 KB admission room, 200 ms per call,
    300 ms per turn. A call averages 6.9 ms in QEMU (8.2 ms before), the Mac's burst of 16
    instances 911 us (1,514 us before).
- **Why**: the compiled shim cannot be shared between contexts without breaking D88's isolation,
  while native code is in flash once. Each function costs its header, its object and its blocks in
  every context: fewer functions, bound natives instead of closures for what needs no coercion. The
  ceiling had to come down for the saving to show in the budget, and only by the net saving, so the
  room for recipes does not shrink. B is the engine's peak difference, not the books' own bytes, so
  the line is not flattered by what the engine keeps beside them.
- **Alternatives**:
  - **Precompiling the shim or the recipes to bytecode.** QuickJS-ng 0.16.2 copies the headers and the
    bytecode it reads into each context, so nothing is shared. Reading in place
    (`JS_READ_OBJ_ROM_DATA`) is obsolete. The bytecode loader needs `unsafe` in the core (against
    D11) and is not safe against hostile bytecode.
  - The shim compiled once in a shared context (D88 turned that layout down).
  - Callbacks held in Rust as `Persistent` (GC rooting, cycles never freed).
  - One native per operation (one function object and one box per operation per context).
  - Keeping 896 KB (the budget stays negative).

## D116: The readings and the recipes' state in A/B slots of a file kept open (spec 089)

2026-12-01. On the box, `device-values.json` and `recipe-state.json`, the only files written in
steady running (spec 085), are kept in `state.slots`: a file of 528 KB made once, kept open for the
whole run and never synced or closed, of two regions (one per name) of two slots each, written in
turn. A slot holds a 64-byte header (magic, version, region, sequence, length, the payload's CRC-32
and the header's) and the JSON as before; a save writes the payload's sectors after the first, then
the first sector last, into the slot that is not current; the current slot is the valid one with
the higher sequence. FatFS updates a file's directory entry only on a sync or a close and writes
whole aligned sectors straight to the partition, so such a save rewrites no FAT metadata, and a
power cut during it tears at most the slot being written. An old file of the same name is read
first (only an older release or the time before the first slot save writes one) and removed after
the next slot save. The Mac host keeps plain files. Why: each save through `.tmp`, sync and renames
rewrote in place, about 5 times, the one sector holding every file's directory entry: a cut there
loses the whole home (`inputs/note-sauvegardes.md`). Rejected: LittleFS (a reformat, an older
release would format it), a raw partition (a new table, a USB flash of every box), NVS (too small
for 7 KB every 10 minutes), fewer renames (the same exposure). Accepted: the definitions' files keep
their save, exposed only while a person changes the home; a cut between a slot save and the old
file's removal reads the old file once (one cadence older); the wear-levelling layer's own move of
a sector (every 16 erases) stays ESP-IDF's; a rollback to an older release, a restore or a factory
reset made there, then this release again, finds the slots of the replaced home (the older release
removed only its file) and applies them unless that release saved a newer file meanwhile (the load
skips the devices it does not know).

## D117: The box's `energy` is Sowel's Wh delta, the counter is `energy_total`; voltage and power factor are added at the first reading (spec 090)

2026-12-01. On the box `energy` was the meter's counter in kWh, rounded to 10 Wh. In Sowel it is
the Wh used since the previous report (an additive delta its history writer sums) and the counter
is another data, `energy_total` (category `generic`). The box now has both: `energy_total` is the
Metering `0x0702` CurrentSummationDelivered counter in kWh to 3 decimals (1 Wh), and `energy` is the
registry's delta between two counters, with the rules of Sowel's Zigbee2MQTT plugin
(`energy-counter.ts`): the first report ever gives 0 and sets the baseline; a counter that goes back
or a jump above `MAX_DELTA_WH` (10,000 Wh) gives 0, a log line, and the baseline is set again. The
baseline is the saved `energy_total`, so the Wh used while the box was off are credited at the first
report after the start. A device paired before is converted at its first counter report (its kWh
`energy` keeps its id and becomes the Wh `energy`, `energy_total` is added with the old value; a
device already at 8 data has its `energy` turned into `energy_total` in place). The mains voltage
(`voltage`, V, one per device, the mains' winning over a battery's) and the `power_factor` (0 to 1)
are added at the first valid reading, the way `tamper` is (spec 009), because the data are made per
cluster and the answer of a device to each reporting attribute is not plumbed; their reporting, and
the meters' pace, follow half of Sowel's stale windows. The user agreed on 2026-12-01 (spec 086,
"Decided with the user") that the meaning of `energy` changes before anything on Sowel's side reads
the box. Costs: a plug paired before shows its kWh counter as `energy` until its first report after
the update and keeps its old reporting pace and no `voltage` until it is paired again; after a power
cut the first report credits the Wh since the last saved counter, up to 60 minutes of which were
already seen (the measures are saved hourly, D113), which nothing on the box sums yet.
Alternatives: computing the delta in the radio layer (it holds no state across restarts);
converting stored devices at load (no random source for the new data's id, and the readings file is
matched by key); a separate `mains_voltage` data key (Sowel has one `voltage`).

## D118: Twenty equipment types with behaviour: energy meters, appliance, awning, door, gate, pool pump, pool cover (spec 091, supersedes D112's "eleven types" and "the other 20 types wait for a real device")

2026-12-01. Nine more types get Sowel's binding rules, aliases, controls and dashboard tiles:
`energy_meter`, `main_energy_meter`, `energy_production_meter`, `appliance`, `awning`, `door`,
`gate`, `pool_pump`, `pool_cover`. Twenty of Sowel's 31 types have behaviour; the other eleven
(`vmc`, waiting for a two-channel relay definition and the ordered sending of its steps, and ten
that come from a network or a cloud) have none.

- **Decided**: a gate and a pool cover have a **virtual** first data binding (`gate_state`,
  `cover_state`), as Sowel's `buildGateStateBinding` and `buildCoverStateBinding`: built on read,
  never stored or saved, with its own serialised struct (`type` `enum`, empty `deviceId` and
  `deviceDataId`); the stored `DataBinding` and `ValueType` do not change. The virtual binding counts
  as a binding for the status (`status::counts_virtual`, one rule for the API, the zone aggregation
  and the status tracker). A gate's pressed mark follows Sowel's `trackGatePending` exactly: set
  after a successful order on `command`, cleared by any update of a data binding of the gate, an
  `equipment.data.changed` with alias `state` after each; the order runner tells the home through a
  list of finished `command` orders held by the queue (at most `MAX_ORDERS`, the oldest dropped), which
  the home reads at its next turn. A zone counts its doors (`accumulateDoor`: the word, else the
  position). The metering types' energy is not shown (no surface reads `energy`: the tile shows the
  live power), so the spec does not depend on spec 090.
- **Not ported, named in `docs/sowel-subset.md`**: the LoRa `RS*` rule of the gate, the gate's
  confirmation and `invertDirection`, the multi-action gate, `inferBindingCategory`, the appliance's
  job fields and derived state, the pool pump's runtime, `powerTotal`, the electrical staleness
  windows, the energy computed data, and the `awnings` zone tile (Sowel's own route refuses the
  family).
- **Why**: the nine are what a Zigbee box meets in an annex, and each was a type that could be
  created and bound nothing. Sowel's virtual bindings are its way to give a gate an open state
  from a contact; mirroring them keeps the JSON and the recipes' view the same.
- **Alternatives**: giving `ValueType` an `enum` (touches every match on it for two bindings);
  storing the gate state in the binding (a second source of truth); setting the pressed mark in
  the order route (the route is not where the radio's outcome is known: Sowel marks after the
  dispatch succeeded).

## D119: A relay's outputs are `state_l<n>` from the endpoint number (spec 093)

2026-12-01. A relay with two outputs or more (a Sonoff MINI DUO) gets one data and one order per
On/Off endpoint, named as Sowel's Zigbee2MQTT plugin names them, instead of a single `state` that
every endpoint overwrote.

- **Decided**: the other endpoints 1 to 8 are asked for their clusters only when the first
  endpoint has On/Off (a sensor, a remote or an alarm device keeps today's traffic, frame for frame);
  two outputs or more switch to `state_l<n>` (`n` is the endpoint number, constant keys), one keeps
  `state`; at most 4 outputs (`MAX_ORDERS`), their data added first under `MAX_DATA`; only On/Off
  goes per endpoint (metering, level, colour and remotes stay on the first endpoint); an order is
  sent to the endpoint of its key; the route of a multi-output relay stays on its first endpoint, so
  alternating reports never rewrite `devices.json`; the proposal gives one `light_onoff` per output
  (the answer plus `more`); the equipment form gets Sowel's channel picker (radio list), without
  `freeCandidates` and the solar-panel labels; the simulator gets extra endpoints and a `relay-duo`.
- **Not done**: converting an old MINI DUO (it is deleted and paired again); model-specific names;
  per-output metering; Level and Color per endpoint; a relay whose first endpoint has no On/Off.
- **Why**: Sowel's `vmc` (spec 094) and every two-channel relay of an annex need the two outputs as
  two orders of one device; the key from the endpoint number needs no stored mapping and is
  Zigbee2MQTT's name for the usual relays.
- **Alternatives**: a key from the rank of the output (an order's endpoint would need a stored
  list); asking every device's endpoints (more traffic for sleepy devices); a converter of old
  devices (a migration of stored data for one model).

- **Superseded in part by D120**: the waiting of `vmc` for "a two-channel relay definition and the
  ordered sending of its steps" ends there (twenty-one types have behaviour, ten have none).

## D120: A ventilation (`vmc`) with a safe change of speed: the order runner sends an ordered request one command at a time, and every binding of a role must succeed (spec 094, replaces D118's and D112's waiting of `vmc`)

2026-12-01. `vmc` gets Sowel's binding rule (spec 153): `low` (required) and `high` (optional)
relays, the roles `low` and `high` taken from the first two on/off orders of a device (sorted by
key without case; two separate relays give `low` and `low_2` in the interface, the second renamed by hand, and `low` and `state` through the API, as Sowel's create), a
logical order `speed` (`off`, `v1`, `v2`) with no binding of its own, the events with `partOf` and
`composite`. Twenty-one of Sowel's 31 types have behaviour; ten (the ones that come from a network
or a cloud) have none.

- **Decided**: `OrderRequest` gets `ordered: Option<OrderedSteps>`, `None` for every existing
  request; the runner sends an ordered request's commands one after the other (the next only when
  the previous was acknowledged), it is done only when every command succeeded, and the first
  failure ends it (a command not sent, for the 12 s deadline or a gone waiter, is a failure). An
  unordered request is untouched (parallel, done when one device took it). `speed` is resolved
  whole in `prepare` before anything is sent (a missing role is 404, nothing queued); the plan is
  Sowel's `planSpeedTransition`, break (off) before make (on), whatever the state read. The events
  are Sowel's: a step `executed` with `partOf` `speed`, a failed step its own `failed`, the steps
  done before it summed up with `composite`, nothing on `speed` itself on a failure, a summary and an
  `equipment.data.changed` on `speed` on success. No `computedData` is served, the interface reads
  the live `low` and `high` states first and the `speed` event otherwise.
- **Deviation from Sowel, for safety**: Sowel's step is done when at least one device of its
  binding was dispatched. Here every binding of a role must succeed before the sequence goes on, so
  a role bound to two devices where one `high` relay failed to switch off never lets `low` go on.
  A one-device role (the case of every box today: the home keeps an alias once per equipment)
  behaves as Sowel's. Also: no warning log when both relays read on, no `ventilation` zone tile
  family, the interlock is in `speed` only (a recipe, a mode's impact on `low` and `high`, or a
  request on them can still energise both, as in Sowel).
- **Why**: the two speeds are two windings of one motor; both on at once can damage it. One place
  (`prepare`) turns a speed into steps, so the API and a mode get the rule; the break before the
  make is on commands acknowledged, not on the relay's reported state, as Sowel's.
- **Alternatives**: a second runner or queue for ordered orders (a second place for the bounds and
  the deadline); sending the steps from the home, one per turn (holds state in RAM and ties the
  order to the loop's speed); Sowel's "at least one device" step rule (leaves the unsafe case above).

## D121: A meter's hour, day, month and year counters from the device's counter, kept as `energy.json` in a slot file of its own (spec 096, increment 086b of spec 086)

2026-12-01. An equipment that binds an `energy` data of a device with an `energy_total` (5 at most,
`MAX_ENERGY_METERS`) gets Sowel's `computedData` `energy_hour`, `energy_day`, `energy_month`,
`energy_year` (Wh, local periods in the home's time zone), and Sowel's `equipment.data.changed`
for them, at most once a minute per meter and at each hour.

- **Decided**: the credit is the device's counter difference (`energy_total` − the value the meter
  accounted for, spec 090's cap of 10,000 Wh), never a sum of the `energy` events, so the counters
  agree with the device to the Wh after a restart, a power cut or the clock's wait. The counters
  and the accounted values are one JSON content, `energy.json`, written by the saver every 30
  minutes when something changed (the user's figure), at once when a meter takes its place (so a
  cut never loses its starting point), at a stop, a flush and before an update's
  restart. On the box it is a slotted name of D116 in a slot file of its own, `energy.slots` (one
  region of two slots of 2 sectors, 16 KB, kept open; the mount's `max_files` 6 → 7); a write is one
  4 KB sector, no directory or allocation-table write. The Mac host keeps a plain file. The
  counters are not in the backup archive: a restore keeps the box's counters of the equipments the
  restored home still has; a factory reset removes them. The first five meters keep their place;
  only a main meter takes one, from the meter tracked last that is neither main nor production
  (until D161: no meter is displaced).
- **Deviation from Sowel**: Sowel sums its stored points per period and caps nothing; it also enrols
  a power-only submeter and an `energy_meter` with no binding (086f covers the first); it debounces
  its events 5 s after each `energy` event. `lastUpdated` is `now` as Sowel's, `null` before the
  clock is set.
- **Why**: spec 089 built and checked on the box (2026-12-01) the in-place write spec 086 asked a
  spike for; a payload under 2 KB fits its slots as they are, with nothing new to trust. The
  counter as the cursor is the rule spec 086 chose for Sowel's side too (its Q2).
- **Alternatives**: spec 086's binary `energy.bin` of 17 sectors with their own format (the same
  guarantee as 089's slots, a second format to test); a third region of `state.slots` (its size
  changes, which remakes it: the readings and the recipes' memory lost at the update and at a
  rollback to an older release); the counters in the archive (an older release refuses an archive
  with an unknown file, and the box's export reads no slotted name: decided again with the
  half-hour log, 086c); a write every hour (086's increment table, before the user's 30 minutes).

## D122: Brand-specific parts live in a table of known models in the core, beside the generic recognition (spec 097)

2026-12-02. Eighteen devices of Sonoff, Aqara, Schneider Electric and Legrand work out of the box.
Each was read in `zigbee-herdsman-converters` 26.135.0 (its `fromZigbee`, `toZigbee`, `configure` and
`meta`) and compared with Solite's recognition by clusters: ten needed nothing but a test, eight a
brand-specific part (the Aqara sensors, the Sonoff SNZB-01 and the Aqara mini switch's button names,
the Odace dimmer's endpoint, the Wiser valve's battery, the Legrand shutter's setup).

- **Decided**: a constant table in the core (`devices/known.rs`), one entry per model that needs a
  part (9 entries, 12 model ids), keyed by the exact model id the device sends, with Zigbee2MQTT's
  model name. An entry says which clusters and zone type the device is given at identification, how
  its reporting is set up (as the clusters say, none, or with a manufacturer code), its main
  endpoint, its battery range in millivolts and how its frames are read. The registry reads the
  model's frames before the generic application; a device that is not in the table is recognised,
  set up, read and ordered as before. The model and manufacturer texts lose their surrounding
  spaces, for every device (Legrand sends ` Connected outlet`). The radio reads Lumi's structure
  (the battery voltage only).
- **Why**: the clusters cover most devices, so an entry exists only where Zigbee2MQTT's definition
  does something the clusters do not (an Aqara door sensor's contact is an On/Off report, an Aqara
  motion sensor never says "no motion", a Legrand shutter refuses a Configure Reporting without its
  code). One place knows models; the radio and the coordinator stay generic.
- **Alternatives**: a generated export of Zigbee2MQTT's definitions (out of the roadmap's scope: no
  Tuya datapoints, no brand libraries); a branch per brand in the radio's decoding (models known in
  the radio, the registry blind to them).
- **Consequences**: a device of the table paired before this version keeps its data, read as before,
  until it is deleted and paired again (as for the earlier recognition changes). The 90 s of an Aqara
  motion sensor is the engine's clock, not the scenario's: `--speed` does not shorten it.

## D123: The books inside the scripts' limit, the state kept once, the owner in QuickJS's block header (spec 098; amends D115's formula and D88's owner header)

2026-12-02 (autonomous run). D115 left the scripts' line at 816 KB = `SHARED_MEMORY_LIMIT` 780 KB + the
books' 36 KB, a worst-case margin of +26 KB, with the heap's own block headers (about 37 KB at the
8 scripts' mix) on no line and the engine keeping a second copy of each running state.

- **Decided**:
  - The books (handlers, timers, state of an instance) are charged to their recipe's share and to
    the runtime's count; a growing API call (`on`, `onZone`, `onMotionReport`, `after`, `every`,
    `at`, `state.set`) first asks `MAX_BOOK_STEP` (1 KB) of the share and of the runtime, counted
    live, and is refused as QuickJS's own `out of memory` (the recipe fails alone with
    `out of memory (limit 224 KB)`); a start is checked and charged the same way. The Mac reads
    QuickJS's own count inside a call through a safe wrapper of a new C accessor of the vendored
    crate (`Runtime::memory_usage` takes the lock the call holds).
  - The engine keeps no copy of a running instance's state: `Recipe::state(handle)` serves it and
    `Update.state` is `Some` only when it changed (a start always gives one); `write_kept` asks one
    instance at a time.
  - `SHARED_MEMORY_LIMIT` = 896 KB less floor16(G) with G = 128,320 B (D115) = 784 KB;
    `BOOK_BYTES` removed. Worst-case margin **+58 KB** (`scripts 784 = 1990 KB`).
  - The owner's number lives in the first three bytes of QuickJS's own `JSMallocBlockHeader`
    (vendored patch under `JS_ARENA_LARGE_BLOCKS_ONLY`, the `JSRuntime` block given that header
    too, layout pinned by `_Static_assert`s and a C self-test); 24-bit numbers, reused after
    16,777,215 claims. Each block is counted with the heap's own header,
    `HEAP_BLOCK_OVERHEAD` = 4 B (measured in QEMU: 488 blocks, 39,228 B counted, 41,180 B lost at
    main's code: 4.0 B a block).
  - The shim's compile depth is checked at 25 % of the stack on each platform: Mac 14,080 B of
    32,768 B (debug); Linux CI: read from the CI; QEMU: loads under 12,288 B.
  - Lever 4: the slot lookup inlined saved 248 B and `stop` merged into `call` 324 B in a next
    context (QEMU), 572 B together, each under the 512 B rule: both reverted. The entry dispatcher
    (c) was not built: it changes the entry's shape that the golden tests, the engine study and two
    Rust modules rely on, and (a) and (b) show what the thin layer still has to give.
- **Measured** (QEMU, main's code then this change): the 8 scripts' runtime 595,796 B of 798,720 B
  then 599,641 B of 802,816 B (the books of the mix, 3,845 B, are in it); their PSRAM free drop
  536,128 B then 518,960 B; the room above them, the heap headers counted in both, 171,880 B then
  203,175 B; the engine study's next context, counted = lost, 39,308 B (41,180 B lost before); the
  engine thread's stack with `depth-host` 2,592 B unused then 2,744 B (the start's locals sit in
  their own function, `admit`, so they are not on the stack under the script); the script thread's
  8,168 then 8,308 B; the average call, median of 5 QEMU runs, 6,648 us then 6,895 us (3 instances, +3.7 %) and 6,543 then 6,643 us (4 instances, +1.5 %); the Mac's burst of 16 calls, median of 5 runs of 40 batches, 811 then 842 us (+3.8 %; 1,260 us before the second reading of the runtime's count in `Slot::end` was removed); internal RAM
  lowest 94 KB then 94 KB; with 16 books at every bound the internal RAM falls to 216 KB free (208 KB before).
  The engine's worst case on the Mac, less the charged books: 1,048,141 B (435 B under 1 MiB, at
  the start of this spec) then 1,047,653 B with spec 097 merged (923 B under; 1,047,525 B, 1,051 B under, before it): the
  state kept once gives back about 600 B (16 states at the bounds: 8,188 B, which the books' check
  had to count anyway).
- **Exception to D11**: the vendored crate's `solite_malloc_size(ctx)` is a safe function over a
  context's pointer, because the core forbids `unsafe` and the Mac's live check has to call it
  (`Runtime::memory_usage` takes the lock a running call holds). Its contract is an `unsafe fn`'s;
  its callers (`Slot::book_fits` and the test `quickjs_header.rs`) pass `Ctx::as_raw()`; the crate is vendored for Solite alone.
- **Why**: the books and the heap's headers are real memory of the scripts; the budget is only worth
  its margin when they are on its line. The engine's copy of the states had to go for the books'
  charge to be the whole of what they cost. The owner's 4-byte prefix duplicated three bytes QuickJS
  writes and never needs when its arena is off.
- **Alternatives**: charging each book its bound at the start (2.3 KB an instance: the room above the
  8 scripts would shrink by about 25 KB); keeping the engine's copy and a residual on the scripts'
  line (8 KB: margin +50 KB); a side table of owners (8 bytes an entry at least, 59 KB at the mix);
  levers 5 and 6 (getters on a prototype, a lazy `Map`/`Set`: they change what a script sees).
- **Not as the spec said**: the runtime after the 8 scripts are unloaded is compared with the empty
  context kept first plus 12 KB (7,688 B measured: atoms and tables QuickJS never shrinks), not
  equal to it.

## D124: The recipes off the home lock: the task note's target, and step 1 as the `script` thread sole owner of QuickJS on core 1, a short lock per host call (spec 099; amends D74, D83, D109, D111)

2026-12-02, decided in autonomy for the user's review.

- **Context**: the recipes' calls (up to 200 ms each, 300 ms per turn, a failed script's reload up
  to 1000 ms) ran under the home's lock on the engine's thread, and the API's writes ran on the
  `script` thread holding the lock for the whole request. The radio, the API and the live thread
  waited for any of them (spec 080 measured 12.8 ms at most on the box with 3 instances; D111 put
  the saves first, spec 083 did). The user lifted the wait on 2026-12-01.
- **The target** (the task note of 2026-11-30, for every later step): each task owns its data;
  another reaches it by a message or, until step 3, by the home lock held for one short operation
  (never across a call into a script, a flash write or a network wait). Every queue is bounded with
  its policy written next to it (drop the oldest and count it, keep the last value, or wait with a
  bound and answer 503). Explicit priorities on core 1: the `engine` (the radio, ESP-IDF's default
  5) above the `script` thread (2); the engine may be raised only while its serial read blocks (the
  two-core rule of 2026-11-22). Message rules: (1) bounded queues, a policy each; (2) the radio
  never waits on a queue; (3) no two tasks each waiting for room in the other's queue, an answer
  comes back on a channel of its own, and a rendezvous channel (capacity 0) is never used between
  threads of different priorities on one core (it livelocks on ESP-IDF); (4) short messages of
  fixed size, the large contents in a buffer the message names. **Lock order**: the home lock,
  then the orders queue's or a book's lock, never the reverse, and never the home lock taken while
  a book's lock is held. **Migration**: step 0 (measures, spec 080) and step 2 (the `saver`
  thread, spec 083) are done; step 1 is this spec; step 3 (a home task, no lock at all, the API by
  messages) only when the `load:` line on the box shows `lock wait` above 20 ms after this spec;
  step 4's watchdog part is done (spec 081), its priorities part is done here for core 1.
- **Options for step 1**: (A) copies and intentions, as the note writes it: a snapshot of what an
  instance can reach before each call, orders returned as intentions: up to about 64 KB of PSRAM per
  call, and `order()` could no longer answer `value refused` or `queue full` at once, which changes
  what Sowel's recipes see; rejected. **(A2) chosen**: no lock while QuickJS runs, a short lock per
  host call (a read or an order, copying out what `NativeHost` already returns), the call's other
  results (state, listen set, log lines, deadlines, a failure) applied as intentions under one
  short lock after it: no snapshot, about 0.4 KB per unit, the script API unchanged; the cost is
  more lock traffic and a call that can see a change between two reads. (B) the lock split per
  zone: ruled out by the note (deadlocks), and a script reads across zones. (C) as is with shorter
  limits: still holds the radio and changes the recipes' limits.
- **Threads** (box): `engine` core 1, priority 5, **24 KB** of internal RAM (32 KB before: no script
  runs on it; the 16 KB the spec hoped for left 3,832 bytes unused in QEMU, 300 under its gate, so
  the fallback of 24 KB: the internal saving is 8 KB); `script` core 1, priority 2, 32 KB of PSRAM, the recipes' task, sole owner of QuickJS
  (the runtime is made at boot on another thread: QuickJS measures its stack limit from the calling
  thread at each `Context::with`); `api` (new) core 0, default priority, PSRAM, 16 KB, the API's writes
  but `/api/v1/auth/*`; `recipe` unchanged. A recipe write's ticket goes back to the HTTP worker
  that received the request, which hands it to the `script` thread (5 s to be taken, else 503
  `Recipes busy` and nothing done; once taken it is answered when done), so no other write queues
  behind a recipe call. The unpinned system tasks (lwIP at 18, the event loop at 20) can preempt the
  `script` thread on core 1; the box check reads their cost in `lock wait`.
- **Read in ESP-IDF 5.5.5 and the radio image's sdkconfig** (2026-12-02): a thread's default priority is 5 (`CONFIG_PTHREAD_TASK_PRIO_DEFAULT`); `pthread_mutex_init` makes a FreeRTOS mutex (`xSemaphoreCreateMutex`, `components/pthread/pthread.c:650`), which lends the waiting task's priority to the holder, so a `script` thread holding the home's lock for one read runs at the engine's priority until it lets go; core 1's idle task is on the task watchdog (`CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1=y`); QuickJS measures its stack limit from the calling thread's stack at each `Context::with` (`rquickjs-core` `update_stack_top`), so a runtime made on another thread is safe to call from the task.
- **Gates and the way back**: the `engine` keeps at least 4,096 B unused of its stack (16 KB asked, 24 KB kept), the `script`
  thread at least 2,048 B with `depth-host` at its depth limit, the `api` thread at least 4,096 B
  with the deepest write and a body at the JSON depth guard's limit, read in QEMU and
  on the box (`heap:` line). **Measured 2026-12-02 (QEMU)**: the engine used 12.5 KB; the `script`
  thread left 7,788 B; the `api` thread's router create used 4 KB, but a body nested 127 levels
  (serde_json's own limit) about 64 KB (65,232 B), more than any stack the box can spare: **a JSON
  depth guard** came first (decided the same day): the router refuses with 400 `JSON nested too
  deeply`, before any parse, a body declared JSON that nests `[` or `{` beyond 16 levels
  (`MAX_JSON_DEPTH`; Sowel's real bodies stay under 8: a mode's actions, a recipe's parameters
  with a list of schedules), one pass over the bytes with no allocation, on every route that reads a
  JSON body. At 16 levels the router needs 10,128 B (create alone 4,048 B): the 10 KB workers
  would keep none, so the writes stay on the `api` thread, which keeps **16 KB** and 6,256 B
  unused (gate 4,096). A gate that fails raises its stack and says so (the engine 24 KB); one
  that fails at its cap stops the merge. The restart of
  2026-11-27 (`TG1WDT_SYS_RESET`, PSRAM traffic of core 1): QEMU does not model the cache, its
  run is a smoke check; if the restart comes back with this layout, the `script` thread's stack
  moves to internal RAM (32 KB, paid by the engine's 8 KB saving and 24 KB of the internal margin),
  by one constant (`SCRIPT_PLACEMENT`, `StackPlace`).
- **Amends**: D74 ("every call into a script runs on a stack in internal RAM: the engine thread's,
  and a `script` thread for the API's non-`GET` requests") becomes the `script` thread's, PSRAM,
  core 1, and its 300 ms per turn a 300 ms burst bound; D83 (the `script` thread's role and core);
  D109 (a sixth watched reason, `api-stuck`, code 16; the `script` counter counts the units waiting);
  D111 ("before the recipes leave the home lock": they have).
- **Deviations from Sowel**: a recipe instance's write answers 503 `{"error": "Recipes busy"}` when
  the recipes have not taken it in 5 s, and the settle after a deletion is applied a few
  milliseconds after the answer (`docs/sowel-subset.md`).

## D125: The link with Sowel, box side: the box stays editable while attached, and Sowel's token is a standard session plus its own detach (spec 100, replaces D91's, D104's and D105's "attached" bullets; the card's address: replaced by D132)

2026-12-02. After the user's decisions of 2026-12-01 (spec 110: the box owns its annex, Sowel shows,
orders and uses what the box has), the box's side of the link changes in two places. Its interface
no longer reads only while attached: the API client's refusal of writes, the banner under the top
bar and the dashboard's dependence on the link are gone, so every page behaves attached as it does
detached. Sowel's token is no longer an administrator's: `users::standard_refusal` sends
`Identity::Sowel` through Sowel's allow-list of spec 077 like a `standard` account, plus one arm,
`DELETE /system/sowel` for the token only.

- **Replaces**: D91's "Attached" bullet (the interface reads only, the API keeps the
  administrator's writes by convention) and its "Sowel is the master by convention", D104's
  "Attached to Sowel" bullet (the guard stays in the client) and D105's "Attached to Sowel" bullet
  (the client lets `/me` through). The pairing, the token's shape, `sowel.json`, the revocation and
  the event `system.sowel.changed` stand.
- **Decided**: the token reads everything a standard session reads, orders equipments and zones,
  switches modes, runs recipe actions, and detaches its own link; every other write is 403
  `Admin access required` before any body is read, and the admin-only reads stay 403 for it. A
  standard account never gets the detach (the arm is `Identity::Sowel`'s). No third role, no list of
  its own. No banner and no top-bar mark: the card is where the link is managed. The card shows the
  address to type in Sowel with the code: the page's `window.location.origin`, computed in the
  browser (the box cannot know the name or port the person used, and no route is added).
- **Why**: the token travels in clear on the local network and Sowel will configure nothing on the
  box; "pair a sensor and pick the room" (the true north) must not need a detach first.
- **Rollback**: a build before 110a makes the token an administrator's again and the interface
  read only again; nothing is lost. A release note line says so.
- **Alternatives**: a `Role::Sowel` (a list to keep in step with Sowel's); the address served by the
  box (a field Sowel's API does not have); a link mark in the top bar (a store read on every page
  for a fact that no longer changes what a page does); editing D91, D104 and D105 (a decision is
  replaced, never edited).

## D126: A firmware built for size, an 80 % ceiling of the slot, and big cold helpers kept out of line (spec 095)

2026-12-02. The radio image filled 83 % of its 4 MB `ota_0` slot and each feature added to it; a
larger slot needs a new partition table, which only a USB flash of every box writes (D25).

- **Decided**: the Rust release build uses `lto = "fat"` and `codegen-units = 1` (`opt-level` stays
  `"s"`); `std` is built with `build-std-features = []` (no backtrace symbolizer, and not
  `optimize_for_size`: see the stack rule); `log` has `release_max_level_info`; ESP-IDF's assertions
  lose their text (`CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y`). On the tree of 2026-12-02
  the radio image goes from 3506 KB (85 %) to 3140 KB (76 %), with the same log lines, API and
  partition table. Every image must stay under 80 %
  of its slot (`SIZE_CEILING_PERCENT` in `scripts/lib/firmware.sh`): `validate.sh` fails, the box
  session's P5 is KO, `release.sh` refuses to sign; raising it is a decision, never a silent edit.
- **Stack rule**: fat LTO inlined cold helpers with large locals into frames that stay live while
  a script runs, and the engine thread's 32 KB stack was overrun by a script at QuickJS's limit (a
  silent heap corruption, seen as an `xQueueSemaphoreTake` assertion in QEMU). A big helper on the
  path above the scripts is `#[inline(never)]` (`apply_batch` in `run_metered`, `install_step` in the
  script phase), and the engine stack's unused bytes in the QEMU run are the check for the sim path only (it does
  not pass through `run_metered`): the radio image's `engine stack` and `http stack` are read on the
  box, at least 2 KB unused each, and spec 095 does not merge before that session. The same holds
  for the HTTP workers: on the box the LTO image overflowed a worker's 10 KB on the dashboard's
  `GET` (`std`'s `optimize_for_size` gives every stable sort a 4 KB buffer on the stack, and LTO
  merged it into about fifteen callers, `Home::list_widgets` among them; the worker's loop had the
  job threads and the recipe thread's channel merged in, 3136 B against 1936 B without LTO). So
  `std` is built without `optimize_for_size` (75 KB larger; its sort takes the buffer only past 20
  items, out of line), the worker's cold paths (`job_thread::run`, `run_on_recipe_thread`,
  `run_on_script_thread`, the order's wait) are `#[inline(never)]`, and each worker has 12 KB of
  PSRAM (8 KB more in all): by the frames' sum the deepest `GET`, a list of more than 20 items,
  leaves about 4.9 KB. The box session's B7.9 reads the `http stack` after a pass through the
  interface's pages (at least `HTTP_STACK_MIN_KB`, 2).
- **Rejected**: `std`'s `optimize_for_size` (75 KB, a 4 KB stack buffer in every stable sort),
  `opt-level = "z"` (112 KB more, a speed risk before a box timing), `-Zlocation-detail=none`,
  `-Cpanic=immediate-abort` (no place or message for a panic), `ESP_ERR_TO_NAME_LOOKUP=n` (8 KB,
  unreadable errors), IPv6 off (changes the network), enterprise Wi-Fi off (no gain).
- **Why**: size is bought where nothing the user or the scripts see changes; a ceiling makes the
  next feature face the limit while it is built, not at an update that does not fit.
- **Alternatives**: a larger slot (a USB flash of every box); removing a feature.

## D127: The box gives itself a Wi-Fi network from a phone through an open setup hotspot, bounded by the power-on window (spec 101)

2026-12-02. A box with no usable Wi-Fi settings, started by a power-on, opens an open Wi-Fi hotspot
`Solite-<6 hex>` for at most 10 minutes (the first account's window, D47 to D49); so does a box
whose stored network is not joined 120 s after a power-on, for the rest of the window. A phone that
joins it is sent to `wifi.html` (a captive DNS answers every name with the box, a 302 sends any other
host to the page), picks the home network and types its password; the box joins it, writes
`/data/wifi.json` only then, keeps the link without restarting, and closes the hotspot 2 minutes
later.

- **Decided**: the hotspot is open (no WPA2 password). Its risk is bounded by four rules: time (only
  inside the 10 minutes after a power-on, the same proof of a person at the box as the first
  account), scope (a request through the hotspot, decided by its peer address or its local address,
  reaches only the Wi-Fi page and three routes; every other route is 403 `Wi-Fi setup only`, the
  home's API, `/ws`, the backup, the first account and the factory reset included), one phone at a
  time, and no write before success. Its address is `172.31.255.1/24`, not ESP-IDF's default
  `192.168.4.1` (a home can use that block, and both are up during the 2 minutes after a join). The
  SSID carries the host name's 6 digits. The three routes (`GET`, `POST /api/v1/system/wifi`, `GET
  .../networks`) are Solite's own, a deviation from Sowel (which has no Wi-Fi setup), served only in
  the setup reach and 404 elsewhere. Ethernet is not part of it (its own roadmap row).
- **Accepted, to review with the user**: a person within range during those minutes can read the
  password typed (it travels unencrypted), and can join the hotspot first and point the box at a
  network of their own; on a box with no account yet they can then make its first account from that
  network within the same 10 minutes. The way back is the USB cable. Mitigations weighed: a WPA2
  password made at the first boot (needs a way to show it to a user with no computer), or refusing
  the first account on a network joined through the hotspot until the next power-on (one more
  unplug for every user).
- **Why**: the Dongle Max has no screen and no label of Solite's, a per-box password would have to be
  read on the serial console (the computer this removes), and a fixed password known to all protects
  nothing. The first account already trusts a power-on within 10 minutes; no restart after the join
  keeps that window running, so the account can be made right away.
- **Alternatives**: a WPA2 hotspot with a password printed by `box.sh flash` (a lost one sends the
  user back to USB); a button to open the hotspot (not wired, D48); a route of the main page instead
  of a second page (the phone's sign-in sheet would load the whole application); restarting after the
  join (ends the presence window, D48).

## D128: No Rust thread started per call on the box: a job called more than about once a day runs on a permanent thread (fix of the thread leak, replaces D98's "a thread started for it")

- **Date**: 2026-12-02. Found while reading a QEMU crash: every Rust `std::thread` the firmware
  starts and joins on ESP-IDF loses 160 to 176 bytes of internal RAM for good.
- **Cause**: the esp toolchain's `std` (no native thread-local storage on `espidf`) keeps
  `thread::current` in a pthread key with no destructor and drops it from a second key whose
  destructor defers itself one round. ESP-IDF's pthread cleanup
  (`components/pthread/pthread_local_storage.c`) removes and frees each key's entry as it walks
  them, destructor or not, so by the second round the first key's entry is gone and Rust's thread
  record (48 bytes) with its parker (a 16-byte pthread mutex and its 84-byte FreeRTOS semaphore)
  is never freed. POSIX keeps the values of keys without a destructor; ESP-IDF does not.
- **Measured** (QEMU, 2026-12-02, the `impacts check:` line): 200 calls of the impacts' storage
  with a thread per call lost 35,224 bytes (176 each); on a permanent thread, see
  `docs/memory-budget.md`. On the box that storage is called on every dashboard load, zone page,
  login and mode turning on: at a hundred calls a day, the 64 KB floor (D23) would be reached in
  days to weeks, against "a month in an annex without intervention".
- **Choice**: the impacts' storage (`JobStorage`, spec 071) runs every call on one `impacts`
  thread started at boot (`storage::start_impacts_thread`, 10 KB in internal RAM, core 0), fed
  through a channel, as the `script` and `recipe` threads (D83). The rule from now on: a thread
  started and joined on the box runs at most about once a day in normal use; anything more
  frequent goes to a permanent thread. The threads still started per job, each losing about 176
  bytes once per job: `backup` (an export or a restore, by hand), `update` (an upload),
  `update-pull` (a pull), `update-check` (a check by hand, at most one a minute, and the automatic
  check, once a day), `recipe` only when the boot could not make the permanent one, `safe-home`
  (once per boot in safe mode). The daily automatic check is about 5 KB a month (64 KB a year):
  it stays for now, and the box's `heap:` line after a month says whether it must move to a
  permanent thread too (the margin over the 64 KB floor is an estimate of a few KB).
- **Not wired into the thread watch** (spec 081): a new watched thread is a new restart reason in
  the core, the API and the interface, a change of behaviour and not a fix. A hung `impacts` thread
  blocks its callers, which are watched: the workers (`workers-stuck`), the `script` thread
  (`script-stuck`).
- **Cost**: 10 KB of internal RAM held for the whole run instead of during each call; a call now
  waits for the one before it (each already held the home's lock, so they ran one at a time).
- **Alternatives**: starting job threads with `pthread_create` directly, so `std` never registers
  them (any job that calls `thread::current()`, a blocking channel for one, would leak again,
  unseen); freeing Rust's record by hand at the end of each thread (depends on `std`'s private
  layout); a patched `std` or ESP-IDF (not ours to ship). To report upstream (esp-rs, ESP-IDF).
- **Checked by**: the QEMU run (`scripts/qemu.sh`, in `validate.sh`) calls the impacts' storage 200
  times and fails when the internal RAM loses more than 512 bytes (`fw_check_impacts_leak`).

## D129: The link with Sowel survives the safe mode, a renamed device is an event, Sowel has its own live seat and queue, the welcome carries the version, the link is written as it is made, the health tells the safe mode (the cross-repository review of spec 110, 2026-12-05; refines D58, D18, D23)

- **Date**: 2026-12-05, from the review of the link with Sowel read on both sides (the box at
  spec 100, Sowel's spec 230 slices A to E on their branch). Four findings, fixed on both sides;
  the box's side here. Decided in autonomy, as the user asked.
- **The safe mode lets the link through** (refines D58's 503 gate): `DELETE /system/sowel`,
  `POST /system/sowel/pairing-code` and `POST /system/sowel/pair` pass in safe mode. A box stuck
  in safe mode must be breakable from Sowel's page and from its own card, and attachable again:
  nothing of it runs the engine. The spec 100 reading (the 503 keeps a stolen token from
  detaching then) is given up: a detach costs an attach again, a link that cannot be broken costs
  a Sowel that shows a box it cannot reach. The safe mode runs no saver (spec 036), so the server
  writes `sowel.json` itself right after the request, on the `impacts` thread (the flash is never
  touched from a worker's PSRAM stack, D59); on the Mac the saver runs in the forced safe mode
  and nothing changes. The bare safe mode has no account, so no code and no pairing: nothing is
  written there.
- **`device.updated` `{device}`** on the `devices` topic when a device is renamed or moved to a
  zone, the whole device as `device.discovered` carries it: Sowel's bus has no event for a
  device's name (`src/shared/types.ts`), and without one the Sowel the box is attached to kept
  the old name until its next read. Solite's own name, listed as a deviation (D18's rule) with
  the shape Sowel's `zone.updated` and `equipment.updated` have, so that Sowel can take the same
  name the day it adds the event. Sowel's spec 230 reads it.
- **A seat of its own for Sowel's live client**, beside the four pages' (`SOWEL_SEATS`): spec 110
  weighed and left it out, and the review found the case: four tabs open on the box and Sowel's
  reconnect refused (1013) every 10 s. The token is read before the seat is taken (it was read
  after, which is why spec 110 left it out). A second socket with the token replaces the first
  (closed 1001 `Going away`, its queue dropped) rather than sitting beside it or being refused:
  Sowel opens a new socket only once it has given the old one up, so the code reaches a socket it
  no longer follows, and the live stream never waits the 60 s of silence that a dead first
  socket would cost. Sowel clients alive at once are bounded at two (the seated one and the
  replaced one until its thread drops it): a third is refused as a fifth page is, so a token in
  a reconnect loop, or stolen, cannot grow the hub or the host's threads. A socket with the token
  and an `Origin` that is refused takes no seat from Sowel's (it is closed 4003 as before). A
  stolen token can take the seat; Sowel takes it back at its next try, as for every other right
  of the token (D125).
- **Sowel's queue is bounded at 32 KB** (`MAX_SOWEL_QUEUED_BYTES`), the pages' at 8 KB as before:
  Sowel listens to six topics, and a pairing's burst in one 200 ms tick (a `device.discovered`,
  eight `device.data.updated`, the equipment's and the zone's events, about 4 KB) or one
  `equipment.updated` of an equipment at its bounds (about 10 KB) closed it with 1013, after
  which Sowel reconnected and read everything again. 32 KB holds three of the largest events or
  about eight pairings; a larger bound was not asked by any event the box sends. On the box its
  texts over 512 bytes and its slots are in PSRAM (the allocator's rule).
- **The engine's ceiling is raised once, by exactly that bound**: from 1 MiB (D23) to 1 MiB plus
  32 KB (1,081,344 bytes). The worst case read 1,047,653 bytes before (923 under the ceiling) and
  reads 1,077,733 bytes with Sowel's seat, its 32 KB queue full of events the pages do not
  listen to (Sowel picks its own topics, so nothing is shared) and one event in flight (3,611
  bytes under the new ceiling). Every earlier bound was paid for without raising it; this one is
  a whole new client and nothing of the engine's could pay 30 KB. The PSRAM table
  (`docs/memory-budget.md`) still sums under the 2 MB, by 18 KB.
- **The welcome message carries the running version** (the one `/api/v1/health` gives), not the
  literal `0.1.0` written at spec 013.
- **The link is written as it is made or broken** (amended the same day, after an end-to-end test
  of Sowel against the host program): the saver wrote `sowel.json` about 2 s after a pairing (its
  settle delay), and a host killed within that window restarted unattached, refused Sowel's token
  (401) and Sowel showed the box detached; a box switched off at the plug would do the same.
  `handle_guarded` now writes the file after any request on `/system/sowel` that changed the link
  (the pairing, the detach by the administrator or by Sowel's token) and before it returns the
  answer, in every mode, through the home's impact storage (the `impacts` thread on the box, so
  the flash is still never touched from a worker's PSRAM stack; the firmware's own safe-mode
  write is gone, the core does it for both programs). One writer at a time: the saver and the
  request share a lock on `sowel.json`'s write, held from the taking of the change to the rename,
  so a request that finds the change already taken by the saver answers only once the saver's
  write has ended, and the saver finds nothing left to write after a request (it would write the
  same content). During an export the request leaves the change marked and the saver writes it
  after the export (in safe mode, which runs no saver, it waits for the next change of the link:
  an export and a pairing in the same instant were judged too rare to refuse the pairing).
  The backup's `writing` mark becomes a count: with the saver and a request writing at once, the
  first to end cleared the other's mark and an export could start under the other's write (the
  users', the impacts' and the energy's writes had the same flaw, unseen).
- **The health tells the safe mode** (amended the same day, agreed with Sowel's side): Sowel saw
  `{"status":"ok"}` and kept the box Connected while only its orders failed. With a live token
  (a session's or Sowel's) the health adds `"mode": "normal"` or `"mode": "safe"` (both safe
  modes), sent exactly where `version` is: never to a stranger, never a 401. Solite's own field,
  listed in `docs/sowel-subset.md`; `integrations.solite.status` (`error` in safe mode) stays, as
  Sowel's shape has it, but a field named for the mode is what Sowel reads.
- **Alternatives**: a 16 KB queue for Sowel (one `equipment.updated` at its bounds and a burst
  would not fit, and the ceiling was over anyway); refusing a second Sowel socket (up to 60 s
  with no live stream after a silent TCP death); the detach allowed in safe mode but not the
  pairing (a box detached by mistake in safe mode could not be attached again before its retry
  restart); `device.renamed` with the id and the name only (a name Sowel is even less likely to
  take; the zone move was missing too).
- **Checked by**: `crates/core/tests/sowel_link.rs` (the three `in_safe_mode_*` tests,
  `the_pairing_and_the_detach_are_written_before_they_answer_in_every_mode`,
  `sowels_own_detach_is_written_before_it_answers`,
  `a_request_on_the_link_answers_after_the_savers_write_of_it_ends`,
  `during_an_export_the_link_is_left_to_the_saver`,
  `a_write_that_ends_keeps_the_mark_of_another_still_running`),
  `crates/core/tests/monitoring.rs` (the `mode` in both modes, none for a stranger),
  `crates/core/tests/live.rs` (`sowels_seat_*`, `sowels_queue_*`, `a_device_renamed_*`),
  `crates/core/tests/memory_worst_case.rs`, `crates/host/tests/ws.rs` (the welcome),
  `crates/core/tests/sowel_contract.rs` (the deviation row).

## D130: No firmware function both realigns its stack and reads an argument passed on the stack (fix of spec 101's first box test)

- **Date**: 2026-12-05. Found at spec 101's box test: the radio image panicked (`LoadProhibited`,
  then a FreeRTOS assert in `xQueueSemaphoreTake`) on the first request of a phone through the
  setup hotspot, twice, in `portal::routes::handle` locking the portal.
- **Cause**: `http_server::start` held the workers' channel (`sync_channel`), whose counters are
  aligned on 64 bytes. The Xtensa compiler realigns such a frame by moving `a1` up after `entry`,
  then reads an incoming stack argument (`start`'s seventh word, the portal's `Arc`) from the
  moved `a1`, 0 to 63 bytes off its slot. The server's `Api` kept a pointer that was never the
  portal (logged on the box: the station's portal at `0x3ffcf4b8`, `start` received
  `0x3ffc0450`; an earlier build received `0xa`). Every image was exposed; only the hotspot's
  route ever used that argument.
- **Choice**: the channel is made in a function of its own (`worker_queue`, `#[inline(never)]`),
  so `start` no longer realigns. The rule: a function that holds a local aligned over 16 bytes
  takes no argument on the stack (at most six words in registers), or the local moves out.
- **Checked by**: `fw_check_stack_args` (`scripts/lib/firmware.sh`), run by `validate.sh` on every
  image it builds: it reads the ELF's disassembly and fails on a function whose first
  instructions realign `a1` and that loads from `a1` at an offset of its frame size or more. On
  2026-12-05, 16 functions of the radio image realigned their stack, `start` alone read a stack
  argument; none after the fix. It fails closed: an ELF objdump cannot read, a disassembly with no
  function, or a function that masks `a1` at its start in a form it does not follow (it could
  not see the reads that come after). It also runs on the images `release.sh` and
  `box-session.sh` build. With spec 095's fat LTO the channel is allocated on the heap directly
  and no function of the radio image realigns its stack: the check stays for the next one.
- **Alternatives**: fewer arguments to `start` (the next argument would bring it back, unseen);
  a newer esp toolchain (not checked to fix it; the check stays either way). To report upstream
  (esp-rs's LLVM fork).

## D131: The firmware's size ceiling is 90 % of the slot (replaces D126's 80 %)

- **Date**: 2026-12-05, the user, at spec 095's merge: the radio image was 3,313,296 bytes (79 %),
  41 KB under D126's 80 % ceiling, once specs 101 and 102 had come in.
- **Decided**: `SIZE_CEILING_PERCENT` is 90: an image above 3,774,873 bytes of the 4 MB `ota_0`
  slot fails `validate.sh`, makes the box session's P5 KO and is refused by `release.sh`, as the
  80 % did. About 450 KB of room from today's image. The warning stays past three quarters.
- **Why**: the slot is 4 MB and an update writes the inactive one whole, so 90 % still fits; the
  80 % margin was a choice to make the next feature face the limit early (D126), and the room it
  left was spent by two features in three days. The rest of D126 (fat LTO, `std` for size, the
  stack rules) holds.
- **Cost**: less room before a larger slot is needed, which only a USB flash of every box writes
  (D25). The levers left are in the roadmap's inbox (`opt-level = "z"`, the core's own code).
- **Checked by**: the size tests of `box_session_script.rs` and `release_script.rs`, at the
  boundary (3,774,873 bytes pass, 3,774,874 fail).

## D132: The Sowel link card shows the box's IPv4 address, read on the request's socket (spec 103, replaces D125's `window.location.origin` sentence)

- **Date**: 2026-12-06, the user, after the first test with a real Sowel: opened by its name, the card
  showed `http://solite-<6 hex>.local`, and Sowel's pairing, which gives up at 5 s, always failed
  with it (issue #191).
- **Decided**: `GET /system/sowel` answers `boxAddress` (`http://<IPv4>`, with the port when it is
  not 80), `boxName` (`solite-<6 hex>.local`) and `connected` (attached and a client opened with
  Sowel's token is in the live hub), after the four old fields. The firmware reads the local address
  of the request's own socket (`getsockname`, per request, nothing stored) and hands it to the core
  in `Reach::Lan { name, address }`; the core's `lan_address` keeps an IPv4 address and reads an
  IPv4-mapped IPv6 address (`::ffff:a.b.c.d`, lwIP's dual-stack sockets) as IPv4. The card shows
  `boxAddress` first, the name under it; `null` (the Mac host, an unreadable socket) falls back to
  the page's own address. The interface and the server's messages it shows say "Solite", never
  "boîtier" / "box".
- **Replaces**: D125's sentence "The card shows the address to type in Sowel with the code: the
  page's `window.location.origin` ... no route is added". The rest of D125 stands.
- **Why**: a lookup of the `.local` name takes 5 s on macOS, the box answering mDNS `A` but not
  `AAAA` and ESP-IDF's `mdns` 1.8.2 sending no negative answer; the box's IPv4 address works. The
  page's address is whatever the person typed (a name, an address of another route), so only the
  box itself can say the address Sowel must use.
- **Cost**: one `getsockname` call per request and a few hundred bytes of firmware. `connected`
  stays true until the keep-alive drops a dead Sowel client (about 45 s on the box): accepted; a
  faster answer needs a ping. A negative mDNS answer for `AAAA` is not offered by the component and
  stays out; Sowel resolves the name over IPv4 instead (Sowel's issue #1374).
- **Checked by**: `crates/core/tests/sowel_link.rs`, `crates/core/src/network.rs`' tests,
  `ui/src/components/settings/SowelCard.test.tsx`, and the box check of spec 103.

## D133: The automatic check is on by default, runs every hour, reads the recipe catalogue too, and runs on the `recipe` thread (spec 104, replaces D67, amends D128's list)

- **Date**: 2026-12-06, the user, in issue 194 (Sowel shows an attached Solite's updates, sowel#1377).
- **Decided**: `update.autoCheck` is on unless `"false"` (unset and `""` mean on; the values and the
  400 are unchanged). The check runs 10 minutes after the start, then every hour (was 24 hours),
  and reads the recipe catalogue right after the manifest, in the same job and under the same
  one-job mark, whether the manifest read succeeded or not; the catalogue is skipped without a
  recipe key or with too little internal RAM, and does not count for the refresh's once a minute.
  On the box the whole check runs on the permanent `recipe` thread, handed to it with a channel
  that never waits (a full channel postpones the check a minute); only a box whose `recipe` thread
  did not start falls back to a thread made for the check, and then once a day
  (`AUTO_FALLBACK_EVERY_MS`), D128's rhythm.
- **Replaces**: D67's "off by default" and "every 24 hours"; the two settings stay Solite's own.
  D128's list of threads started per job loses the automatic check; `update-check` stays for a
  check asked by hand.
- **Why**: a box nobody looks after never learned of a release, and without a catalogue no recipe
  update showed in Sowel or in the sidebar. D67's two reasons are gone: the user decided a box
  checks by default, as Sowel does (`"false"` turns it off), and the TLS session's memory has been
  measured on the box (specs 039, 042, 056). A thread started per hourly check would lose about
  176 bytes each time (D128), 127 KB a month, past the 64 KB floor.
- **Cost**: a TLS session twice an hour, one after the other; the catalogue (at most 32 KB) held
  after the first check (already counted in the worst case); the hourly check occupies the
  `recipe` thread for its length, so a recipe job asked meanwhile is refused with 409 by the
  one-job mark.
- **Checked by**: `crates/core/tests/release.rs` and `recipe_install.rs`, the Version page's tests,
  and the box check of spec 104.

## D134: The firmware is built with `opt-level = "z"` (spec 105, replaces D126's rejection of `"z"`, uses the lever D131 left)

- **Date**: 2026-12-06, in the size work the user delegated in autonomy, after the footprint
  analysis of the same day.
- **Decided**: `firmware/Cargo.toml`'s release profile has `opt-level = "z"` (was `"s"`); `lto =
  "fat"`, `codegen-units = 1` and the rest of D126 stay. QuickJS's C build (`rquickjs-sys`) keeps its
  own flags (`-Oz` there was not tried).
- **Measured**: the radio image's code run from flash goes from 2,719,872 bytes (0.13.0) to
  2,541,524 bytes, 178,348 bytes (174 KB) less, 81 % to 76 % of the ESP32's 3,342,336-byte window
  (`iram0_2_seg`); the image from 3,379,600 bytes (81 % of the slot) to 3138 KB (76 %).
  The box timing (login, `GET /devices`, `GET /equipments`, recipe calls) and its stack lines are in
  spec 105's results.
- **Why**: the code window and the slot's 90 % ceiling were both at 81 %; `"z"` moves both at once
  and reaches every box by an update. D126 rejected it only before a box timing.
- **Alternatives**: `"s"` kept and a larger slot alone (does not move the code window); `sha2`'s
  compact backend (slower login; a hardware SHA is in the roadmap inbox instead).
- **Checked by**: the box timing and stack lines of spec 105; the size line of `validate.sh` (the
  radio image at 76 % of its slot; a return to `"s"` shows about 166 KB more there).

## D135: One stable sort for the program (spec 106)

- **Date**: 2026-12-06, in the size work the user delegated in autonomy.
- **Decided**: the core's and the firmware's code sort through `crates/core/src/sort.rs`: a merge
  sort of indices with a `dyn` comparator, whose body is in the image once, and small generic
  wrappers (`sort_by`, `sort_by_key`, `sort`) that apply the order by swaps; stable, as `std`'s
  stable sort. A `BTreeMap` or a `serde_json::Map` built from an iterator in our code is built by
  insertion (`collect()` there sorts with `std`). New code sorts through the module.
- **Measured**: `std`'s sort was 21 copies (94,352 bytes at `"s"`, 76,186 at `"z"`); the radio
  image's code run from flash goes from 2,541,524 to 2,469,668 bytes (71,856 less, 76 % to 74 % of
  the window); 3,743 bytes of `std`'s sort remain, in dependencies.
- **Why**: the same orders for a fraction of the code; unlike `std`'s `optimize_for_size` (75 KB,
  D126), no 4 KB stack buffer: the two index vectors are in the heap, sized by the list.
- **Alternatives**: `optimize_for_size` (its stack buffer overflowed the HTTP workers, D126);
  insertion sort (n², the device list can be long).
- **Checked by**: `crates/core/tests/sort.rs`, every existing test of a sorted list, and the box
  pass of spec 106 (list answers identical before and after).

## D136: Application slots of 5 MB and a data partition of 5.9 MB (spec 107, replaces the sizes of D25 and the byte figure of D131)

- **Date**: 2026-12-06, decided by the user's delegation (as much flash room as possible before
  the 1.0), while few boxes run.
- **Decided**: `firmware/partitions.csv` has `ota_0` 0x20000 (0x500000), `ota_1` 0x520000
  (0x500000) and `storage` 0xA20000 (0x5E0000, 6,160,384 bytes; wear-levelling trailer 0xD000).
  `SLOT_BYTES` is 0x500000; the image ceiling stays 90 % of `ota_0` as the table gives it
  (4,718,592 bytes, 4608 KB; was 3,774,873). A box on the old table keeps its 4 MB slots and refuses
  a larger image: a box on firmware from before spec 107 rejects its manifest (`Invalid manifest:
  image.size`), one from spec 107 on refuses by its own slot's size (413) before any write. `box.sh flash --keep-storage` reads the
  box's table and refuses when it differs from the image's.
- **Why**: the slot's ceiling bound before the ESP32's window for code run from flash (74 % used,
  about 240 KB of window left at the ceiling); the storage held 7.9 MB for 608 KB used. Moving 1 MB
  per slot from the storage to the slots makes the code window the first limit.
- **Cost**: one USB flash per box to move it (after an update over the air to a release with the
  complete backup, spec 108, so that the backup holds the recipes, energy and accounts), its storage erased, the backup restored and the Sowel
  link made again (the link is not in the backup); a box updated over the air keeps 4 MB slots
  until moved.
- **Replaces**: D25's slot and storage sizes and D131's byte figure; their other content stands.
- **Checked by**: `crates/core/tests/update.rs` (5 MB accepted, 5 MB + 1 refused, a 4 MB adapter
  refuses 4 MB + 1), `storage_mount.rs` (trailer 0xD000), `box_script.rs` (`--keep-storage` and the
  table), `box_session_script.rs` and `release_script.rs` (ceiling at 4,718,592), QEMU's data
  partition made with the computed trailer.

## D137: The backup holds the installed recipes, the energy counters, the accounts and the link setting (spec 108, replaces D56's "never" and D121's energy exclusion)

- **Date**: 2026-12-06, the user's decision (before the 5 MB slots of spec 107).
- **Decided**: archive format 1 and its rules stay; its closed list gains `energy.json` (plain),
  `auth.json` and `users.json` (encrypted), `link.json` (plain, the network setting `auto`,
  `wifi` or `ethernet`; the box's `/data/network.json`) and, as a bounded family, `scripts/<id>.srs`
  (plain, signed files, at most 8, ids `[a-z0-9-]` of 1 to 32 characters). A restore always brings
  the recipes and the energy counters back (a box script the archive lacks is kept, an archive
  without the new entries changes none of them); the accounts only with `?accounts=true`, both
  files together and an account in the first (the box never returns to its first setup through a
  restore); `link.json` only with `?wifi=true`, the box's hardware link travelling with its Wi-Fi.
  Only the Sowel link (`sowel.json`) stays out. The archive's bounds are 22 files, a 48-byte name
  buffer, an 8192-byte manifest and one bound per entry.
- **Why**: a box restored on an empty storage (replaced, or moved to other slots) lost its
  installed recipes (the instances stopped on `Recipe not found`), its counters, its accounts and
  its link setting. D56 left the accounts and the network setting out ("never") and D121 left the
  counters out; the first is replaced for accounts and link, the second for the counters.
- **Alternatives**: a new format (an older release refuses an unknown file name anyway, as it did
  for the modes and the dashboard); accounts restored by default (a restore on the same box would
  change its passwords without being asked).
- **Checked by**: `crates/core/tests/full_backup.rs` (the complete-backup tests),
  `full_backup_api.rs`, `crates/host/tests/full_backup.rs`, `BackupPage.test.tsx`, and the box pass
  of spec 108.

## D138: Ethernet runs when a cable is there at boot; a lost cable restarts once on Wi-Fi (spec 109, replaces D24's "Wi-Fi first" and D33's "`ethernet` starts no link")

- **Date**: 2026-12-06, the user's decisions after the probe image of the same day (the debug box,
  cable to the router: IP101, PHY address 1, MDC 23, MDIO 18, the clock in on GPIO0, the PHY
  powered by GPIO5 high, link up 100M full in 3 s, an address by DHCP).
- **Decided**: the radio image holds both links and runs one, chosen at boot as D24 says. With
  `auto` it powers the PHY and waits up to 5 s for the link (the cable test); `ethernet` starts
  the link without waiting; `wifi` never powers the PHY. When the choice is Wi-Fi the Ethernet
  driver is stopped and freed and GPIO5 driven low before the Wi-Fi starts. A first install by
  cable needs no Wi-Fi step (no hotspot, the first account within the 10 minutes, the box at
  `solite.local`); on `auto`, with no Wi-Fi settings, inside those 10 minutes, no address within
  60 s opens the setup hotspot instead. The box answers `solite.local` as well as
  `solite-<6 hex>.local` (a delegated mDNS host name, added only when nobody answers it within
  2 s), one name on both links (from the Wi-Fi station's MAC, read from the eFuse). On `auto` with
  Wi-Fi settings stored, the link down for 60 s in a row restarts the box with the supervisor's
  reason `cable-lost`: not counted toward the safe mode, and **at most once per power-on** (a mark
  in the supervisor's RTC record keeps `auto` on Wi-Fi, without the cable test, until the next
  power-on), so a box whose cable comes and goes never loops. Without Wi-Fi settings, or with
  `ethernet`, it waits for the cable. On an Ethernet boot no radio of the ESP32 feeds the random
  generator, so the hardware entropy source (`bootloader_random_enable`) stays on for the whole run
  (the Wi-Fi never starts in that boot, except the first install's fallback, which switches it off
  first); spec 021's switch around the network's formation keeps its rule on Wi-Fi. A cable that
  gives no first address within 60 s on `auto` with Wi-Fi settings stored also restarts onto Wi-Fi,
  under the same mark (a first install that fell back to the hotspot would otherwise be stuck on a
  cable without DHCP at the next power-on). A boot that does not use the Ethernet drives GPIO5 low.
  Freeing the Ethernet for a Wi-Fi boot deletes the MAC and PHY objects after the driver's drop:
  esp-idf-svc 0.53 uninstalls the driver but never deletes them, which kept about 13 KB of
  internal RAM (the DMA buffers and the receive task) on the box. The serving
  loop (server, live seat, SNTP, mDNS, the clock wait, the snapshot) runs on whichever link is up.
  The `Host` rule of the home's network accepts `solite` and `solite.local` (not the other home
  suffixes: a router's `solite.lan` is always another device) always, not only while the box holds the alias: the alias's state lives in the
  firmware's serving loop, and passing it to every request's `Host` check would thread state
  through the core's API for no gain, since `solite.local` is a local mDNS name that no outside DNS
  gives, so accepting it opens no DNS rebinding; a box that lost the alias to another simply never
  receives a request for it from a browser that resolved the name.
- **Why**: the annex's box is often next to the router; plugging a cable and power is the shortest
  first install. A lost cable on a box that has Wi-Fi settings should not leave it unreachable,
  and a hot switch between links is the untested state D24 avoids: a restart is one tested path.
  The once-per-power-on cap bounds the restarts a faulty cable can cause.
- **Alternatives**: a hot switch to Wi-Fi without a restart (more states, both drivers' memory at
  once); a restart on every loss (a flapping cable could restart the box every minute); the alias
  `solite.local` always taken (two boxes on one network would fight for it).
- **Replaces**: D24's "Wi-Fi is built first" (both are built) and D33's "The setting `ethernet`
  starts no link in this image"; D24's one-link rule, the choice at boot and the budget of the
  larger link stand.
- **Checked by**: `crates/core/tests/network.rs` (the choice with the cable, the cable test, the
  lost-cable and no-address rules, the alias, the lines, one name on both links, the clock gate),
  `crates/core/tests/lan_api.rs` (the alias as a `Host`), `crates/core/tests/supervisor.rs`
  (`cable-lost` not counted, the mark until the next power-on,
  the safe mode kept), `crates/core/tests/network_status.rs`, `ResourcesCard.test.tsx`,
  `crates/host/tests/box_script.rs` (an Ethernet boot's log), and spec 109's box pass on
  2026-12-06: a cable at boot (Ethernet, both names resolving, the interface over the cable), the
  cable lost for 60 s (the restart onto Wi-Fi), a power-on back to Ethernet, a blank box installed
  by cable through `solite.local`, and `auto` with no cable at a power-on (Wi-Fi, GPIO5 low). No
  panic or update restart on Ethernet was run.

## D139: The scripts' runtime limit lowered to 732 KB (spec 111)

- **Date**: 2026-12-06, the user's decision (option A).
- **Decided**: `SHARED_MEMORY_LIMIT` goes from 784 KB to 732 KB (52 KB less, a multiple of 4 KB).
  The PSRAM worst case reads 2040 KB of 2048 KB, a margin of **+8 KB** (was −44 KB since spec 099's
  three stacks met D129's live seat and spec 095's workers). Nothing else changes: the recipes' share
  stays 224 KB (229,376 B), the engine's ceiling and the stacks are untouched.
- **Why**: a worst case below zero is a box that may run out of PSRAM when every bound is full at
  once; the scripts' line is the one with the most slack, since eight recipes at 224 KB were never
  held together.
- **What a recipe loses**: nothing of its own share; the eight together have 52 KB less room, so
  the install admission (limit less 160 KB, now 572 KB) refuses a recipe a little earlier in a
  home full of large scripts.
- **Alternatives**: accept the negative margin (it is on paper, the real use is lower); lower the
  engine's ceiling (a larger change, bounds in the core).
- **Checked by**: `memory_worst_case.rs`, the script recipe tests, QEMU's script phase.

## D140: The box keeps its health over time: 48 half hours in RAM, 30 day summaries in a slot file written once a day; the interface's budget 200 KB (spec 112)

- **Date**: 2026-12-07, decided while building spec 112 (the user asked for it on 2026-12-06,
  "with a careful experience").
- **Decided**: the engine's loop takes one sample a minute under the home lock it already holds:
  the free internal RAM and PSRAM from the home's memory probe, the longest home-lock wait of that
  minute (a second maximum in the load meter, taken and reset by the sample), the flash writes
  since boot and the Wi-Fi RSSI from a feed the box gives, the Ethernet's up or down from the
  active link (up while it has a speed). The samples fold into 48 half hours (the lowest memories,
  the longest wait, the lowest RSSI or the minutes down), a fixed ring of 768 bytes lost at a
  restart, and into today's summary. At the local midnight of `home.timezone` (or, when the clock
  is set late, at the first dated sample, for the date the engine started on) the day closes into
  a ring of **30 fixed records**, written to **`health.json` once a day**: on the box in its own
  slot file `health.slots` (spec 089's format: two slots of 2 sectors, 16 KiB, kept open like
  `energy.slots`, so FatFS's `max_files` goes from 7 to 8), compact rows of about 2 KB (at most
  8,128 bytes). A stop that saves also writes the day so far, and the next start continues that
  record; a crash or a power cut loses the figures since midnight, never a closed day. Each start
  of the engine adds one restart to its day with the supervisor's boot cause; the starts that
  ended before their first sample (a crash loop into the safe mode) are counted at the next
  first sample from the supervisor's kept record (its boots since the power-on, against the run
  the file holds). A day that changed link keeps both figures (a lost cable's minutes down beside
  the Wi-Fi's RSSI). The file is written and read typed, never as a JSON tree (its small nodes
  would go to internal RAM on the box). The card shows by default the verdict and the four lines,
  over 24 h or 30 days, the per-day table behind a closed disclosure (the user, 2026-12-07). `GET
  /api/v1/system/health` (Solite's own, administrator) serves the half hours, the days newest
  first, the colour limits and a verdict the core computes ("stable over N days" or the worst
  signal). The Resources page shows it in a "Health over time" card. **The interface's first-load
  budget goes from 170 to 200 KB gzip** (`ui/scripts/check-bundle-budget.mjs`), since the 5 MB
  application slots of spec 107 (D136) left the image room; the first load stays measured by the
  same check, and the bound on the whole interface packed in the image (`crates/ui-embed/tests/embed.rs`,
  the budget plus the hotspot's 10 KB) goes from 180 to 195 KB (188,942 B with the card; 195 rather than the budget plus 10 KB, so a lazy chunk that grows is still seen).
- **Why**: the month in an annex must answer "does it hold?"; a slow leak or a box that degrades
  is only seen as a trend, and the serial `heap:` lines need a cable. Once a day keeps the flash
  wear at one sector pair a day; the slot file keeps a power cut from tearing the directory; the
  minute's lowest from a sample, not ESP-IDF's minimum since boot, which cannot be reset.
- **Alternatives**: the history of spec 067 for these series (its 8 series are the equipments';
  taking 4 would starve them, and it keeps means, not lowests); a write every half hour (48 writes
  a day for a figure read once a day); a plain file written by rename (a power cut during the
  rename could lose the directory entry, the risk spec 089 removed); the days in `energy.slots`
  (a region more changes its size, and a remade file would lose the counters).
- **Checked by**: `crates/core/tests/health_trends.rs` (the half hours, the day's close at midnight,
  a time zone change and a late clock, a restart merged, the starts that crashed before their first sample and a new power-on's, a lost cable's minutes kept on Wi-Fi, the flash writes per day, the four named
  reasons, the ring at 30, the file, the verdict and its thresholds, the answer),
  `crates/core/tests/health_trends_home.rs` (the probe, the feed and the link, the saver's one
  write a day and the stop's, the read back, the route), `crates/core/tests/memory_worst_case.rs`
  (30 days of the longest rows and every half hour, 1,860 bytes more, under the ceiling, which was
  not raised), `HealthTrendsCard.test.tsx`.

## D141: The health's alarm on the internal RAM is a field limit in %, apart from the development margin; an update's minutes are left out

- **Date**: 2026-12-08, decided by the user after the 0.14.1 update showed "Critical" on the
  debug box ("il ne faut pas confondre surveillance et décisions de marge pendant le dev").
- **Decided**: the Resources card's internal RAM is orange under 15 % of its total free and red
  under 10 % (about 57 and 38 KB of the box's 379 KB; those KB when the total is unknown), the
  dashed line at the red limit. The 64 KB reserve (D27) stays the margin the QEMU check and the
  box runs hold while developing. While a firmware update is installed (claimed, downloaded,
  waiting for its restart) a health sample has no memories. The badge colours a `watch` verdict
  orange whatever its value; only two or more incidents in a day make it red.
- **Why**: the box ran fine at 62 KB free during the update's TLS download, yet the card read
  critical for a day and "watch" for 30. An alarm says the box is near failing (a TLS connection
  needs about 40 KB in one block); a margin says how much room the developer keeps.
- **Alternatives**: keep 80 / 64 KB (an alarm after every normal update); leave out every
  download (a recipe install and the hourly check are the box's normal life, so they count).
- **Checked by**: `crates/core/tests/health_trends.rs` (the thresholds, the answer's limits and
  floors), the unit tests of `crates/core/src/home/trend_ops.rs` (an update in progress),
  `ui/src/components/resources/health-rows.test.ts` (the badge's colour).

## D142: A run's first half hour leaves its lock waits out of the day

- **Date**: 2026-12-08, decided by the user after the 0.14.2 update read "Watch: responsiveness"
  (176 ms in the first minutes, then about 1 ms).
- **Decided**: the samples of a run's first 30 minutes give the half-hour line its lock waits but
  not the day's summary, so the verdict never reads a normal start. The memories and the other
  figures still count from the first sample (a start's memory is the box's).
- **Why**: a start reads the catalogue, joins the Wi-Fi, loads the recipes and confirms an
  update's image under the home lock; that wait is expected, and a day's figure kept 30 days made
  one update a month of "Watch".
- **Alternatives**: no exclusion (the alarm after every start); a shorter verdict window (it
  would also forget a real slowness sooner).
- **Checked by**: `crates/core/tests/health_trends.rs`
  (`the_first_half_hour_of_a_start_stays_on_the_line_but_not_in_the_day`).

## D143: The radio is silent after 10 minutes with a mains device, 25 hours without (spec 114)

- **Date**: 2026-12-10, decided in autonomy for the user's wish to see at a glance that the box
  still hears its devices.
- **Decided**: the Resources card's Zigbee line turns orange, and the badge "Watch", when no
  paired device has been heard for more than 10 minutes while at least one is on mains, or for more
  than 25 hours otherwise (battery devices and those of unknown power); counted from the last
  message, or from the engine's first turn when none came since the start. It is the radio as a
  whole: the offline rule of each device (the same two limits, Zigbee2MQTT's availability) is
  unchanged. The messages of a paired device are counted where the registry marks it seen (ping
  answers included), kept in RAM (the last one and a ring of 60 minutes, about 0.5 KB).
- **Why**: a mains device answers the pings at least every 10 minutes, so ten minutes of silence
  from all of them means the radio, not the devices; a home of battery sensors may be quiet for
  hours, and an alarm after one would be noise.
- **Alternatives**: one fixed limit (false alarms in a battery-only home, or a late alarm with a
  relay); the limit from the mains devices still online only (a dead radio turns them all
  offline after 10 minutes, the limit would then jump to 25 hours and the alarm never come; a
  relay unplugged for good gives an orange line instead, which its offline status explains); the
  silence of any single device (already the offline rule's job); a history of the
  rate (out of scope, the health lines stay four).
- **Checked by**: `crates/core/src/devices/radio_stats.rs` (unit tests),
  `crates/core/tests/devices.rs` (the limits, the recording), `crates/core/tests/api.rs` (the
  route's `radio`), `ui/src/components/resources/ResourcesCard.test.tsx`.

## D144: Pairing happens on the Devices page; the Discovery entry is a shortcut; the layout is Solite's own (spec 115)

- **Date**: 2026-12-10, decided with the user, who found that "Discovery" lost the view of the
  paired devices and that its "Set up" buttons sat away from their rows.
- **Decided**: "Allow pairing" ("Autoriser l'appairage") is the Devices page's header button; while
  pairing is open a strip shows the state, the count of devices found, the countdown and "Stop".
  A device found comes first in the list, marked "New", its row highlighted, with "Set up" on it. The
  sidebar's "Discovery" entry stays as a shortcut: it opens Devices and, for an administrator,
  allows pairing unless it is already open; the Discovery screen is gone. The layout is Solite's
  own, built from Sowel's parts (`PageHeader`, `PageHeaderButton`, `DeviceList`, the "New" badge,
  tokens): Sowel has no pairing screen to port, its Zigbee2MQTT plugin pairs through Zigbee2MQTT's
  own web page. It replaces D30's "a Discovery screen per integration in the place of Sowel's
  Integrations entry".
- **Why**: pairing is something done while looking at the home's devices; one list, with the new
  ones first, shows what was found without leaving it, and "Set up" on the row is the next step.
- **Alternatives**: keep the Discovery screen and add the paired devices to it (two lists of the
  same devices); a side panel (no room on a phone); a hint after pairing ("add it to an
  equipment"): "Set up" on the row does it.
- **Checked by**: `ui/src/components/devices/DevicesPage.test.tsx` (the strip, the marks, "Set
  up", French), `ui/src/App.test.tsx` (the shortcut).

## D145: A year of history in a file of the data partition: 32 series, 5-minute means for 7 days, one minimum, mean and maximum per day for 371 days (spec 116)

- **Date**: 2026-12-13, decided in autonomy ("prends les meilleures décisions et avance en
  autonomie"), after the spec review. It replaces D94 (the last 24 hours in RAM, 8 series of
  half-hour means), which stays as written.
- **Context**: the roadmap's row "A year of history on the box": for a month alone in an annex the
  person must read back what happened, after a power cut too. The engine's worst case had 1,447
  bytes left under its ceiling (D23, D129), so the history cannot live in RAM; the data partition
  (5.9 MB) has the room, and the energy row will build on the same ring.
- **Choice**:
  - *What*: Sowel's default rule (`src/shared/history-defaults.ts`, `history::recorded`) for the
    numeric data bound to an equipment, less the cumulative `energy` and `energy_total` (the
    energy meters'). At most **32 series** (`MAX_SERIES`); a 33rd is not recorded (a `warn` line
    once per run); a series whose binding is gone is freed when a place is wanted. A series is an
    (equipment, alias), found by a 64-bit FNV-1a hash and a 16-bit check; two that collide are not
    both recorded.
  - *Cadence and retention*: the **5-minute mean for 7 days** and the **minimum, mean and maximum
    of each UTC day for 371 days**, in `history.ring`, written once an hour (and once a day for the
    day just closed).
  - *Format*: one file of **1,130,496 bytes** (276 sectors of 4 KiB): a directory in two copies
    (sectors 0 and 1: file id, sequence, 32 entries of equipment id, alias and first hour), 168
    hour records (sector `2 + h % 168`, 32 cells of 12 `f32` means and a CRC), 53 pairs of day
    sectors A and B (group `d / 7`, 7 records of 32 cells of min, mean, max and a CRC). Every
    header and cell carries its CRC; every header the file id drawn when the file is made, so a
    torn sector reads as no data and a file made again never shows an older one's. A day closes
    from its 24 hour records read one at a time (the day's cells never held in RAM) and goes to the
    other copy of its group, so a cut never loses a closed day.
  - *The days*: the saver keeps the last closed day in RAM. On a quiet tick (no hour waiting, no
    write failed) every day before today, back to 7 days, that is not closed yet is closed; the
    first pass after the file is known is the catch-up of a box that was off at midnight. A day
    with no hour record needs none, and a day whose hours a later week overwrote (a day 7 back
    whose close kept failing) is left alone, since its record would be made of part of its hours.
    Closing at hour 23's write alone (the first version) lost a day for good when no reading came
    in that hour, which a sensor reporting hourly does; a failing close has its own retry (every
    minute) and never holds the hour writes.
  - *Writes*: whole 4 KiB sectors at aligned offsets only, through the kept-open file (D116's
    argument: no directory or allocation-table write, never synced), by three new `Storage` calls
    (`ring_size`, `ring_read`, `ring_write`), each read at most 8 KiB. About 26 writes a day; each
    hour sector rewritten once a week, each day pair about 4 times a year per copy.
  - *RAM*: one boxed array of 32 places of 64 bytes (2,048) and the closed hour (1,540), **3,588
    bytes** in the home. The hour that ends waits in the closed hour until the saver writes it; one
    that is not written by the end of the next hour is lost and logged.
  - *Reading*: the three routes of spec 067 keep their paths and shapes. A series or a sparkline
    answers `Reply::HistoryRead`: the route copies what it needs into a ticket, the home's lock is
    released, the ticket reads the ring (only the cells of its place, at most 8 KiB a call; on the
    box through the `impacts` thread, D128) and writes the answer as text a piece of about 2 KB at
    a time (D140's rule: no JSON tree, and no whole body either).
  - *The file's life*: made when missing or of another size (the free space read first; a making
    that fails is tried again once a day), never made again for an I/O error (the handle is
    reopened). A restore leaves it, the backup does not hold it, the factory reset removes it and
    raises the history's generation so that nothing a save took before the reset is written after.
  - *The making*: on the Mac `set_len`; on the box a seek past the end of the new file, then a
    sync (`firmware/src/ring_file.rs`). Read in ESP-IDF 5.5.5 (`components/fatfs/vfs/vfs_fat.c`,
    `src/ff.c`): `vfs_fat_lseek` calls `f_lseek`, which in write mode stretches the file's cluster
    chain and its size and **writes none of the data sectors**, while `vfs_fat_ftruncate` extends a
    file by writing zeros (`f_write_zero_mem`: the first version's ~25 s, an estimate from the slot
    files' 132 sectors, would have outlasted the stop's 15 s wait for the saver, which then goes on
    without its save). So the making takes milliseconds and the file's sectors hold whatever the
    partition held: the file id in every header and the CRC of every cell make such a sector no
    data (R2.2; tested with a ring made over another ring's sectors). The size is checked after the
    seek, since `lseek` does not report a disk full (it clips the size), and a file that is not
    `FILE_BYTES` is removed and the making retried after a day. The making's first write puts the new
    directory in **both** copies (the same bytes, no buffer more): an older ring's copy B, valid and
    of a higher sequence, would otherwise win over the new copy A and bring the old history back. **Not measured on the box** (no
    flash session in this change): the first box session reads `history: ring made in <ms> ms`
    (milliseconds expected); the fallback, if the seek turned out not to extend the file there, is
    the making in steps of at most 16 sectors per saver tick, the directory written last.
  - *Safe mode*: it starts no engine and no saver, so its home reads the ring's directory once at
    start (`Home::history_read_directory`, in the thread that builds the home, whose stack allows
    flash calls, D59) and the three routes serve what the file holds.
  - *Memory*: the engine's worst case, with the 32 places and the closed hour full, the saver's
    passes (a stop's write of the directory and two hours, 18.5 KB; a day's close with its hour,
    14.7 KB, measured on the Mac with the test's placeholder home counted) and the largest answers
    served, **all run with the four page clients and Sowel's full queue alive**, is **1,080,744
    bytes, 600 bytes under the ceiling of 1,081,344, which is not raised** (the peak itself is
    reached while the long lists stream, before any history pass, which with the largest history
    answer sits about 33 KB under it; the 1,540 bytes over the first figure, 1,079,204, are the
    closed hour, alive through that peak). As every figure of the worst case, the test counts one
    transient at a time: on the box the saver's pass runs beside the HTTP workers, and a stop's
    write or a day close (up to 18.5 KB) during the long lists' peak would pass the ceiling by about
    18 KB. The convention predates this change (the saver's whole saves of the other files run on
    the same thread beside the same workers); it is written here, not solved, and the roadmap's
    inbox holds it. `MAX_SERIES` stays **32**. Serving the answers
    whole did not fit (28 KB over): they are streamed, and the fixture's ballast for the short keys
    became 1,792 bytes.
- **Deviations from Sowel, written**: (1) `aggregation=raw` answers the 5-minute means (Sowel's raw
  is every reading), a `raw` range over 48 hours is answered as `1h` and the body says so; (2) the
  `min` and `max` of an hour or a day are those of the 5-minute means; (3) days are UTC, kept 371;
  (4) numeric data only, Sowel's default rule with no per-binding `historize` choice, 32 series;
  (5) an answer holds at most 600 points; (6) `status`, `retention`, `bindings`, the `PUT` flag
  and the zone history are not served; (7) `aggregation=auto` is Sowel's `autoResolution` exactly
  (the range in hours, not rounded: `raw` to 6 hours, `1h` to 168, else `1d`; for `power`, `raw` to
  24 hours, else `1h`), the box's bounds only: a `power` `auto` over more than 7 days is `1h` as in
  Sowel but holds the last 7 days of hours (the file keeps no more), and a `raw` over 48 hours is
  `1h`; (8) the hour just taken by the saver is, for the milliseconds of its write, neither in RAM
  nor in the file, so a query in that instant (the first making included) does not see it.
- **Why**: a mean per 5 minutes for a week and a day's three figures for a year give the curves
  Sowel's panel draws, in a ring the flash can take (about 1.1 MB, each sector rewritten at most
  weekly); 7 days is Sowel's raw bucket's retention.
- **Alternatives**: the history in RAM (no room, lost at a restart); a log file that grows (the
  FAT's directory written at every append, D116); the history in the backup (a year's curves in a
  file meant to move a home; left to the user's explicit need); a hash only, with no check, to find
  a series (a collision would mix two series); 24 series (not needed: 32 fit).
- **Checked by**: `crates/core/tests/history_ring.rs` (the format), `history_store.rs` (the rule,
  a simulated week, the saver, a cut, a stop, a reset, a restore, the routes and their reads),
  `history_collision.rs`, `history_logs.rs`, `memory_worst_case.rs` (the ceiling), `sowel_contract.rs`
  (Sowel's `HistoryPoint` and `HistoryQueryResult`), `crates/host/src/store.rs` (the ring calls on a
  file), `ui/src/components/history/` (the panel).

## D146: An npm flaw the parent's range keeps is fixed by an override limited to that parent (completes D107)

- **Date**: 2026-12-28, in autonomy: the nightly CI was red since 2026-12-23 on `npm audit`.
- **Context**: `@preact/preset-vite` brings `vite-prerender-plugin`, which asks for
  `node-html-parser` `^6.1.12` and through it a `domutils` with published flaws, one at least
  "high". No fixed version is in that range, so no Dependabot pull request can bring it, and a red
  audit blocks every merge. The chain is used at build time only, never on the box.
- **Decided**: such a flaw is fixed by an entry of `overrides` in the folder's `package.json`: an
  exact version, at least two weeks old, under the parent that needs it. First case:
  `node-html-parser` 9.0.20 under `vite-prerender-plugin`. The entry goes away once
  `vite-prerender-plugin` accepts a fixed version.
- **Alternatives**: `npm audit fix --force` (it takes `@preact/preset-vite` back to 2.9.4); a
  higher audit level, or no audit of the development packages (the next real flaw of a build tool
  would pass unseen); an override of `domutils` alone (`css-select` 5 asks for version 3).
- **Checked by**: `sh scripts/validate.sh --only audit`, and the interface's build and tests.

## D148: A heater, a water heater or a water valve binds one output of a multi-output relay

2026-12-28. On a relay whose orders are `state_l<n>` (D119), these three key-driven types bound both
states and no order (issue 234).

- **Decided**: a device with two on/off orders or more offers them as channels, with the switch's
  picker (the first picked until another is); the plan takes the chosen order and the data of its
  key, nothing of the other outputs, and the rest of the type's rules as before (water temperature,
  power, battery, irrigation orders). A device with one output or none is bound by the key rules
  alone. The missing bindings offered on an equipment's page are those of the output already bound;
  with several outputs bound, none of an output's. The core is unchanged: its rules serve the
  proposals, which never give these three types, and `POST /equipments` with `deviceIds` binds
  everything, as Sowel's create.
- **Why**: one radiator, one tank or one valve is wired to one output, and the other output is free
  for another equipment.
- **Alternatives**: Sowel's rule as it is (its heater takes every point of the device, its valve
  is key-driven: both outputs end in one equipment); making the three types candidate-based (a water
  heater made of a temperature sensor and a relay could no longer take the sensor).

## D149: A binding's temperature or humidity category is computed on read, and stored only when the owner chose (spec 117)

- **Date**: 2026-12-28, in autonomy (issue #239).
- **Context**: Sowel's spec 245 lets the category alone decide what a room averages. It writes the
  corrected categories in its database and repairs them at each start. On the box the homes and
  backups already stored say `temperature` for a water heater's tank, and a firmware may be rolled
  back.
- **Decided**: the effective category of a data binding is worked out on each read (choice, type
  rule, key correction), never written over the device data's. Only the owner's choice is stored,
  as `userCategory` on the binding in `equipments.json`, which older firmwares skip. In RAM it is
  4 bits per binding held in the equipment, not a field of the binding (which would grow by a
  word). The history records a reading by its declared or its effective category, so nothing
  recorded before stops being. Sowel's type rules are applied to the water heater, the pool heat
  pump and the EV charger: the API accepts the three types. A firmware older than this one skips
  `userCategory` but drops it at its next write of `equipments.json`: after a rollback, the
  owner's choices are lost.
- **Alternatives**: Sowel's repair at each start (a migration of every old file, nothing left of
  the declared category, a rollback that keeps the new names); a field on the binding (8 bytes each
  on the host, 4 on the ESP32, over the memory ceiling's room).
- **Checked by**: `crates/core/tests/measure_categories.rs`.

## D150: A plain relay is proposed as a `switch`, and the person says what it is (amends D112, D90)

- **Date**: 2026-12-28, issue #233.
- **Context**: any on/off device was proposed as a light, a valve or a pump too; "all lights on"
  would then open or start it.
- **Decided**: the proposed type follows Sowel's `suggestedTypes`: a relay with neither brightness
  nor colour is a `switch`; a device with an irrigation or flow key (data or order) is a
  `water_valve`; thermostat and shutter come before the on/off rules. "Set up" offers `light_onoff`,
  `heater` and `water_heater` for a relay, their bindings given by the proposal (`otherTypes`).
  D112's "recognition never proposes them" no longer holds for the valve. Existing equipments are
  unchanged.
- **Alternatives**: the Zigbee simple descriptor's device id (on/off light, smart plug, on/off
  output): rejected for now, Sowel does not use it, devices already stored do not have it, and
  makers set it loosely. Recomputing the bindings in the interface for the chosen type: a second
  copy of the core's rules.
- **Checked by**: `crates/core/tests/propose.rs`, `proposals.rs`, `zone_orders.rs`,
  `ui/src/components/devices/SetupModal.test.tsx`.

## D151: No Discovery entry: pairing is the Devices page's alone (amends D144)

- **Date**: 2026-12-11, the maintainer's decision (issue #222), applied on 2026-12-28.
- **Decided**: the sidebar and the drawer have no "Discovery" entry, and there is no `discovery` page:
  `#/discovery` and `#/discovery/<integration>` name no page and open the dashboard, like any such
  address. The Connections group holds Plugins and Sowel. "Allow pairing" on the Devices page is the
  way to pair from the interface; the rest of D144 stands.
- **Why**: since D144 the entry did what the Devices header button does. Sowel's Discovery lists one
  screen per integration; the box has one integration, its radio, paired from Devices.
- **Alternatives**: keep the shortcut (a duplicate that makes the menu harder to read); keep the old
  address redirecting to Devices (a route kept for no screen).
- **Checked by**: `ui/src/App.test.tsx`, `ui/src/components/layout/Sidebar.test.tsx`,
  `ui/src/components/layout/admin-nav-items.test.ts`.

## D152: Sowel's drift fails a nightly job, a Sowel type or field may be left out, and the catalog follows Sowel's category table (amends D43)

- **Date**: 2026-12-28, in autonomy (issue #238).
- **Context**: CI had no copy of Sowel, so the check compared the box with an old snapshot and
  passed while Sowel had moved (three equipment types, two fields, two renamed categories). It
  compared names only, not what a category means.
- **Decided**: (1) a workflow of its own, `Sowel contract`, runs at night and by hand against
  Sowel's `main`, where any difference from the snapshot fails; it never runs on a pull request or a
  push, and Sowel moves often: apart from `ci.yml`, its red never hides the verdict on Solite. (2) Amending D43,
  Solite may leave a Sowel equipment type or field out when `docs/sowel-subset.md` lists it with its
  reason; no equipment type is added for the check's sake. The API keeps refusing such a type with
  400 `Invalid equipment type: <type>`. (3) A name Sowel renamed is listed as a former name with the
  issue that follows it. (4) The snapshot holds Sowel's category table (its spec 268) and the check
  holds the catalog's types, units, meaning of `true` and way of counting to it; a unit kept apart
  is listed (`voltage` in mV for a battery, `brightness` without unit). The `generic` data stay
  `generic`, as the table says, and their type and unit are held by key.
- **Alternatives**: fail pull requests when Sowel moved (an unrelated change would be blocked);
  write Solite's own table of meanings (a second source, that would drift too); rename `voltage`'s
  unit or give `brightness` a `%` (a stored or displayed value would change).
- **Checked by**: `crates/core/tests/sowel_contract.rs`,
  `crates/host/tests/repo_security.rs::the_contract_job_runs_at_night_only_and_reads_sowel`,
  `crates/core/tests/equipments.rs::a_sowel_type_left_out_is_refused_400_and_a_left_out_field_is_ignored`.

## D153: Sowel's on/off names are translated where the devices are read, in the release before the one that writes them

- **Date**: 2026-12-28, in autonomy (first part of issue #237).
- **Context**: Sowel renamed `light_state` to `on_off_state` and `light_toggle` to `toggle_power`.
  The categories are stored in `devices.json` and in the backups, and a box can go back to its
  previous firmware, which would then lose the on/off state of every relay.
- **Decided**: one release reads both names and writes the box's; a later one writes Sowel's. The
  translation is at the read of `devices.json` (a restored backup goes through it), not in each reader.
- **Alternatives**: both names known by every reader (about forty places in the core and the
  interface, to undo at the second release); both parts in one release (no way back).
- **Checked by**: `crates/core/tests/on_off_names.rs`.

## D154: A light bound to several modules is one light, by Sowel's rule

- **Date**: 2026-12-28, in autonomy (issue #235).
- **Context**: the room counted such a light on when any module was on and "all lights" drove them
  all, while its tile, page, buttons and the recipes read and drove the first module only. Sowel
  settled it with its spec 266.
- **Decided**: Sowel's rule (`light-modules.ts`, `markPlugOrders`), written twice: in the core for
  the recipes and the zone's brightness, in the interface for its surfaces. `ofPlug` is computed on
  read, never stored. The recipes get it from the host (`light_on`, `light_sends`), so the scripts
  and the views they read do not change. A module whose value says neither on nor off counts as no
  reading (an unknown relay is never "off"). `offlineDeviceIds` (Sowel's field) is served in
  `statusReason`: two devices may share a name.
- **Alternatives**: every binding of the alias at the order path (a mode or an API client that names
  one alias must drive that one, as in Sowel); module fields in the recipe SDK's views (copied at
  every read, on a memory-bounded engine).
- **Checked by**: `crates/core/tests/light_modules.rs`, `crates/core/tests/zone_orders.rs`,
  `ui/src/lib/light-modules.test.ts`, `ui/src/components/equipments/lightModules.test.tsx`.

## D155: One binding plan, written twice and held by one file of examples

- **Date**: 2026-12-28 (first part of issue #240).
- **Context**: what a type may bind, and under which alias, was written in the core ("Set up") and
  in the interface (the form), with no test comparing them, and the two planned a device
  differently. Sowel settled it with its spec 267: the plan of the form is the reference.
- **Decided**: the core plans as the form does (the channels, then the key rules). Both keep their
  own code; `crates/core/tests/fixtures/binding-plans.json` holds the rules and the plans of
  example devices, written by the Rust test and read by both. A colour light proposed by "Set up"
  no longer binds its colour and colour temperature readings, as Sowel. This amends D148 for the
  water heater: on a relay with several outputs it takes its output's data and order alone, as
  Sowel (the module's power and energy count both outputs, each heater would show the other's
  watts); a heater and a water valve keep the device's other data and orders.
- **Alternatives**: one plan computed by the box and asked by the interface (the form needs the
  channels, the counts and the plan of several devices at each tick: a request each, on the box).
- **Checked by**: `crates/core/tests/binding_plans.rs`, `ui/src/lib/binding-plans.test.ts`.

## D156: One rule to find the binding that plays a role

- **Date**: 2026-12-28 (second part of issue #240).
- **Context**: about 35 places of the interface each had their own rule to find a light's state or a
  cover's position, and a light's tile took the first yes/no order for its switch. Sowel settled it
  with its spec 266.
- **Decided**: Sowel's `pointsOf` (category, then alias, then pattern), and the roles named once
  beside it in `ui/src/lib/binding-lookup.ts`. A test refuses a screen that names one of
  their categories, or that takes the first yes/no order for a switch. The zone's mean brightness and
  position and its orders keep the category alone, as Sowel. The orders that move a cover follow the
  rule too (Sowel left them, for a cover with no category that has both a `shutter2_state` and a
  `state`: the box's covers all have a category).
- **Alternatives**: the box serves the role of each binding (a field Sowel does not have); a class or
  a registry of roles (a layer for no caller, refused by Sowel too).
- **Checked by**: `ui/src/lib/binding-lookup.test.ts`,
  `ui/src/components/dashboard/EquipmentWidget.test.tsx`.

## D157: The box says it has no IPv6 address, by a vendored `mdns` component

- **Date**: 2026-12-28 (issue #204, spec 125).
- **Context**: macOS asks a `.local` name's IPv4 and IPv6 addresses and, with no answer about the
  second, waits about 5 s before it opens the page. ESP-IDF's `mdns` component 1.8.2 writes no
  negative answer (RFC 6762, section 6.1), and no setting makes it.
- **Decided**: the component is vendored in `vendor/mdns` with one change: an NSEC record ("type A
  alone") takes the place of an AAAA answer that gives no record, when the name has an IPv4 address
  and no IPv6 one. It covers the box's name and `solite.local`, on Wi-Fi and Ethernet. The copy is
  dropped when Espressif's component writes the record. Until then an upgrade of the component is a
  copy of the new release with the change applied again.
- **Replaces**: D132's sentence that a negative answer for `AAAA` "is not offered by the component
  and stays out". The rest of D132 stands.
- **Alternatives**: an IPv6 link-local address announced for both names (Macs would then try IPv6
  first, the HTTP server answers IPv4 only); a responder of our own on 224.0.0.251:5353 (it shares
  the port with the component).
- **Checked by**: `crates/host/tests/mdns_nsec.rs`.

## D158: The box uses Sowel's on/off names, and its file keeps the former ones (follows D153)

- **Date**: 2026-12-28 (second part of issue #237); the file on 2026-12-29, the user wanting one release.
- **Context**: D153 made the box read `on_off_state` and `toggle_power`. A relay's order now takes the
  name the room's heating on / off and a thermostat's `power` alias go by. A box can go back to its
  previous firmware, 0.14, which knows `light_state` and `light_toggle` alone.
- **Decided**: the box serves and uses Sowel's names everywhere but in `devices.json` (and so in a
  backup), which is written under the former names and read under either. A box goes back to 0.14, or
  restores its backup there, with its devices, their equipments and their on/off, and the release needs no
  other one first. (Two other changes of the release do lose something on the way back: what the owner
  said a reading measures, D149, and an energy total when a main meter waited for a place, D161.) The file
  takes the new names in a later release, once no box in use can go back to 0.14 (a box reads both
  since D153). As Sowel's `plugRelayAlias`, the on/off of a relay (a device that reads
  `on_off_state` and has no setpoint) bound on a thermostat is `state`, not `power`. The room's
  heating on / off reaches a `toggle_power` order of a thermostat device bound under `power`.
- **A thermostat's reading**: `on_off_state` is bound on a thermostat from a thermostat device only,
  under `state` (Sowel's `bindsOnOffOf`), so that its buttons can turn it off. A thermostat that
  exists and whose own device has an on/off is offered that reading as a missing binding.
- **Replaces**: D153's two releases. The rest of D153 stands: either name is read.
- **A page left open** in a browser across the update from 0.14 is the interface of 0.14: it counts a
  room's lights wrong until it is loaded again.
- **Differs from Sowel**: Sowel goes by the category alone, after hiding the relay's category when a
  thermostat device is bound beside it; a relay alone on a thermostat is reached there, and not on
  the box, whose equipments keep their behaviour. A thermostat's own on/off bound before this release
  is under `state`, the alias suggested then, and stays out of reach, as it was; one its owner named
  `power` by hand is now reached.
- **Alternatives**: the new names in the file, one release after D153's, with a `minVersion` that sends a
  0.14 box through 0.15.0 by hand (two releases, and a step for every owner; the first form of this
  decision); hiding the relay's category as Sowel's `withoutPlugRelay` does (a second view of the same
  order, for the one rule that needs it).
- **Checked by**: `crates/core/tests/on_off_names.rs`, `crates/core/tests/zone_orders.rs`,
  `ui/src/components/equipments/bindingUtils.test.ts`,
  `ui/src/components/equipments/AddBindingModal.test.tsx`.

## D159: A script is told whether a motion sensor saw motion before its report

- **Date**: 2026-12-28 (issue #257).
- **Context**: Sowel's `motion-light` 1.1.3 leaves the lights off after its safety auto-off while a
  sensor is stuck on motion, and switches them on again when a sensor goes from still to motion. It
  reads `previous` of Sowel's `device.data.updated`, which Solite's scripts did not get.
- **Decided**: the event keeps whether the previous value said motion, by the rule of the zone's
  aggregate, and `onMotionReport` gives it as its third argument (`null` when the data had no value).
  A script on a box that does not give it reads `undefined`: the lights then wait for the zone to be
  still or for a button.
- **Alternatives**: the whole previous value in the event (6.5 KB more at the engine's worst case,
  which has 600 bytes left under its ceiling); the script remembers what each sensor said (it knows the equipment only, and one
  equipment can hold two sensors: a stuck one would pass for somebody); the sensor's id as an
  argument (the script would still not know a sensor silent since its start).
- **Checked by**: `crates/core/tests/events.rs`, `crates/core/tests/motion_light.rs`,
  `crates/core/tests/motion_light_dimmable.rs`, `crates/core/tests/shim_golden.rs`.

## D160: One table of contracts in the core, which the interface loads (amends D155)

- **Date**: 2026-12-28 (spec 127; Sowel's spec 271), decided in autonomy.
- **Context**: what a type binds, and under which alias, was spread over seven tables in two
  languages. D155 held their results together with examples; nothing compared the tables with Sowel's.
- **Decided**: `crates/core/src/equipments/contracts.rs` is the one table; `rules.rs`, `candidates.rs`
  and `propose.rs` read it. A core test writes it as `ui/src/lib/equipment-contracts.json` and fails
  when the two differ. The plan itself stays written twice, as D155. The table has what a device of the
  box can give: the keys and categories copied from Sowel that no device of the box has (`R1` to `R4`
  elsewhere than on a gate, `power1`, `shutter1_state`, the `pool_*` categories...) are gone.
- **Alternatives**: Sowel's table copied whole, with its presence and naming marks (nothing on the
  box reads them); the table in JSON, parsed by the core (memory at each read, or a build step); a
  route that serves it (a request before every form).
- **Checked by**: `crates/core/tests/binding_plans.rs`, `crates/core/tests/rules.rs`,
  `ui/src/lib/binding-plans.test.ts`.

## D161: A new equipment binds the readings of its device that count it alone, and no counter is erased for another (amends D121)

- **Date**: 2026-12-28 (spec 127; Sowel's spec 271, FR2), decided in autonomy; the energy places on
  2026-12-29, after the review.
- **Context**: a plug or a light on a metering relay did not show its power, a shutter not its battery.
  Sowel binds them on new equipments. The box has bounds Sowel has not: 5 energy meters (D121) and 32
  history series (D145).
- **Decided**: the contracts have these readings (the table is in spec 127, R3). An equipment that exists
  changes only when its owner accepts the missing bindings. On a relay with several outputs, the
  power and energy of the whole module go to no equipment on one output; a ventilation on both outputs
  has them. A heater does not take what its relay measures, which drives the pilot wire. A type whose job
  is not to measure leaves out the power and energy of a device when another equipment reads one of them.
  An order with a category other than an on/off is told by it, not by its key. These rules are those of
  Sowel's `binding-plan.ts`. `voltage` and `current` are bound on the main
  and the production meter only, whose number is one each.
- **The five energy places**: an equipment that is counted is never displaced, so D121's precedence of the
  main meter goes. `switch` and the types that have an `energy` beside their job leave two places
  (`HOUSE_METER_PLACES`), less those the main and the production meter hold: a home has one of each at
  most. An equipment already counted keeps its place, whatever its type.
- **Why**: a total is kept in `energy.json` alone. A meter that took the place of another erased its hour, day,
  month and year for good, and going back one version did not bring them back; at the first start after
  the update it could do so with nothing changed by the owner.
- **Alternatives**: `voltage` and `current` on every type, as Sowel (two more series for each plug, and the
  33rd is not recorded); no `energy` on the relays (the figure Sowel shows for them, missing); the readings given
  to the first equipment of the relay (each output would show the watts of both). For
  the places: a meter displaces the last light or relay counted (the first form of this change; it erased a
  total); no places kept (five lights, and the main meter waits); more places (each is memory and
  file, D121). A home whose five places are taken when its main meter is made (by an
  older release, or by meters) keeps it waiting: its owner frees a place by removing an `energy` binding.
  The page of an equipment that waits shows no total and does not say why, as before; the log does.
- **Compatibility**: the categories sent are known to every Sowel that attaches a box. The interface reads the
  state of a gate under `gate_state` and `opening_state`; the box sends the second (D162). A box that goes back to
  0.14 while its main meter waits for a place gives it that of the last other meter, whose totals are erased.
- **Checked by**: `crates/core/tests/{binding_plans,propose,energy_counters,sowel_contract}.rs`,
  `ui/src/components/equipments/bindingUtils.test.ts`, `ui/src/components/dashboard/gate-state.test.ts`.

## D162: The state of a gate and of a pool cover is sent as `opening_state`

- **Date**: 2026-12-29 (spec 128; Sowel's spec 271), decided in autonomy.
- **Context**: Sowel has one category for a thing that opens. The interface reads it since spec 127.
- **Decided**: the two virtual bindings have the category `opening_state`. Their id, key, alias, type and
  values stay. The interface goes on reading `gate_state`, for a box that goes back.
- **A page left open** in a browser across the update from 0.14 is the interface of 0.14: it shows a gate
  as unknown until it is loaded again. Accepted (2026-12-29, the user wanting one release): nothing is
  stored and nothing is sent wrong.
- **Alternatives**: one release after spec 127, so that every open page knows the name; both names at once
  (two bindings for one state, counted twice by the status rule).
- **Checked by**: `crates/core/tests/gate.rs`, `ui/src/components/dashboard/gate-state.test.ts`.

## D163: The live link is open at `connected`, and its reads leave a worker free (audit of 2026-12-29)

- **Date**: 2026-12-29, decided in autonomy, as D164 to D175.
- **Context**: the box refuses a token or a fifth screen after the handshake, so a link counted open
  at the handshake read the whole home again every second. A read refused twice was lost, and an older
  answer could undo a newer event.
- **Decided**: a link counts as open at the box's `connected` message (or after 10 s). The reads of a
  reconnection go three at a time, and one with no answer is tried again a bounded number of times. The
  screen sends a `ping` when it comes back to the front, and the box answers `pong`.
- **Alternatives**: a fixed wait after 1013 only (the token's refusal stays open to the loop); one read
  at a time (a hung one blocks the others); all thirteen at once (the box has four workers, and none
  is left for an order).
- **Checked by**: `ui/src/store/useLive.test.ts`, `crates/core/tests/live.rs`.

## D164: An offline equipment shows Sowel's offline tile, and a refused order one line (amends D104)

- **Date**: 2026-12-29.
- **Context**: the dashboard kept the last values and the controls of an equipment that is offline, and
  said nothing of an order the box refused. Sowel has an offline tile since 2026-12-27.
- **Decided**: Sowel's tile, ported. A refused order is said for 5 s at the bottom of the screen.
- **Alternatives**: a badge over the stale values (they still read as true); Sowel's line for the outcome
  of an order (far larger, and the box answers after the outcome); an `equipment.order.failed` shown on
  the screen (it can only be about somebody else's order).
- **Checked by**: `ui/src/components/dashboard/OfflineTile.test.tsx`, `ui/src/pages/DashboardPage.test.tsx`.

## D165: The boot marker and a witness of the home are kept in NVS (amends the decisions that name `/data/booting`)

- **Date**: 2026-12-29.
- **Context**: the boot marker was a file made at each start and removed 10 minutes later. Each time, the
  one sector of the FAT that names every file was rewritten: a power cut then could lose them all, and the
  box showed an ordinary first install.
- **Decided**: three flags in the `nvs` partition, namespace `solite`, written only when they change:
  `booting`, `home` (the box holds an account or a device) and `lost`. The home is lost when `home` is set
  and both `auth.json` and `devices.json` are gone; the first-start page says so until an account is made.
  The partition is erased only when ESP-IDF says that it cannot be used. The radio's calibration stays
  out of it (`CONFIG_ESP_PHY_CALIBRATION_AND_DATA_STORAGE=n`): starting NVS would otherwise change how the
  Wi-Fi starts.
- **Consequences**: the marker is no longer one of the writes `box.sh saves` counts. A box cut from power
  before an update is confirmed goes back to an image that finds no marker file, so pairing opens for
  180 s.
- **Alternatives**: RTC memory (lost with the power, the case that matters); a file in the image slots
  (still a FAT); refusing the first install of a lost home (it must stay possible).
- **Checked by**: `crates/core/tests/flags.rs`, the `flags check:` line of `scripts/qemu.sh`.

## D166: A device with no order does not rewrite its endpoint

- **Date**: 2026-12-29.
- **Context**: each button of a remote can speak from its own endpoint: `devices.json` was rewritten
  at each change of button.
- **Decided**: the endpoint of a device with no order is followed in RAM and saved with the next change of the
  definitions.
- **Alternatives**: never remembering it (a ping, or an order added later, would go to endpoint 1); keeping
  the first one (stale afterwards).
- **Checked by**: `crates/core/tests/devices.rs`.

## D167: An installed box that has only its cable keeps it (amends D138)

- **Date**: 2026-12-29.
- **Context**: after a general power cut the router starts later than the box. With no link within 5 s
  the box went to a Wi-Fi it has no settings for, until the next power-on.
- **Decided**: on `auto`, with an account and no `wifi.json`, the box starts the Ethernet and waits for it
  without limit. It opens no hotspot. A damaged `wifi.json` keeps the former path, whose hotspot repairs it.
- **Consequence**: such a box is moved to Wi-Fi by USB (`box.sh wifi`) or by a factory reset.
- **Left**: a box with old Wi-Fi settings, whose router gives no link within 5 s of a power cut, still goes
  to Wi-Fi until the next power-on.
- **Alternatives**: a hotspot at each power cut (an installed box open to the street); both links at once
  (against D138).
- **Checked by**: `crates/core/tests/network_return.rs`.

## D168: The cable is tried again from a Wi-Fi with no address (amends D138)

- **Date**: 2026-12-29.
- **Context**: a box that a lost cable put on Wi-Fi stayed there until the next power-on, even with a Wi-Fi
  that no longer exists.
- **Decided**: after 10 minutes with no address it restarts to test the cable, then waits 1 h, 2 h and
  4 h between two tries. A box that never lost a cable since its power-on never does it. The restart has
  the reason `cable-lost`, which 0.14 knows.
- **Alternatives**: a try every hour (48 restarts a day at worst); a restart for any silent Wi-Fi (a router
  switched off would restart every box).
- **Checked by**: `crates/core/tests/{network_return,supervisor}.rs`.

## D169: A calm day forgets the safe modes, and a server held from the network is not the engine's fault (amends D58, D109)

- **Date**: 2026-12-29.
- **Context**: the third safe mode since the power-on lasted 24 h, however old the first two were. And a
  client that sends a byte a second, with no password, could hold the server until the box entered it.
- **Decided**: 24 h of normal running with no counted restart start the waits again at 1 h. An ordinary
  body has 10 s in total to arrive. The reasons `workers-stuck` and `server-stuck` restart the box but are
  not counted toward the safe mode; they are spaced by 10 min, 1 h, then 4 h (10 min in safe mode). A live
  thread still while the health call fails is given 420 ticks, then the restart is `server-stuck`. The
  record in RTC memory grows from 24 to 32 words; 0.14 reads the first 24.
- **Consequence**: a real fault of the server, and not an attack, can leave the interface down for up to 4 h
  at a time. The automations run.
- **Alternatives**: no restart at all (a real hang would last); a new format of the record (0.14 would
  drop it).
- **Checked by**: `crates/core/tests/{supervisor,watch,body_drain}.rs`.

## D170: A box that serves no home says "come back", and its devices are offline (amends D129)

- **Date**: 2026-12-29.
- **Context**: the bare safe mode knows no token, and closed Sowel's link with 4001, which Sowel takes as
  revoked for good. In every safe mode the radio is stopped, and the devices still read online.
- **Decided**: while the home is not loaded, `/ws` closes with 1013 and the routes behind the gate answer
  503. Out of the normal mode, a device heard once reads `offline`, in memory only.
- **Alternatives**: saving that status (flash writes, and a false one after the restart).
- **Checked by**: `crates/core/tests/{sowel_link,safe_mode_devices}.rs`, `crates/host/tests/ws.rs`.

## D171: Several orders on the way at once, and the newest one replaces the one that waits (amends D16)

- **Date**: 2026-12-29.
- **Context**: orders went one at a time and their 12 s ran from the moment they were given: one device out of
  reach made every order behind it expire. A radio error during an order left its place taken, and every
  later order was refused.
- **Decided**: up to 8 commands at once, 6 at most for the recipes and the modes, so that two stay for the
  API. One device, or the two relays of a ventilation, takes one order at a time, in their order. An order
  nobody waits for has its 12 s from the moment it is taken, and waits 2 minutes at most. A new order
  removes the waiting one of a recipe or a mode for the same equipment and alias; a person's order also removes
  those that would undo it on the same output. A toggle neither replaces nor is replaced, but by a
  person's order. The place of an order is given back whatever ends it.
- **Consequences**: the modules of one light leave in order and no longer wait for each other. The answers
  come together too: from 8 callbacks waiting to be read on, nothing more is sent before they are, and what
  became of a message sent is no longer kept (lost answers had a lamp's order sent twice, or said failed).
- **Alternatives**: only moving the start of the 12 s (nothing lost, but an order up to 6 minutes late).
- **Checked by**: `crates/core/tests/{orders,engine,memory_worst_case}.rs`.

## D172: A failed order is told, and never sent again (keeps D16; differs from Sowel)

- **Date**: 2026-12-29.
- **Context**: an OFF lost on the radio stays lost: the lamp or the valve stays on. Sowel sends the last
  unconfirmed order again when its device comes back within the hour.
- **Decided**: the box does not. The log of the recipe that gave the order says `Order not confirmed`.
- **Why**: a lamp put back on at its wall switch cannot be told from the end of a power cut: the late OFF would
  go to the person who has just turned it on. It was built with four guards (the reading unchanged, the recipe
  idle, nothing newer, the order still useful), and proved wrong with the real `schedule-on-off`.
- **Consequences**: a radio that dies in a quiet moment is found dead by the next orders, which are lost
  with it, for devices in reach too; so is a recipe's order when the radio takes over 2 min to start.
- **Alternatives**: Sowel's rule (offline, then online), which has the same hole; an order kept in flash.
- **Checked by**: `crates/core/tests/engine.rs`.

## D173: A lost radio link is the error of the next poll

- **Date**: 2026-12-29.
- **Context**: the link says once that it is lost. When it said so while an order, a state read or a ping was
  sent, the error was swallowed, and the radio stayed dead in silence.
- **Decided**: the session remembers it, and the next poll of the radio returns it: the radio is restarted. A
  state that cannot be read back after an order no longer ends the loop by itself.
- **Alternatives**: ending the loop at any failed read (one slow answer would restart the radio).
- **Checked by**: `crates/core/tests/{engine,orders}.rs`.

## D174: A start puts right what an absence left running (amends D113)

- **Date**: 2026-12-29.
- **Context**: `schedule-on-off` never switched off a window whose end passed while the box was off, as
  Sowel's; the timer of `state-trigger-light` was lost by a power cut, the state being written hourly; and
  without a clock the schedules stopped in silence.
- **Decided**: a script's state with `status: "running"` or an `expiresAt` is written 2 s after it changes,
  at most 48 times in 24 h, then hourly. A running window's state survives a change of settings, a script
  update or failure, and a restart; never a disable, a new install or the failure after the last restart by
  itself. At its start `schedule-on-off` 2.0.4 sends one OFF for
  a missed end, only to what the window switched on and is still listed (`order` takes an optional list of
  ids of the slot). While the clock is not set, the log of the recipe and `clockSet: false` of a signed-in
  `/health` say so.
- **Consequences**: the OFF of a missed end is given once (D172): a device that does not answer then
  stays on. About 150 more erases a day for a usual file, 1,344 at worst. A box that was off cannot
  know what a person did meanwhile: the OFF then undoes it.
- **Alternatives**: replaying the missed ON; an OFF at each start outside a window; keeping the state
  across a disable (it switched off a lamp somebody else had ordered since).
- **Checked by**: `crates/core/tests/{schedule_on_off,state_trigger_light}.rs`.

## D175: An offline contact says nothing of its gate (differs from Sowel)

- **Date**: 2026-12-29.
- **Decided**: a contact whose device is offline counts as unknown: the gate reads `open` if another contact
  says so, else `unknown`. The clients are told when it goes silent and when it is back.
- **Why**: a sensor with a dead battery left the gate `closed` for ever.
- **Alternatives**: unknown as soon as one contact is offline (it would hide a leaf known to be open).
- **Checked by**: `crates/core/tests/gate.rs`.

## D176: A replaced refresh token gets the same pair again for 60 s (differs from Sowel)

- **Date**: 2026-12-30.
- **Decided**: while neither token of a renewed pair was used, the refresh token it replaced answers that
  same pair, for 60 s. A logout (with either token), a password change, a change of role or `enabled`, a
  deletion, a reset or a restart ends it with its session. One per session, in RAM only, never logged. In
  the interface, a page refused a renewal takes the tokens another tab wrote meanwhile.
- **Why**: a wall tablet on a weak Wi-Fi that lost one answer was logged out, and so were two tabs that
  renewed at once.
- **Consequences**: a refresh token stolen and replayed within 60 s, before the owner's next request,
  gets the pair.
- **Alternatives**: a fresh pair, dropping the unused one (two requests in flight would revoke each
  other); keeping the old session open (it takes one of the 8 places).
- **Checked by**: `crates/core/tests/auth.rs`, `ui/src/store/useAuth.test.ts`.

## D177: A release needs a green run of the CI on its commit

- **Date**: 2026-12-30.
- **Decided**: the jobs `firmware` and `sign` refuse a tag unless the newest run of `ci.yml` on its commit
  that gave a verdict (a pull request's aside) is a success (`scripts/release-verdict.sh`).
- **Why**: only the ancestry on `main` was checked: a red `main` could be signed and offered to the boxes.
- **Consequences**: the tag waits for the run of the merge. A push to `main` runs neither the slow tests nor
  QEMU (the night does): the release skill's full check still covers them. A new advisory also blocks.
- **Alternatives**: the checks again inside the release (20 to 40 minutes, a second copy of the CI's
  setup); a full run required before every tag.
- **Checked by**: `crates/host/tests/release_workflow.rs`.

## D178: The checks say what they skip

- **Date**: 2026-12-30.
- **Decided**: the core's tests always run with the script recipes' feature. `engine/` and `history/` are
  critical paths of `scope.sh`, whose paths must exist. The 195 KB budget of the whole packed interface is
  checked with the first load's. `#[ignore]` means slow only; the test that calls GitHub runs by hand. The
  core and the recipe SDK refuse `unwrap`, `expect` and `panic!` outside tests at the lint.
- **Why**: each was a rule written down and checked by nothing: 37 test files were skipped in silence.
- **Alternatives**: a second kind of ignored test, which every verdict would have to filter.
- **Checked by**: `crates/host/tests/{rust_tests_script,scope_script,ignored_tests,repo_security}.rs`,
  `ui/src/bundle-budget.test.ts`.

## D179: A restore reads the home's files before it replaces them

- **Date**: 2026-12-30.
- **Decided**: the staged devices, zones, equipments, modes, recipes and settings are read with the types a
  start uses, one element at a time; one this version cannot read answers 400 and changes nothing. The
  thread of a restore has 16 KB of stack (10 KB for an export).
- **Why**: a box one version back accepted an archive it could not start on, then refused a new restore in
  safe mode.
- **Alternatives**: loading the staged home whole (over the restore's 32 KB bound).
- **Checked by**: `crates/core/tests/{full_backup,full_backup_memory}.rs`.

## D180: A damaged modes, settings or recipes file is set aside (amends the stop at the first unreadable file)

- **Date**: 2026-12-30.
- **Decided**: such a file is copied to `<name>.bad`, then removed, and the home starts without it.
  `GET /system/resources` names it, and also the file whose saves fail and since when; the Resources card
  shows both. Devices, zones, equipments and accounts still stop the start, and so do a read error and a
  copy that cannot be made. **An update on probation stops on any damaged file**: its reader may be the one
  at fault, and the rollback finds the home whole.
- **Why**: lights, buttons and the link with Sowel stopped for a file the devices do not need. A failed
  save was told on the serial console only.
- **Consequences**: two writes and a removal of the FAT directory, once per damage. The copy survives a
  restore; a factory reset removes it.
- **Alternatives**: a rename (one more call in the four storages); a health incident (they count restarts);
  setting aside during the probation too (a reader's bug would be confirmed on a home without its recipes).
- **Checked by**: `crates/core/tests/saves.rs`, `ui/src/components/resources/ResourcesCard.test.tsx`.
