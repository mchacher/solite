# Living spec

What Solite does **today**, in business words. The source of truth: the code follows it, and
every change updates it in the same pull request (the "living spec delta" of its spec). Present
tense only: what it does not do is not written here, but in the roadmap.

## Purpose

Solite is a minimal Sowel in a Zigbee coordinator sold off the shelf, the Sonoff Dongle Max.
It automates an annex of a house (garage, pool house, workshop, outbuilding) or a small home on
its own, without a server, Docker or the cloud, by proposing the recipes itself; when a Sowel
exists, it becomes its extension. It keeps Sowel's concepts (devices, equipments, zones, recipes,
modes) with the same names, types and JSON as Sowel's API.

## Users

- **Its author**, for their own annexes and their family's homes.
- **Sowel users** who flash their own Dongle Max from a public release.

They pair Zigbee devices, make each one an equipment in its room, accept the proposed recipes, and look at the box from
its web interface or from Sowel.

## What the tool does

### Starts and shows its name

Each of the three programs starts and says which tool it is, with its version:

- **On the Mac**: `cargo run -p solite-host`, without `--radio` or `--sim`, prints `solite 0.1.0`
  and exits.
- **On the ESP32**: the firmware starts ESP-IDF and writes `solite 0.1.0` to the serial log,
  then its free memory: internal RAM (free, and largest free block) and PSRAM (free, of total),
  for example `memory: internal 245 KB free (largest block 110 KB), psram 2039 KB free of
  2048 KB`, or `psram none` without PSRAM. It runs on chips of revision 3 and later, like the
  Dongle Max's.
  After the memory line, the firmware mounts its data partition (FAT, at `/data`; the mount is tried
  three times, 200 ms apart; it formats the partition, and logs `storage: formatted (<reason>)`, only
  when its data region (all of it but the wear-levelling's trailer, 0xD000 bytes at the end for the
  box's 0x5E0000 partition) is blank, every byte `0xFF`: `blank partition`; a partition that does not
  mount and holds data is kept, never formatted: the firmware logs `storage: cannot mount /data
  (<reason>), the partition holds data (at 0x<offset>): kept, not formatted`, then every 60 s `storage:
  kept unreadable; to recover: sh scripts/box.sh backup --out <folder>, then sh scripts/box.sh flash
  --image <image> (erases it); without the repository: esptool erase_flash, then write_flash of the
  release (docs/release.md)`, and starts nothing else: no Wi-Fi, console, engine or radio), logs
  `storage: /data, <used> KB used of <size> KB`, reads its network setting from
  `/data/network.json` and logs its choice (`network: wifi (setting auto), no link started` in the
  box, sim and measuring images, which start no link; the radio image logs the link it starts, for
  example `network: wifi (setting auto, no cable)` or `network: ethernet (setting auto, cable)`, see
  "Chooses its network"), and, in the image for the box, logs `radio: none`. The image runs on the Dongle
  Max as in QEMU; the measuring image (cargo feature `flash-saves`, which turns on `sim`) is built to
  run the realistic home on the box with every save written to the flash, and logs, instead of the count of
  saves run without the emulator's flash, `saves: <n> written to flash, longest <ms> ms (<file>,
  <KB> KB), total <ms> ms; devices.json <ms> ms, device-values.json <ms> ms`: the time each save
  holds the radio loop, with the longest write of each device file (`-` for a file not written;
  the run ends with readings only unsaved, so its last stop writes `device-values.json`, spec
  082). After the last save it logs
  `storage-after: /data, <used> KB used of <size> KB`, the use of the FAT partition by the home.
  The radio image (cargo feature `radio`, never with `sim`: `radio and sim are two images`) is built
  in its own target folder with its own ESP-IDF settings (`firmware/sdkconfig.radio.defaults`,
  which also puts the UART interrupt in internal RAM, turns on the WebSocket, sets the server's
  limits and the lwIP socket table, puts the workers' stacks and buffers in PSRAM and sets lwIP's core and
  SNTP's settings); the other images keep theirs. After the `network:` line the radio image reads
  `/data/wifi.json`, starts the Wi-Fi station (or logs why not) and SNTP; at a power-on boot with
  no usable settings, or when its network is not joined within 2 minutes, it opens its setup
  hotspot (see "Joins Wi-Fi from a phone"), then starts one thread,
  `engine`, on core 1 with 32 KB of stack, which resets the radio, finds its serial speed, starts
  the radio's network and runs the engine's loop with the home read from `/data` (radio, network
  and the power-on pairing window at once; the engine's saves are held until the clock is set, 20 s
  at most), showing the measures and the pairing lines on the serial log. Once the home is loaded it
  serves Sowel's API, `/ws` and the interface on port 80 (see "Serves Sowel's API from the box").
  New lines: `solite-ui <n> files, <KB> KB`, `console: ready`, `wifi: ...`, `wifi-setup: ...`,
  `clock: ...`, `serving: ...`, `memory-network: ...`. A boot
  with a power-on reset opens pairing for 180 seconds, and so does the serial console's `pair` line
  at any time (see "Pairs a device"). Every 240 seconds it
  logs `serial: <baud> baud, rx buffer 4096 B, highest <n> B, full <k> times` and `heap: internal
  <n> KB free (min <m> KB), largest block <l> KB, psram <p> KB free (min <q> KB), largest block <r> KB, engine stack <s> KB unused of 24 KB, http stack <s> KB unused of <t> KB, script stack <s> KB unused of 32 KB, api stack <s> KB unused of 16 KB`, and `load: longest since boot: lock wait <a> ms, lock held <b> ms, away from the radio <c> ms, save <d> ms, recipe call <e> ms, recipe lock <f> ms`: the engine's longest wait for the home lock, its longest hold of it, its longest stretch without reading the radio and its longest save, since the boot (`save` is the `saver` thread's longest tick, see below), then the longest call into a recipe (no lock held) and the recipes' longest hold of the home lock (one plan, read, order or apply).
  The radio image is a development image: its API is open on the local network (decision D33).
  **Recipes never hold up the radio** (spec 099, D124). The recipes run on the `script` thread
  (core 1, below the engine's priority, 32 KB of stack in PSRAM), the only one that calls a script.
  No lock is held while a script runs: each of its reads (an equipment's value, a zone's data) and
  each order takes the home for that read or order only, so the radio and the interface wait at most
  for one such read, never for a recipe call. A recipe reads the home as it is at each read; two
  reads in one call can see a value that changed between them. The engine hands the events to the
  recipes and goes on reading the radio; the recipes work through them in order. After 300 ms of
  calls in a row the `script` thread pauses 10 ms. The API's requests that change something (but
  `/api/v1/auth/*`) run on the `api` thread (core 0, 16 KB of stack in PSRAM); a change of a recipe
  instance (create, change, enable, disable, delete) waits for the call in progress (taken within
  5 s, else `503 Recipes busy` and nothing changed; once taken it is answered when it is done).
  The files are saved on a thread of their own, `saver` (spec 083: 12 KB of stack in internal RAM,
  core 0, on the task watchdog), started with the engine's loop: every 200 ms it writes what is
  due, so the engine's loop keeps reading the radio while a file is written (a save costs about a
  second on the box, whatever its size) and `away from the radio` stays in tens of milliseconds
  during one. The loop itself writes nothing, unless the thread could not start (`saver: cannot start its
  thread: ...: the engine's loop saves instead`): the loop then saves inline, as before. The thread logs `saver: thread stack <n> of 12288
  bytes never used` once an hour and when it ends. A stop (the console's restart, an update) ends
  the thread first (at most the tick in progress: every file then due), then writes the files due, then lets the restart
  go; the last rung of the restart ladder and the radio's restart wait at most 15 seconds for the
  thread to give the saver back (feeding their own watchdog), and go on without the save when it
  does not (`saver: busy,
  going on without the save`). The Mac host and the QEMU image keep the saves in the loop.
  It writes a change of definitions (a device, a zone, an equipment, a binding, a recipe instance)
  2 seconds after it first sees it unsaved, so a burst of changes gives one write per file; a stop
  (the console's restart) writes at once. The devices' readings (each data's value and times, the
  device's status and last seen) go to a compact content of their own, `device-values.json` (spec 082; on the box in slots, below),
  by kind (spec 085, D113): the **states** (a data that is not a number: on/off, contact,
  presence, an action, a colour; and the status) 10 minutes after the last write of the readings
  when one changed (a value received again equal changes nothing), the **measures** (a number:
  temperature, power, battery, position; and the last seen) every 60 minutes when unsaved, and
  everything at a stop; a write carries all the readings. In steady running with nothing changing
  state the box makes about 2 saves an hour (the readings and `recipe-state.json`), and 2 more
  when an energy meter moved (`energy.json`, see "Counts energy"), and
  `devices.json` only when a definition changed, or at a stop when one is unsaved (it still
  carries the readings of its write, so an older release reads a whole home). A power cut loses at
  most the definitions of those last 2 seconds (and one loop turn), the devices' state changes of
  the last 10 minutes, their measures and last-seen times of the last 60 minutes (they come back
  with the devices' next reports) and the recipes' state and logs of the last 60 minutes (a timer or
  a running window that started or ended is written within about 2 seconds, see "Its state and log
  across a restart"), and moves at most the last 30 minutes of a
  meter's Wh into the hour or day current at its next report (never a Wh lost, see "Counts
  energy") (decisions D40, D113, D121). On the box (spec 089, D116), the readings (`device-values.json`) and the
  recipes' state (`recipe-state.json`) are not files of their own: each is kept in two slots of
  `state.slots`, a file of 528 KB reserved once and kept open, written in turn, each slot with a
  sequence number and a check (CRC); the energy counters (`energy.json`, spec 096) are kept the
  same way in two slots of `energy.slots`, a file of 16 KB of its own, made at its first save and
  kept open, and the health days (`health.json`, spec 112, see "Shows its health over time") in two
  slots of `health.slots`, 16 KB, the same way. The history (spec 116, see "Keeps a year of history
  of the numeric data") is one more kept-open file, `history.ring`, 1,130,496 bytes written in place
  in whole sectors, once an hour and once a day (not a slot file), made at the first hour's write. A save rewrites only the sectors of the slot it writes, never
  the partition's directory or allocation table, so a power cut during it loses that save only
  (the other slot, the previous save, is read at the next start) and never another file; the
  names stay the names of that content, and the Mac host keeps them as files. A
  `device-values.json`, `recipe-state.json` or `energy.json` file found on the box (an older
  release's) is read first, then removed after the next save of its slots. If `state.slots`,
  `energy.slots` or `health.slots` cannot be made (a full partition), the box logs `slots: <reason>, saving as
  files` once and saves them as files. The
  first read of each at a start logs `slots: <name>: seq <n> in slot A|B, the other <seq m|invalid>`
  or `slots: <name>: empty`. Its
  serial console also reads three lines (never from the network): `panic` (logs `console: panic asked`,
  then panics on purpose: the box restarts once with the cause `panic`, see "Supervises its
  engine"; the box check's fault), `saves probe` (the radio image, spec 089: logs `probe: writing
  for 60 s`, then writes an 8 KB payload in a loop for 60 seconds to the slots of `probe.slots`,
  by the same code as the readings' slots, logging `probe: wrote seq <n> in <ms> ms` after each
  write and `probe: done, <k> writes` at the end, or `probe: already running`; it is there to
  unplug the box during a write; at every start, when `probe.slots` exists, the box logs `probe:
  seq <n> valid in slot A|B, the other <seq m|invalid>` and `probe: files <count>, <bytes> bytes`,
  the files of `/data` but the slot files), `saves hold` (logs `saves: held,
  nothing is written until saves flush or a restart`; from then on nothing is written, every change
  stays in RAM, and a restart, the serial port being opened included, forgets the hold) and `saves
  flush` (logs `saves: flush asked`; at the saver's next tick, once the clock is set, it writes each
  file that has unsaved changes once, ends the hold and logs `saves: flushed, <k> files written`; a
  failed write is retried as any save). A stop still writes while held; a restart of the radio
  inside the engine does not. When the clock is set, the 10 and 60 minutes of the devices' readings
  start from that moment (the saver started in 1970), so a boot writes no `device-values.json` for
  its readings alone.
  Every firmware image logs `flash: <n> writes since boot` after each write to `/data` (a save of a
  file, whatever its size, a removal, a rename; counted once
  attempted, even when it fails; a 32-bit count that stops at its maximum); after a save of a file
  the line names the file, the save's time and where it went: `flash: <n> writes since boot (<file>,
  <ms> ms: write <a>, sync <b>, names <c>)`, the content written, the file's sync and the renames and
  removals that give the complete file its name, in milliseconds; a save into slots (spec 089)
  says `sync 0, names 0`.
- **On the Mac, in an emulated ESP32**: `sh scripts/qemu.sh` boots the firmware in Espressif's
  QEMU, with 2 MB of PSRAM, and runs the engine in it with the simulated radio and a realistic
  home (50 devices, 10 zones, 50 equipments, 3 `motion-light` instances, the files of
  `firmware/fixtures/`); it prints the banner, the memory line, the `storage:` and `network:`
  lines, then the `engine:` line (counts, heap used and peak, internal RAM and PSRAM free, with
  their minimum), and fails, with the last lines of the log, when the heap peak is above 350 KB, when a device of the home got no measure into the engine
  (`50 devices (50 reported)`), when the radio dropped a callback while the scenario played,
  when the internal RAM minimum free is below 64 KB, when the firmware panics or reboots, or when
  the `engine:` line does not show within 240 seconds. Before the engine, the image installs three
  update files of a 64 KB image, signed with a key pair made at boot, on the `update` thread of the
  radio image (16 KB of stack, the slot a counter in memory), and logs `update check: valid 200,
  image changed 400, signature changed 400` and the thread's `update: thread stack <n> of 16384
  bytes never used`; the run fails when a status differs or fewer than 2048 bytes stay unused.
  It then pulls a release once, from an in-memory fetch adapter (a manifest, one redirect, a signed
  file made at boot, whose first answer is cut after 40 KB and whose `Range` request is answered
  206), on an `update-pull` thread of the radio image (20 KB of stack), and logs
  `update pull check: status 200, resumes 1` and the thread's `update-pull: thread stack <n> of
  20480 bytes never used`; the run fails when the status differs, when the pull did not resume
  once, or when fewer than 1024 bytes stay unused. The resumed request touches an 8 KB array on the
  stack, standing for the TLS handshake a box runs there and the image, with no network, cannot
  (D68's margin); the signature check after the download is deeper still, so 1024 bytes is what
  is left at the deepest point (8336 unused measured).
  It then calls the storage the box reads its impacts, widgets and accounts through (the permanent
  `impacts` thread, D128) 200 times, a write first, and logs `impacts check: 200 calls, internal
  <before> -> <after> bytes free, <n> lost`; the run fails when the calls lost more than 512 bytes
  of internal RAM (a thread started per call lost 176 bytes each).
  At the end of the scenario, after the saves, the image logs the same `load:` line once.
  After the `engine:` line the image QEMU runs (built with the scripts, never flashed on the box)
  loads the `motion-light` script and starts the realistic home's three kept `motion-light`
  instances (stopped until then with `Recipe not found: motion-light`, as on a box that has not
  installed the recipe, and kept with their settings), runs the home's motion scenario again, then
  a script that recurses as deep as its stack allows, calling the engine at its
  deepest, through the router's create as the box runs it (spec 099: the router on an `api` thread,
  16 KB in PSRAM, the ticket it gives back handed to the recipes' task, the `script` thread, pinned
  to core 1 below the engine with its stack in PSRAM, the 16-instance burst included), then a body
  nested at the depth guard's limit (16 levels) through the `api` thread, and logs `recipes: script
  motion-light <KB> KB source; psram +<KB> KB (peak +<KB> KB); internal +<KB> KB (min <KB> KB
  free); engine stack <n> of <n> unused; script thread stack <n> of <n> unused; api thread stack <n>
  of <n> unused; heap peak <KB> KB`;
  the run fails when that line is missing, the three instances' peak passes 75 % of a script's
  memory limit, the internal RAM minimum is under 64 KB, the engine's stack keeps less than 4 KB
  unused of its 24 KB, the `api` thread's less than 4 KB, the `script` thread's less than 2 KB,
  or the heap peak passes 612 KB. The two gates measure two things: the `engine:` line's 350 KB is
  the engine with the home's three instances stopped (the engine runs with no script loaded); the script
  phase's 612 KB (350 KB for the engine, 224 KB, the share of one recipe, and 38 KB for the engine's one runtime: its empty context, 26 KB, and the heap's headers of a share's blocks, about 11 KB: the owner of each block is in QuickJS's own header since spec 098) is the
  whole heap (internal RAM and PSRAM), free before the engine started minus the lowest free seen
  until the home's scenario has played again with the `motion-light` runtime loaded and the three
  instances running (the depth script comes after it). At its end the phase loads eight scripts
  together in the home's runtime (`motion-light`, six others of the catalogue's eight, `switch-light`
  being left out, and the 32 KB `big-recipe` with its 4 instances) and logs `script phase: 8 scripts 8 loaded, runtime <n> B of
  <n> B, shares ...`, `script phase: 8 scripts internal RAM <KB> KB free at the lowest` and the
  count of blocks, the PSRAM they take (`script phase: 8 scripts psram free drop <n> B, blocks <n>`),
  the room above the eight scripts against the room before spec 098, the heap's headers counted in both
  (`script phase: room above the 8 scripts <n> B, honest before <n> B`), and what the runtime holds after they
  are unloaded against the empty context kept first (`script phase: after unload runtime <n> B, anchor <n> B,
  books <n> B, foreign owners <n>`); the run fails when fewer than eight load, the
  room is below the room before, the runtime after the unload holds more than the empty context's bytes and 12 KB of its own, a book is still
  charged, a block is freed under an owner number nobody was ever given (a corrupt header), the allocator's count for a next context
  of the shim is below what the heap lost for it (`engine study: next context heap drop <n> B, counted <n> B`),
  the vendored QuickJS's header test or the shim's compile under 12 KB of stack fails, the
  runtime holds more than `SHARED_MEMORY_LIMIT` KB (732 KB), or the runtime less the smallest share is above the limit less
  160 KB (it logs `script phase: admission runtime - smallest share <n> B, limit - 160 KB <n> B`: the last of
  the eight would not have been admitted), or the internal RAM falls under 64 KB. The phase also logs the
  shim's cost in the first context and in each other one, the Rust-side bytes included (`engine study: shim ...`).
  The script is the file `recipes/scripts/motion-light.js` read at build time by that
  phase only (the radio image carries no script). The phase also signs that script at boot with a
  throwaway key, installs it through an in-memory fetcher on a `recipe` thread of 20 KB, loads it
  again as at start, and logs `recipe: thread stack <n> of 20480 bytes never used`; the run fails
  when that line is missing or fewer than 2048 bytes stay unused.
  The measuring image (`flash-saves`) runs the same check at its boot, without the scripts. `sh scripts/validate.sh` runs it. The image
  holds the bootloader, the 16 MB partition table of `firmware/partitions.csv` (settings, two
  application slots of 5 MB, and a data partition of about 5.9 MB, made on the host at every run
  already holding the realistic home for the sim image, blank for the box's image) and the
  application in the first slot, at the offset the built table gives. Allocations above 4 KB go
  to PSRAM; 64 KB of internal RAM are kept for the network and DMA, and the TLS library takes its
  buffers from PSRAM.
  The box's files but the two kept in slots (`device-values.json`, `recipe-state.json`, spec 089) are saved through a temporary file (`<name>.tmp`), synced then renamed to `<name>.new`: FatFS refuses a rename onto an existing file, so a save deletes the old one then renames `.new`; a read that finds `<name>` missing and `<name>.new` present recovers it and logs a line, and deletes any `.tmp` (a write that did not end, never promoted).
- **In the browser**: the home screen (see "Shows the home in the browser"), in Sowel's Hybrid or
  Dark theme (Light, System or Dark, kept in the browser, the system's by default).

### Chooses its network

The box has one network link, Wi-Fi or Ethernet, set by `auto`, `wifi` or `ethernet` (read from
`{"link": "auto"}`, values in lowercase, other fields ignored). `auto` is the default, and the
setting a missing, empty, over-long (more than 256 bytes), invalid or unknown one falls back to,
with a one-line reason for the log, for example `network: setting unknown "WiFi", auto`. With
`auto`, a cable at boot means Ethernet, else Wi-Fi, except on an installed box that has only its
cable (below), always on Ethernet; `wifi` and `ethernet` hold whatever the cable says. The choice is made once and holds until the next start (no switch between links while
running). The core makes this choice (`solite_core::network`); the other images start no link.

- **The cable test** (radio image, spec 109). With `auto`, the box powers the Ethernet PHY (GPIO5
  high) after the boot, starts the ESP32's Ethernet (IP101 on RMII) and waits up to 5 s for the
  link: link up is a cable. `ethernet` powers the PHY and starts without waiting; `wifi` never
  powers it: a boot that does not use the Ethernet drives GPIO5 low for the run, as does an
  Ethernet start that fails. A link that comes up after the 5 s on `auto` is taken at the next start, as is a
  cable plugged into a box running on Wi-Fi. When the choice is Wi-Fi, the Ethernet driver is
  stopped and freed (the driver, its interface, and the MAC and PHY objects with their DMA buffers
  and receive task: `ethernet: stopped and freed, PHY off`) and the PHY powered off (GPIO5 low)
  before the Wi-Fi starts: the two links never run together. The line says it: `network: ethernet (setting auto, cable)`, `network: wifi
  (setting auto, no cable)`, `network: wifi (setting wifi)`, `network: ethernet (setting
  ethernet)`. The safe mode keeps the cable test.
- **An installed box that has only its cable.** On `auto`, a box with an account and no
  `/data/wifi.json` runs on Ethernet whatever the cable says at boot: the link is started without a
  wait (`network: ethernet (setting auto, no Wi-Fi settings: the cable is waited for)`), never
  stopped, DHCP goes on, and the box is back as soon as its router is, however late after a general
  power cut. It opens no setup hotspot. The account is read before the link is chosen, from
  `auth.json` alone; a file that cannot be read or understood counts as an account
  (`engine::home_installed`). Such a box moves to Wi-Fi with the console's `wifi-set`
  (`sh scripts/box.sh wifi`, over USB). A `wifi.json` that is there but refused or unreadable does
  not make such a box: it keeps the cable test, then the Wi-Fi with the hotspot of a power-on, from
  which a phone repairs it. Only an Ethernet driver that cannot start leaves it to the
  Wi-Fi, with the hotspot of a power-on.
- **On Ethernet** the box takes its address by DHCP with its name as host name (`solite-<6 hex>`,
  read from the Wi-Fi station's MAC address: the same name on both links), and serves the
  interface, the API, the live seat, mDNS and the update checks over the cable; its clock is set
  by SNTP (the saves wait for it, 20 s at most). Its lines are `ethernet: link up 100M full`,
  `ethernet: address <ip>` and `ethernet: link down`; a link back gives the address back.
- **A lost cable.** On Ethernet with the choice `auto` and Wi-Fi settings stored, the link down for
  60 s in a row restarts the box (`ethernet: no link for 60 s, restarting on Wi-Fi`, the
  supervisor's reason `cable-lost`, not counted toward the safe mode); a link back within the 60 s
  restarts nothing. That restart is not a power-on (no hotspot, no first-account window). From then
  on `auto` runs no cable test and stays on Wi-Fi (`network: wifi (setting auto, cable lost since
  the power-on)`), until the next power-on or the try below. Without Wi-Fi settings, or with the choice `ethernet`, the box waits for the cable.
  The 60 s count the link, not the address.
- **The cable tried again.** On `auto`, a box that a lost cable put on Wi-Fi and that has no address
  there for 10 minutes in a row (its stored network is gone, as when the router is replaced)
  restarts once with the cable test (`wifi: no address for 10 min since the cable was lost,
  restarting to try the cable again`; the reason is `cable-lost`, not counted toward the safe mode).
  The mark of the lost cable goes; the cable found with an address keeps the box on Ethernet, else
  it is on Wi-Fi again and the next try comes at least 1 hour after the first, 2 hours after the
  second, 4 hours after each later one (a day without a try starts these waits again). With no
  network at all the box restarts at most 17 times in 24 hours: once for the lost cable, then 8
  tries, each followed, when a cable is there but gives no address, by the restart onto Wi-Fi. A
  box whose cable was not lost since the power-on never restarts for a silent Wi-Fi.
- **No address.** On `auto` with Wi-Fi settings stored, a cable that gives no first address within
  60 s of the Ethernet's start counts as lost: the box restarts onto Wi-Fi (`ethernet: no address in
  60 s, restarting on Wi-Fi`, the reason `cable-lost`, with the same mark), so a
  box whose first install fell back to the hotspot is not trapped on a cable without DHCP at the
  next power-on. Without Wi-Fi settings, at a first install, see "Joins Wi-Fi from a phone";
  otherwise (the choice `ethernet`, an installed box that has only its cable, or outside the first install's window) DHCP is retried and the
  box says it once: `ethernet: no address yet after 60 s, DHCP retried`.
- **On Wi-Fi**, with valid settings in `/data/wifi.json` the box joins that network, and at a
  power-on boot without them, or without joining them within 2 minutes, it opens its setup
  hotspot (see "Joins Wi-Fi from a phone"). The Wi-Fi settings are a name and a password
  (bounded), the connection is retried forever (1 s doubling to 60 s), and each failure names its
  reason. The Wi-Fi's handler of "got an address" takes only the station's own event.

`GET /api/v1/system/resources` gives the active link (see "Shows its resources").

### Joins Wi-Fi from a phone

A box with no network, or whose network is gone, gives itself one from a phone, with no computer
(spec 101, decision D127). One box does not: an installed box on `auto` with no `/data/wifi.json`
has only its cable, waits for it and opens no hotspot, even unplugged from it (see "Chooses its
network"). To move it from the cable to Wi-Fi, unplug the network cable, connect the box to a
computer by USB and run `sh scripts/box.sh wifi` (with the cable left in, the settings are saved but
the box restarts on Ethernet, and the command ends on an error after 60 s). The radio image, when the network choice is Wi-Fi, opens its own
**setup hotspot**, an open Wi-Fi network named `Solite-<6 hex>` (the digits of the box's name:
`solite-ab12cd` gives `Solite-ab12cd`), only inside the 10 minutes after a power-on boot (the first
account's window; a software restart, a crash or a watchdog never opens it, and a box with no
usable settings then logs `wifi-setup: no hotspot (not a power-on: unplug the box and plug it back
in)`):

- **When it opens.** At once (within 5 s of the `network:` line) when `/data/wifi.json` is
  refused or unreadable, or missing (with the choice `auto`, missing counts only on a box with no
  account: an installed one keeps its cable, see "Chooses its network"); 120 s after the station starts when the stored network has not been joined
  (the router changed, or is slow to come back), for the rest of the 10 minutes, the stored network
  being retried meanwhile (its retries pause while a phone is on the hotspot or a join runs). A box
  that joined its stored network since the boot never opens it afterwards. A box on Ethernet opens
  nothing, except at a first install that gets no address (below); the safe mode keeps it.
- **A first install by cable** (spec 109). A blank box (no settings, no account) powered with a
  cable runs on Ethernet with no hotspot: the first account is made within the 10 minutes after
  the power-on, at `http://solite.local`. When, on `auto`, inside those 10 minutes and with no
  Wi-Fi settings, the cable gives no address within 60 s of the Ethernet's start, the box stops the
  Ethernet and opens the setup hotspot at once (`ethernet: no address in 60 s, opening the Wi-Fi
  setup`), its window still counted from the power-on.
- **When it closes.** Two minutes after a network is joined (so the phone reads the address), as
  soon as the stored network is joined, or when the 10 minutes end (a join that has begun is let
  finish, 30 s at most). A box left with no network runs on as a box without Wi-Fi does; the next
  power-on opens a new window. The lines are `wifi-setup: hotspot Solite-<6 hex> open, closes in
  <s> s`, `wifi-setup: a phone joined`, `wifi-setup: the phone left`, `wifi-setup: settings
  saved` and `wifi-setup: hotspot closed (joined|stored network joined|time)`; none names the
  home's network or a password.
- **The hotspot.** Address `172.31.255.1/24`, channel 1 until the station picks another, one phone
  at a time, its DHCP server giving the phone that address as its DNS. A DNS server on UDP port 53
  answers every `A` query with `172.31.255.1` (TTL 0), an `AAAA` or any other type with no record,
  and nothing to a malformed query, so the phone's sign-in page opens by itself; when its socket
  cannot be made the line `wifi-setup: no captive DNS (<error>), the page is at
  http://172.31.255.1/` says so.
- **What it serves.** A request that came in through the hotspot (its peer in `172.31.255.0/24`, or
  its local address `172.31.255.1`: either is enough; an IPv4 client seen as an IPv4-mapped IPv6 address is read as IPv4, and a
  real IPv6 address or one that cannot be read counts as the hotspot: the box has no IPv6 address of its own, no link-local and no autoconfiguration, so the home always reaches it over IPv4) is served by the hotspot's rules only: any `Host`; `GET /wifi.html` and `/assets/<file>`
  (gzip; `wifi.html` is `no-cache`); a `GET` of any other page on another host, or of `/` or
  `/index.html`, answers 302 to the box's own page address, `http://172.31.255.1/wifi.html` (never taken from the request's `Host`; the Mac host's simulation uses its listen address); any other method on another host,
  and every other `/api/v1/...` path (the home, the first account's setup, the backup, the factory
  reset), whatever the token, answers 403 `{"error": "Wi-Fi setup only"}`; any other path is 404;
  `/ws` is closed with 4003. A request on the hotspot whose body has not arrived within 5 seconds answers 408. The hotspot never takes the home's lock.
- **Three routes**, Solite's own, only in that reach (404 everywhere else, behind the gate):
  `GET /api/v1/system/wifi` answers `{state: open|joining|joined|failed, error: null|wrongPassword|
  notFound|noAddress|failed, name, address, saved, closesIn, windowLeft}` (seconds, because the
  clock is not set before a network is joined); `GET /api/v1/system/wifi/networks` answers
  `{networks: [{ssid, signal 0..4, secure}], scanning}`: at most 20, strongest first then by name,
  one per name, hidden or non-UTF-8 names left out, a new scan with `?refresh=true` at most once
  per 10 s; `POST /api/v1/system/wifi` `{ssid, password}` answers 202 with the status, checked with
  the console's `wifi-set` rules (400 `Invalid field: ssid|password`, `Missing field`, `Unknown
  field`, `Invalid JSON`; 415; 413 over 1 KB; 409 `Join in progress` or `Already joined`).
- **The join.** It succeeds at the first address and fails after the second disconnection or 30 s,
  with `wrongPassword` (reasons 15, 202, 204), `notFound` (201, 210 to 212), `noAddress` or
  `failed`. Only on success the settings are written to `/data/wifi.json` (as the console does),
  the station keeps the link **without restarting** (so the first account can still be made within
  the same 10 minutes) and the clock starts; a write that fails leaves the box joined with `saved`
  false. A failure writes nothing and the stored network's retries resume. A home network inside
  `172.31.255.0/24` saves, then closes the hotspot at once.
- **The page**, `wifi.html`, the second page of the interface (see "Shows the home in the
  browser"): the networks with their bars and a lock, a name for a hidden network, a password
  field with show and hide, the states joining, joined (the address, a link, the minutes left to
  create the account), each failure in words and the closed state (the hotspot gone: look for the
  box's name in the router, or `http://solite-ab12cd.lan/`), polling every 2 s and surviving the
  phone dropping off for 120 s. French or English by the browser's language.
- **What is accepted.** The hotspot is open (no password): the password typed travels unencrypted,
  and someone within range in those minutes could join first and point the box at a network of their
  own, then make the first account of a box that has none (the page says "This hotspot is open: set
  the box up at home, it closes by itself"). Whoever wants neither keeps `sh scripts/box.sh wifi`
  over USB.
- **The Mac host**: `--sim <scenario> --serve --wifi-setup` serves every request in the setup
  reach with a simulated Wi-Fi: `Home-Test` (-50 dBm, joins with `solite-test`, a `127.0.0.1`
  address), `Neighbour` (-72, any password fails), `Cafe-Open` (-80, open, joins), `Far-Away` (-88,
  `notFound`); a wrong password fails with `wrongPassword` after 3 s, a typed unknown name with
  `notFound`; nothing is written. Without `--serve` the flag is refused (`--wifi-setup needs
  --serve`); without the flag the three routes answer 404.

### Talks to the radio

`cargo run -p solite-host -- --radio tcp://<address>:6638` connects to the radio of a Dongle
Max that runs its original firmware (its ESP32 relays the radio over TCP, port 6638, one client at
a time). It resets the radio, speaks Silicon Labs' ASH and EZSP protocols with it, and shows:

```
radio: tcp://192.168.1.50:6638
ezsp: protocol 13, stack type 2, EmberZNet 7.4.4.0
radio address: 0x8C6FB9FFFE123456
network: no network
```

The network state is one of: no network, joining, joined, joined with no parent, leaving, or
`unknown (<n>)`. It accepts radios speaking EZSP 13 to 19 (EmberZNet 7.2 and later). On a
failure it prints one line on the error output and exits 1: `radio: cannot connect to <address>:
<reason>`, `radio: no answer to reset`, `radio: no answer to command`, `radio: link lost`,
`radio: connection closed by the radio`,
`radio: error 0x<code>`, or the EZSP error (a version outside 13 to 19 is named); a malformed
`--radio` or `--sim` prints the expected form and exits 2.

The radio image of the firmware talks to the radio of the Dongle Max over the serial link (UART1:
TX GPIO17, RX GPIO13, 8 data bits, no parity, 1 stop bit, no flow control), with a receive ring of
4096 bytes and a transmit ring of 1024 bytes in internal RAM, and the interrupt in internal RAM so
that bytes keep arriving while a flash write stalls the caches. The radio's two lines, reset
(active low) and bootloader (active high, never set active), are described by role in the core,
with the hardware reset as a list of steps: bootloader inactive, reset active for 100 ms, reset
inactive, 1000 ms for the radio's application to start. The firmware runs them after its own boot,
each level written before the pin becomes an output (GPIO12 low, then GPIO15 high). The speed is
probed at each boot: 115200 first (the speed fixed in the core), then 460800 and 921600. A speed
that gets no answer to the reset within 5 seconds logs `radio: no answer at <baud> baud` and the
next is tried; any other failure stops the probe with its error. Found: `radio: uart <baud>
baud`, then the `ezsp:` and `radio address:` lines; found at a speed other than 115200 it also
warns `radio: answered at <baud> baud, RADIO_BAUD is 115200`. No answer at any speed logs
`radio: no answer at any baud rate (115200, 460800, 921600)`; the engine does not start and the
box restarts (`radio-silent`, see "Supervises its engine").

A radio error while the engine runs (link lost, an ERROR frame, a driver error) restarts the radio;
a link lost while an order, a device's state or a ping was being sent counts too. The orders on the
way end there (`radio error: stopped before the device answered`) and the next ones go once the radio
is back; a state that cannot be read back after an order is only logged. On a restart
what is due is saved, an open pairing phase ends, the reset sequence runs, the speed is probed and
the network is resumed (never formed, no pairing window). At most 3 restarts in 10 minutes; past
that the image logs `radio: stopped after 3 restarts in 10 min: <last error>` and restarts the
box (`radio-stopped`). A radio that answers at no speed in a restart restarts the box too
(`radio-silent`). A storage error stops the loop without resetting the radio and restarts the box
(`engine-error`).

### Pairs a device

`cargo run -p solite-host -- --radio tcp://<address>:6638 --pair [seconds]` (180 by default,
1 to 254) starts the radio's Zigbee network and opens pairing:

- the first time, the radio **forms** a network on channel 15, with random keys and identifiers,
  and saves it in its own flash; the host writes a backup of it (identifiers and keys) to
  `solite-data/network.json` (`solite-data/sim/network.json` under `--sim`; `--data
  <dir>` for another folder), readable by its owner only,
  never printed; when that file already holds a network (put there by a restored full backup,
  see "Backs up and restores the whole box") and the radio has none, the radio forms **that**
  network, with its keys, instead of a new one: `network: formed (restored from the backup), ...`;
- a Mac host whose `network.json` parses and that is pointed at another, blank radio forms the old
  network on it: two coordinators with the same PAN and keys if the first radio still runs;
- after that, the radio **resumes** its network; a coordinator network another program made is
  used as it is, never destroyed, and named so; the one exception is a restore (next
  paragraph);
- a device that joins is shown with its address, then with the manufacturer and model it sends,
  without trailing NUL bytes and surrounding spaces (an original Sonoff SNZB-02 sends `eWeLink
  TH01`; Legrand sends ` Connected outlet` and 14 NULs: `Connected outlet`); `device: <address> unknown unknown` when it
  does not answer, `device: <address> not identified (radio busy)` when the radio stays busy;
  beyond 32 devices in one session, `pairing: too many devices, <address> ignored`; a device
  already in the network that announces itself again is shown again;
- an alarm device (IAS zone) is enrolled right after its identification, while it is awake: the
  host reads its zone, writes its own address into it and answers its enrollment, as Zigbee2MQTT
  does (`, enrolled (motion)`, `, enrollment unconfirmed (motion)` or `, enrollment failed` ends
  its `reporting:` line); a failed or unconfirmed enrollment is tried once more when the device
  next speaks; enrollment requests are answered in every mode;
- after identification, the host sets up the device's reporting: it binds each standard cluster
  the device has (temperature, humidity, pressure, illuminance, occupancy, on/off, level, colour,
  power, thermostat)
  to itself and asks for reports (`reporting: <address> temperature, humidity, battery`, or
  `reporting: <address> failed: <clusters>`, both parts when some succeed and some fail,
  `reporting: <address> none` when the device has none of them); a failed setup is tried once more when the device
  next speaks, except when the device gave no description of its clusters (`reporting: <address>
  failed: no descriptor`: pair it again); then the measures it sends are shown;
- a model of the table of known devices (see "Works out of the box with these devices") may change
  the setup: the Aqara sensors get no binding and no Configure Reporting (`reporting: <address>
  none (the device reports by itself)`, then the enrollment's part for the leak sensor); the
  Legrand shutter's Window Covering is configured with Legrand's manufacturer code 0x1021; the
  Odace dimmer is set up on its endpoint 3 whatever the place of 3 in the list it sends;
- a relay whose first endpoint has the on/off cluster also has its other endpoints 1 to 8 asked for
  their clusters; when two or more of them carry on/off (a two-output relay such as the Sonoff
  MINI DUO) each is an **output**, at most 4 (a fifth is ignored, `pairing: <address> has more than
  4 outputs, endpoint <n> ignored`): the host binds and configures the on/off cluster on each
  output's endpoint (`reporting: <address> on/off l1, on/off l2`, `failed: on/off l2` for one that
  failed, tried once more when the device next speaks); its other clusters are those of its first
  endpoint, as for any device; an endpoint that does not answer, or answers an error, adds nothing.
  Any other device's other endpoints are not asked;
- pairing closes at the end of the time (identifications, enrollments and reporting setups in
  progress finish first, at most 70 s; a setup still running then shows `reporting: <address> cut
  short`), or on Ctrl-C (exit 130).

**After a restore, a radio that runs another network leaves it.** A restore that brought a
network file (see "Backs up and restores the whole box") leaves a one-shot mark, `zigbee.restore`
(the same name on the Mac host), in the data folder. At the next network start, with the mark
present, a radio that runs a network other than the restored one **leaves it** (the usual case: a
box forms its own network at its first start, and a factory reset keeps it) and forms the
restored one, with its PAN, channel and keys; a radio already on the restored network resumes it.
The network it left keeps its keys in `zigbee-<PAN id>.json` (`network-<PAN id>.json` on the Mac
host), set aside when the restore is applied, so no network's keys are lost. The mark is removed
once the network is up; a start that fails keeps it for the next. It is the only case where Solite
leaves a network: without the mark a radio on a network resumes it and never leaves it. It is a
best effort: the radio's own address, its frame counter and its list of child devices are not
carried over, so a device that remembers the old radio's higher counter may ignore its commands
until it passes it, and an end device whose parent was the coordinator may need pairing again.

With `--pair`, the identification's `network: <state>` line is replaced by the `network:` line
below; `network: resumed (made by another program), ...` for a network the host has no backup
of. When a network is formed, the backup is written as soon as the radio accepts it, before the
steps after it; a backup of another network already in the folder is kept, renamed
`network-<PAN id>.json`. Warnings (a refused setting, a dropped callback) go to the error output.

```
network: formed, channel 15, PAN 0x1A2B, extended PAN 0xDDDDDDDDDDDDDDDD
pairing: open for 180 s
joined: 0x00124B0012345678 (0x5C3D)
device: 0x00124B0012345678 eWeLink TH01
pairing: closed
```

In the radio image of the firmware, the radio's network is started as `--pair` starts it (resumed,
or formed on channel 15 with the ESP32's hardware random generator) and, when formed, the backup
is written to `/data/zigbee.json` in the host's format before the next step; a `zigbee.json` of
another network is kept, renamed `zigbee-<PAN id>.json`. A radio with no network forms the network
of `/data/zigbee.json` when the file holds one (a restored backup). The file holds the network and
trust-centre keys in plain text, on a flash that is not encrypted. A boot marker is set at each
boot and cleared after 10 minutes of running. It is kept in the NVS partition, not in `/data`, so
that it never rewrites the directory that names the home's files; the same partition holds the
witness that a home exists and that one was lost (see "Protects the home with a password"),
and nothing else. It is erased
only when ESP-IDF cannot use it as it is (no free page, or a newer format, at a first flash), and
that boot opens nothing. A `/data/booting` file left by an older release is removed and not read. When
the partition cannot be read or written, pairing does not open at boot. Pairing opens for 180 seconds at
boot only when the reset is a power-on (power, or the USB bridge's reset) and no marker was there:
a crash, a watchdog, a brown-out or a boot loop opens nothing and logs `pairing: not opened at
boot (<reason>)`. The window is the home's pairing window; the image then only listens, and shows
`pairing: open for 180 s`, the devices' lines and `pairing: closed`; a radio that refuses to open
joining logs `pairing: failed: <reason>`. The same window opens for 180 seconds, whatever the boot
and the marker, when the firmware's serial console reads the line `pair` (sent by `sh scripts/box.sh
pair` over the USB cable; the console logs `pairing: asked from the console` and the engine takes
the request within half a second). Opening the serial port resets the box: when the previous boot was
less than 10 minutes before, the marker refuses that boot's window and the `pair` line opens it.
Pairing never opens from the network on the box (decision D36). A setting the radio refuses while the network forms is
logged as on the Mac.

While serving, pairing also opens from the API or the interface (see "Serves Sowel's device API"
and "Shows the home in the browser"); the devices that join are followed, identified and kept
exactly as with `--pair`, with the same lines.

New errors: `radio: network did not start`, `radio: the radio is not a coordinator`,
`radio: the radio refused <command> (status 0x<code>)`, `no random source: <reason>`,
`cannot write <path>`. Devices are kept as described below.

### Shows the measures

`cargo run -p solite-host -- --radio tcp://<address>:6638 --listen` resumes the radio's
network (never forms one: `radio: no network, pair a device first`) and shows every measure the
paired devices send, until Ctrl-C (exit 130):

```
network: resumed, channel 15, PAN 0x1A2B, extended PAN 0xDDDDDDDDDDDDDDDD
listening
0x00124B0012345678 temperature 19.52 °C
0x00124B0012345678 humidity 54.1 %
0x00124B0012345678 battery 100 %
```

Measures are read from the standard Zigbee clusters, without a device definition, and from
Lumi's structure (the battery voltage of Aqara devices, tag 0x01 of Basic 0xFF01, Basic 0x00F7 or
0xFCC0 0x00F7, with or without Lumi's manufacturer code 0x115F, shown `0x00158D0001234567 voltage
2.95 V`; any other manufacturer-specific frame is ignored), and named as
in Sowel: `temperature` (°C), `humidity` (%), `pressure` (hPa), `luminosity` (lx), `motion`,
`on_off_state`, `light_brightness` (%), `light_color_temp` (mired), the parts of a colour
`color_x`, `color_y` (0 to 1, four decimals), `color_hue` (°), `color_saturation` (%), `battery`
(%), `voltage` (V, a battery's), `mains_voltage` (V, 1 decimal), `power_factor` (−1 to 1, 2
decimals), `energy_total` (kWh, 3 decimals), and `alarm`, `tamper` (IAS zone notifications, sent by enrolled alarm
devices), and `action` (a remote's On/Off, Level and Scenes commands, shown `action toggle`; its output clusters are bound and the `reporting:` line lists it as `action`); booleans are shown `motion true`, `on_off_state on`. A colour bulb's reporting is set up
for its colour temperature and X/Y (`light_color` in the `reporting:` line). The banner and the radio's lines come first, as with `--pair`.
Invalid values and
implausible ones (temperature outside −50 to 150 °C, humidity outside 0 to 100 %, a colour
temperature of 0 or above 1000 mireds, X or Y above `0xFEFF`, a hue or saturation of 255, a mains
voltage of 0xFFFF or above 500 V, a power factor of 0x80 or beyond ±100) are not shown.
`--listen` shows what the radio reads, before the model's reading: an Aqara door sensor
shows `on_off_state on` when it opens, and its device data (below) say `contact false`; the click
count and the multistate value of an Aqara mini switch and the raw illuminance of an Aqara motion
sensor are read but not shown.
A device is shown by its 64-bit address, or by its network address when the radio does not know
it. The host answers each report as Zigbee requires (a default response; none for a frame that
asks for none, as Lumi's). A sensor reports at most
every 30 s and at least every hour; its battery every few hours.

### Keeps devices, in Sowel's format

A paired device becomes a Sowel device (`Device` of Sowel's `types.ts`): `id` (UUID), `name`
(`TH01 5678` by default: the model and the end of the address; `Zigbee 5678` without a model),
`manufacturer` and `model` as sent, without trailing NULs and surrounding spaces, `ieeeAddress` and `sourceDeviceId` (`0x` + 16 lowercase hex
digits), `source` and `integrationId` `solite`, `zoneId` (`null`; an API client may set it, nothing reads it), `powerSource` (`mains`,
`battery` or `unknown`, from the device's announce), `status` (`online`; `offline` after 10
minutes of silence for a mains device, 25 hours otherwise; `unknown` before any message; in the
safe mode, where the radio is stopped, every device heard once is `offline`, whatever the time, and
so are its equipments: nothing of it is written, and the next normal start gives the status of the
last message). As
Zigbee2MQTT's availability does, a mains device silent for 9 minutes is pinged (its Basic
cluster's ZCL version read), again 30 s later, then every 10 minutes while it stays silent: any
answer is a message, so a relay that keeps its state (it reports it once an hour at most) stays
online, and an offline one comes back once it answers; at most 4 pings a second.
The other fields:
`lastSeen`, `createdAt`, `updatedAt` (ISO 8601 with milliseconds). A date taken before the box's
clock is set (the box starts in 1970) is moved forward by the clock's jump when the clock is set
(`lastSeen`, `createdAt`, `updatedAt`, the data's `lastUpdated` and the `lastChanged` of the
equipment's data), so a device heard during the wait shows the real date and stays `online`. A
`lastSeen`, `lastUpdated` or `lastChanged` read in 1970 from storage (a former boot) is `null`.

Its data (`DeviceData`), one per measure, are named as Sowel's Zigbee2MQTT plugin names them:
`temperature` (°C), `humidity` (%), `pressure` (hPa), `illuminance` (luminosity, lx), `occupancy`
(motion), `state` (on_off_state), `brightness` (0 to 254), `color_temp` (light_color_temp, mired),
`color` (light_color, type `json`), `battery` (%), `voltage` (mV, a battery's; V, the mains', see
below), and for a metering plug `power` (W, Electrical Measurement `0x0B04` ActivePower, else
Metering `0x0702` InstantaneousDemand; one `power` when a device has both), `energy` (Wh used since
the previous report, never negative), `energy_total` (kWh, the Metering `0x0702`
CurrentSummationDelivered counter), `current` (A, Electrical Measurement RMSCurrent), and, when the
device reports them, `voltage` (V, RMSVoltage `0x0505`) and `power_factor` (PowerFactor `0x0510`, no
unit); each with its last `value` and `lastUpdated`. Sowel's names (its Zigbee2MQTT plugin):
`energy` has the category `energy`, `energy_total` and `power_factor` `generic`.

A relay with two outputs or more (see "Pairs a device") has, for the output on endpoint
`n`, the data `state_l<n>` (on_off_state) and the order `state_l<n>` (toggle_power, `ON` / `OFF`)
instead of `state`, as Sowel's Zigbee2MQTT plugin names a Sonoff MINI DUO's two outputs
(`state_l1`, `state_l2`); they come before its other data under the bound of 8; each output's
reports set its own data and each order goes to its own endpoint, and the device's kept endpoint
stays its first one whatever output reports. A two-output relay paired before this version keeps
`state` (its first output only): delete it, then pair it again, to get both outputs (paired again
without deleting it, it keeps a `state` that no longer changes). An older release run after a
rollback keeps these data and orders but sets none of them and sends their orders to the first
endpoint. The
multiplier and divisor of these clusters are read once the reporting is set up (and again at the
next report when they are not known, for instance after a restart): a value received before is not
published, the next report carries it; a divisor of 0 or absent counts as 1, a multiplier absent as 1.
Power is a whole number of W, current has 2 decimals, `energy_total` 3 (1 Wh), `voltage` 1,
`power_factor` 2.

The first counter report of a device sets its baseline and gives `energy` 0; a counter that goes
back, or a jump above 10,000 Wh, gives 0 and sets the baseline again (a log line); otherwise
`energy` is the Wh since the previous report. The baseline is the saved `energy_total`, so the Wh
used while the box was off are credited at the first report after the start; after a power cut that
can include up to 60 minutes of Wh already seen (the measures are saved every 60 minutes; up to
10,000 Wh are credited). A device paired before gets this at its first counter report: its `energy`
(kWh) becomes `energy` (Wh) with the same id, and `energy_total` is added with the old value (a
counter at most 10 Wh below that value, rounded as it was, gives 0 without a warning at that report
only). `voltage` and `power_factor` are added at the first valid reading, so a device that does not
report them has none; a device with a battery voltage and a mains voltage has the mains' only (the
data turns to V, its value reset, and a battery reading is ignored). A plug paired before this
version shows its kWh counter as `energy` until its first report after the update, and keeps its
old reporting pace and no `voltage` until it is paired again; a device with 8 data has its `energy`
turned into `energy_total` and no Wh `energy`. A meter's power is reported at least every 60 s, its
current and voltage every 150 s, its power factor every 600 s and its counter every 300 s, on a
change of 1 unit (5 for the power factor), at most every 10 s (60 s for the voltage, the power
factor and the counter); a device paired earlier keeps its settings until paired again. An
equipment that binds a meter's `energy` counts its hour, day, month and year from the counter: see
"Counts energy".

A remote (an endpoint with On/Off, Level or Scenes among its output clusters and
On/Off not among its input clusters) is bound at pairing, on each of those output clusters, and
gets `action` (category `action`, type `text`): the generic name of the command it sends, `on`,
`off`, `toggle`, `brightness_move_up`, `brightness_move_down`, `brightness_step_up`,
`brightness_step_down`, `brightness_stop` or `recall_<scene>`; every command is a
`device.data.updated` event, even the same one twice. The names of a model's own buttons
are known for the models of the table (below); for any other remote they are not. A device with no order (a remote, a sensor) is sent nothing: the
endpoint its messages come from is followed, and written only with the next change of the
devices' definitions, so buttons on different endpoints rewrite no file. A shutter (Window Covering `0x0102`) gets `position`
(shutter_position, %, 100 open, 0 closed: `100 - CurrentPositionLiftPercentage`; a lift above 100
is dropped), reported at most every 1 s, at least every 300 s, on a change of 1. A thermostat
(Thermostat `0x0201`) gets `local_temperature` (category temperature, °C: LocalTemperature, 0.01 °C
rounded to 0.1; `0x8000` dropped; a device that also has the Temperature cluster keeps its
`temperature` apart) and `setpoint` (category setpoint, °C: OccupiedHeatingSetpoint, same
rounding), reported every 30 to 600 s on a change of 0.1 °C for the first, every 1 to 600 s on a
change of 0.1 °C for the second. `color` is Zigbee2MQTT's colour object, at most `x`, `y` (0 to 1), `hue` (0 to 360)
and `saturation` (0 to 100): the colour measures of one message replace their fields once (one
`device.data.updated`), and a message carrying X/Y and no hue/saturation drops hue and saturation
(and the reverse), so the object never mixes two colours. Its orders (`DeviceOrder`): `state`
(toggle_power, `ON` / `OFF`) for an on/off device, `brightness` (set_brightness, 0 to 254) for a
dimmable one, `color_temp` (set_color_temp, 150 to 500) and `color` (set_color, type `json`) for a
colour one (every device with the colour cluster, a tunable white bulb included), and for a
shutter `state` (shutter_move, type `text`: `OPEN`, `CLOSE` or `STOP`, any case; anything else is
`Invalid value for state`) and `position` (set_shutter_position, 0 to 100 with 100 open: a whole
number, refused otherwise). They send the Window Covering commands Up, Down, Stop and Go To Lift
Percentage with `100 - value`; no position is published after an order, the shutter's reports
give it. A thermostat has the order `setpoint` (set_setpoint, a number from 5 to 30 °C, any
step, else `Invalid value for setpoint`): a Write Attributes of OccupiedHeatingSetpoint (int16,
value x 100), answered by a Write Attributes Response (or a Default Response); a refusal is the
order's error, and no setpoint is published after an order, the device's report gives it. A colour bulb
paired before this was possible keeps only its on/off and level data until paired again. A device
paired again keeps its id and name. Alarm devices (IAS zone: motion, contact, water leak, smoke sensors) also get the data of their
zone: `occupancy` (motion), `contact` (contact_door, true when closed), `water_leak`, `smoke`, and
`tamper` and `battery_low` (generic) once the device first reports them. Alarm devices paired
before this was possible keep only their battery data until paired again.

A device of the table gets, when it is identified, the data and orders its entry gives (see
"Works out of the box with these devices"); a device of the table paired before this version, that
lacks the data its entry gives, keeps its data and is read as before (a mini switch kept as a light
keeps its `state`, a motion sensor keeps the ZCL's illuminance and never expires), until it is
deleted and paired again; the table's reading applies from the update to a stored device that has
those data, and its names to the SNZB-01 and the Odace dimmer's endpoint, which give no data of
their own (pairing it again without deleting
it adds the table's data next to the old ones: a door sensor kept as a light then has `state` and
`contact`, both following its reports, and is proposed as a switch while its order is there: delete
it and pair it again).

The on/off reading of a device is `on_off_state` and the order that switches it `toggle_power`,
Sowel's names since its 1.109.0, for a lamp, a plug, a valve or a pump alike. `devices.json`, and so a
backup, holds them under their former names (`light_state`, `light_toggle`), the only ones a box that
goes back to 0.14 reads; a file with either is read (D158).

The host keeps them in `devices.json` in its data folder (owner-only): a device paired, renamed
or deleted is written within 2 seconds under `--serve` (a burst of changes gives one write) and at
once with `--pair`; the devices' readings (status, last seen, each data's value and times) are in
the compact `device-values.json` beside it, written by the same rule (states 10 minutes after a change, measures every 60 minutes) and
when the host stops
(`devices.json` is then written only if a definition is unsaved, and it still carries the readings
of its write; `--pair` runs the same two-file saver, so it writes `device-values.json` too, at the
interval and when it stops; only the `DeviceStore::save` and `Devices::to_json` paths of tests write
the whole `devices.json` alone). A lasting write failure of a device file is retried after a minute,
the wait doubling up to 10 minutes and back to a minute after a success (a failed write gives
back the flags it cleared: states stay due at the 10-minute rule, measures at the 60-minute one). At the start the readings' file is applied over `devices.json`, the newer of the two
winning per device (its `lastSeen` then `updatedAt`) and per data (its `lastUpdated`), a tie applying the file (a reading taken before the clock was set
keeps its value), so a restart
keeps them; a missing file changes nothing, and one that cannot be used (unreadable, not JSON,
another version) is logged once, `devices: values file ignored: <reason>`, and ignored, as are
entries of a device or a data that is gone (counted in one line); the boot goes on and never
rewrites `devices.json` for it. Times before the clock was ever set are dropped. At most 64 devices, 8 data and 4 orders each (a stored device over the bound keeps its first 8 data, logged once, `devices: <name>: <n> data, <n - 8> not kept (at most 8)`); beyond: `pairing: device store
full (64), <address> ignored`. A `devices.json` that cannot be read stops the host
(`devices: <file>: cannot read: <reason>`), never overwritten. One host at a time per data folder.

### Works out of the box with these devices

Eighteen devices, each checked against its Zigbee2MQTT definition (`zigbee-herdsman-converters`
26.135.0): what it reads, what it is ordered, how its reporting is set up. Each gets the data and
orders Zigbee2MQTT gives, named as Sowel's Zigbee2MQTT plugin names them, and the proposal of its
equipment type.

| Brand | Model (id it sends) | Data and orders | Proposal |
| ----- | ------------------- | --------------- | -------- |
| Sonoff | SNZB-01 button (`WB01`, `WB-01`, `SNZB-01`) | `action` `single` (Toggle), `double` (On), `long` (Off), battery | button |
| Sonoff | SNZB-02 (`TH01`), SNZB-03 (`MS01`), SNZB-04 (`DS01`) | temperature and humidity; occupancy; contact; battery | sensor |
| Sonoff | ZBMINIL2 (`ZBMINIL2`), S26R2ZB plug (`S26R2ZB`) | `state` and its order | switch |
| Aqara | WSDCGQ11LM (`lumi.weather`) | temperature, humidity, pressure, battery | sensor |
| Aqara | MCCGQ11LM door and window (`lumi.sensor_magnet.aq2`) | `contact` (true closed), battery; no order | sensor |
| Aqara | RTCGQ11LM motion and light (`lumi.sensor_motion.aq2`) | `occupancy`, `illuminance` (lux), battery | sensor |
| Aqara | SJCGQ11LM water leak (`lumi.sensor_wleak.aq1`) | `water_leak`, battery | sensor |
| Aqara | WXKG11LM mini switch (`lumi.sensor_switch.aq2`, `lumi.remote.b1acn01`) | `action`, battery | button |
| Schneider | Wiser smart plug (`SMARTPLUG/1`), Odace relay (`NHPB/SWITCH/1`) | `state` and its order (the plug: power, energy) | switch |
| Schneider | Odace push-button dimmer (`NHPB/UNIDIM/1`) | `state`, `brightness` and their orders, on endpoint 3 | light_dimmable |
| Schneider | Wiser radiator valve (`iTRV`) | `local_temperature`, `setpoint` and its order, battery | thermostat |
| Legrand | Netatmo outlet (`Connected outlet`), dimmer without neutral (`Dimmer switch w/o neutral`) | `state`, `brightness` for the dimmer, power for the outlet | switch, light_dimmable |
| Legrand | Netatmo shutter switch (`Shutter switch with neutral`) | `position` and the `state` and `position` orders | shutter |

The brand-specific parts live in a table of known models (9 models, 12 model ids, constant data in
the program), looked up by the exact model id the device sends (after the cleaning of its text);
a device that is not in the table is recognised by its standard clusters, as described above.
The table gives:

- **Aqara sensors** (weather, door, motion, leak, mini switch): the device reports by itself, so no
  binding and no Configure Reporting is sent; its data come from the table when it is identified
  (an IAS zone is still enrolled; the leak sensor's `water_leak` is there even if the enrollment
  fails). Its battery percentage is computed from the voltage of Lumi's structure, as Zigbee2MQTT
  does: 2850 mV is 0 %, 3000 mV is 100 %, linear between (2950 mV is 67 %); the percentage a device
  reports is ignored.
- **The door sensor's contact** is its On/Off attribute (0 closed, 1 open), not a light: it has no
  `state` and no order.
- **The motion sensor** reports only "motion": `occupancy` turns false 90 s after the last report
  that set it true (Zigbee2MQTT's default `occupancy_timeout`; the engine's clock, whatever the
  simulator's `--speed`, checked once a second, so at most one second late; after a restart a
  stored `true` older than 90 s turns false at the first check); its illuminance is read as lux as
  it is, not by the ZCL's logarithm, and a report of it also means motion.
- **The mini switch** gives `action` `single`, `double`, `triple`, `quadruple` (click count) for the
  `lumi.sensor_switch.aq2`, and `hold`, `single`, `double`, `triple`, `release` for the
  `lumi.remote.b1acn01` (Multistate Input). The Sonoff SNZB-01 gives `single`, `double` and `long`.
- **The Wiser valve's battery** is computed from its Power Configuration voltage, 2500 mV (0 %) to
  3200 mV (100 %), and its battery data are given by the table at identification.
- **The Odace dimmer** is set up on its endpoint 3 (its definition binds it there), whatever the
  place of 3 in the endpoints it lists, and its orders go to endpoint 3.
- **The Legrand shutter**'s Window Covering Configure Reporting carries Legrand's manufacturer code
  0x1021; its `position` data and its two orders are given by the table at identification, so it can
  be ordered even if the setup is refused (its position is then shown when it reports one).

Any other device is recognised by its standard clusters, as described above.

### Serves Sowel's device API

`--serve [port]` (8080 by default), with `--radio` or `--sim`, starts the network as `--pair`
does (it forms one, with its backup, on a radio that has none; the errors and the `network:` line
are `--pair`'s, before `serving:`), listens, keeps the devices up to date, sends the orders it receives, and serves on `127.0.0.1` only (the box serves in its own section below; the port must also be free on `[::1]`, which a browser tries first for `localhost`: if another program has it, the host says so and exits 1), with Sowel's bearer token (see "Protects the home with a password"; a browser page
from another site is also refused by a `Host` check, and by an `Origin` check on `/ws`). With
`--recipe-script <file.js>` (repeatable) it also runs recipes written as scripts (see "Runs script
recipes"). `--serve` also takes `--force-safe-mode safe|safe-bare`, which serves the home as if the
supervisor held that mode (the demo of the safe-mode banner on the Mac): `GET
/api/v1/system/supervisor` answers it with `bootCause` and `lastIncident` `panic` and 3 restarts,
and the writes are refused with 503 as in the safe mode. Without `--serve`, without a value or with
another value: usage error. The routes:

| Route | Answer |
| ----- | ------ |
| `GET /api/v1/devices` | the devices with their data and orders, in pairing order |
| `GET /api/v1/devices/:id` | one device; 404 `{"error":"Device not found"}` |
| `PUT /api/v1/devices/:id` `{"name"?, "zoneId"?}` | renames it (1 to 64 characters); `zoneId` (an id, or `null`; 404 `Zone not found`) is kept as in Sowel's format, read by nothing: a device is in a room only through its equipments; a name or zone change emits no live event, as Sowel's (the client reads the answer) |
| `DELETE /api/v1/devices/:id` | 204; the host forgets it (it stays in the Zigbee network) |
| `GET /api/v1/integrations/solite/permit-join` | 200 `{"permitJoin": <bool>, "remaining": <seconds>}`, plus `"error"` when the radio refused the last opening |
| `POST /api/v1/integrations/solite/permit-join` `{"time"?: 0..254}` | 202 with the same body, the state asked for: opens joining for `time` seconds (180 when missing; a window already open restarts), or closes it (`0`); 400 `Invalid field: time` for anything but an integer from 0 to 254, `Unknown field: <field>`, `Invalid JSON`; 404 `Integration not found` for another integration id; `DELETE /devices/:id` of a device being identified or set up answers 409 `Device is being paired` |
| `GET /api/v1/auth/status`, `POST /api/v1/auth/setup`, `/login`, `/refresh`, `/logout` | Sowel's authentication (see "Protects the home with a password") |
| `POST /api/v1/system/factory-reset` | 204: erases the home and the account (see "Protects the home with a password") |
| `GET` and `DELETE /api/v1/system/sowel`, `POST /api/v1/system/sowel/pairing-code`, `POST /api/v1/system/sowel/pair` | the link with a Sowel: its state and its detach, the pairing code, the pairing that gives Sowel its token (see "Attaches to Sowel") |
| `GET /api/v1/system/version`, `POST /api/v1/system/version/check`, `POST /api/v1/system/update` | the version and the last check's latest release; a check now; the signed update file as the body, or an empty body to pull the latest release (see "Updates itself from a signed file") |
| `POST /api/v1/system/restart` | restarts the box (an empty body; see "Restarts on request" under "Updates itself from a signed file") |
| `GET /api/v1/backup`, `POST /api/v1/backup` | the full backup file, with the password in `X-Backup-Password`; its restore (see "Backs up and restores the whole box") |
| `POST /api/v1/equipments/:id/orders/:alias` `{"value": ...}` | sends the order to the bound devices (see "Organises the home") |
| `POST /api/v1/zones/:id/orders/:orderKey` `{"value"?: ...}` | sends a zone order to the equipments of the zone and its sub-zones (see "Organises the home") |
| `GET /ws` (WebSocket) | live events (see "Live events" below) |
| `GET /`, `GET /wifi.html`, `GET /assets/<file>` | the interface (see "Shows the home in the browser") |
| `/api/v1/recipes`, `/api/v1/recipe-instances` | the recipe and its instances (see "Runs the motion-light recipe") |
| `GET /api/v1/plugins`, `GET /api/v1/plugins/store`, `POST /api/v1/plugins/store/refresh`, `POST /api/v1/plugins/install`, `POST /api/v1/plugins/:id/update`, `POST /api/v1/plugins/:id/uninstall` | Sowel's plugin routes, for the script recipes: the installed ones, the catalogue, their install, update and removal (see "Runs script recipes") |
| `GET /api/v1/system/resources` | the memories, the storage and the script recipes' rows (see "Shows its resources") |
| `GET /api/v1/health` | Sowel's health route, public (see "Answers a health check") |

Errors are `{"error": "<message>"}` (400, 401, 403, 404, 405, 409, 411, 413, 415, 426, 429; 500 `Update failed: <message>`, `Update check failed: <reason>` and `Download failed: <reason>`, and 501 on the update and check routes (501 on the backup routes too, through the plain handler); 502 for an order no device took; 503 `Busy` beyond 4 requests at
once, or beyond 2 orders from the API at once, or for a 5th live client). A request with a body is refused with 415 unless it is sent as
`application/json`, so a web page cannot send one from the browser; the exceptions are the update route and the backup restore, which take
`application/octet-stream` (a cross-origin form cannot send that type, and the token is required). The lists of devices and equipments are sent in chunks (HTTP chunked transfer), so
their size never weighs on memory; the files are written the same way. It prints `serving:
http://127.0.0.1:<port>`; `--verbose` also prints the measure lines. `--pair` adds the devices to
the same file. Ctrl-C writes the store and exits 130.

**The pairing window.** Joining stays closed until the route opens it; the radio loop applies the
request at its next turn (a request made before the first turn is applied at the first), the
window is open until its time ends, on `time` 0, or on Ctrl-C (joining closed, best effort). From
the opening, the coordinator follows the devices that join or announce themselves (at most 32 per
window; the devices of earlier windows are let go at each opening, and the ones still being set up
are kept), then, once the time is over, until their identifications, enrollments and reporting
setups are done (at most 70 s; `reporting: <address> cut short` for a setup cut), and only
listens again after that. `remaining` counts whole seconds, rounded up. The lines are printed
without `--verbose`: `pairing: open for <n> s`, `joined:`, `device:`, `reporting:`, `pairing:
closed`, `pairing: device store full (64), <address> ignored`, and `pairing: failed: <reason>`
when the radio refuses the opening (kept in `error` until the next `POST`; the window stays
closed and the engine goes on). A device deleted from the home that announces itself during a
window comes back as a new device; a setup still running at its deletion does not bring it back,
and a setup cut short at the cap is abandoned. The route needs the token (decision D49).

#### Live events

`GET /ws` is Sowel's WebSocket: the token comes in the `Authorization` header or in a `bearer.<token>` subprotocol (the first offered other than `bearer.none`); the first offered `bearer.` subprotocol is echoed back; after the upgrade, no token closes the socket with 4001 `Authentication required`, a token that is not a live access token with 4001 `Invalid token`, or with 1013 `Home not loaded` when the box serves no home of its own (the bare safe mode, or a home that cannot be read: it knows no token, the right one included, and Sowel reads 4001 as a link revoked for good) (the `Host` and `Origin` checks, 4003, come first, the 5th page client's 1013 after); a session that merely expires later does not close an open socket, but the end of its account's sessions does (a role or `enabled` change, a deletion, a password change: closed with 4001 within a second, as a detach closes Sowel's). The first message is `{"type":"connected","message":"Connected to Sowel engine",
"version":"<the running version, the one /api/v1/health gives>"}`. A client sends `{"type":"subscribe","topics":[...]}`, which replaces its
topics (`system` always included; unknown names ignored), or `{"type":"ping"}`, answered by
`{"type":"pong"}` in the next batch (one waits, however many were sent), and then receives, every 200 ms when
there is something, one JSON array of Sowel's events in the order they happened, keeping only
the last event of a device data, an equipment binding, a status or a zone within the 200 ms.
Fed topics: `devices` (discovered, data updated, status changed, removed), `zones` (created, updated,
removed, aggregate changed), `equipments` (created, updated, removed, data changed, status
changed, order executed or failed, with the recipe as source when a recipe sent it), `recipes`
(instance created, removed, started, stopped, state changed, error), `modes` (created, updated,
removed, activated, deactivated), `system` (settings changed, sunlight changed, `system.sowel.changed`: Solite's own, spec 064; `system.update.available`, `.progress` and `.error`: Sowel's, spec 065, see "Updates itself from a signed file"). At most 4 page clients, and one seat
of its own for the client that comes with the token of the Sowel the box is attached to (decision D129): four open pages never keep Sowel out, and a second socket with Sowel's token takes the seat (the older one is closed 1001 `Going away`, its queue dropped). A client
whose queue passes 256 events or 8 KB (32 KB for Sowel's client, which listens to six topics and must get a pairing's burst whole) is closed (1013) and reconnects; one silent for 60 s, or
that cannot be written to for 5 s, is dropped; a message over 1 KB closes it (1009); an `Origin`
other than the API's own address or the interface's development server closes it (4003).
`GET /ws` without an upgrade answers 426 `Upgrade Required`, a WebSocket version other than 13
400 `Unsupported WebSocket version`, another method 405; an upgrade on any other path 400; Ctrl-C
closes each client with 1001. The host accepts at most 64 connections at once (a 65th is closed
without an answer); a request must arrive within 10 s of opening its connection, and each answer closes its
connection (`Connection: close`).

### Serves Sowel's API from the box

The radio image serves on port 80 of the local network, over IPv4. The box is kept on the home's
own network (not a guest network) with no router port forwarded to it (decided by the user,
2026-11-22, decision D33). The `Host` rule accepts private IPv4 addresses, the box's name
(`solite-<6 hex digits>`) and its suffixes (`.local`, `.lan`, `.home`, `.home.arpa`), and the
mDNS alias as the box announces it, `solite` and `solite.local` only (spec 109; accepted whether
or not the box holds the alias), the page and `/ws` alike; the name is the box's DHCP host name and its mDNS
host name (`solite-<6 hex digits>.local`, see "Attaches to Sowel"), except through the setup
hotspot, which accepts any (see "Joins Wi-Fi from a phone"). The routes and errors are those of the Mac host,
except:

- A request that comes in through the setup hotspot is served by the hotspot's rules (see "Joins
  Wi-Fi from a phone"): any `Host`, the Wi-Fi page and its three routes only.
- `GET` and `POST /api/v1/integrations/solite/permit-join` answer as on the Mac, behind the token
  (decision D49); pairing also opens at a power-on boot or from the serial console's `pair` line,
  over the USB cable (decision D36).
- On `/ws` the refusals come after the upgrade, as close codes: 4003 for a wrong host, 4003 for an
  origin not allowed, 1013 for a 5th page client (Sowel's seat is its own, as on the Mac) or a home not loaded. The development origins (`http://localhost:5173`,
  `http://127.0.0.1:5173`) are accepted as on the Mac. The subprotocol `bearer.none` is echoed; the token is read from the second subprotocol (or the `Authorization` header), so a client that offers only `bearer.<token>` gets no subprotocol echoed and its browser drops the socket.
  A dead client is found by TCP keep-alive (about 45 s) instead of 60 s of silence.
- A body sent without a length is answered 411 `Length required` (the update route is the exception: with neither `Content-Length` nor `Transfer-Encoding` its body is empty, which pulls the latest release; a chunked upload to it is 411, and the backup restore keeps its 411); a body over 16 KB, 413 (except
  the update route's, streamed up to 5 MB and a header, see "Updates itself from a signed file", and the backup restore's, streamed up to 2 MiB); a body
  that stops for 2 s, or that is not there whole after 10 s (the update's and the backup restore's have no total), 408 `Request timeout`, its connection closed; a request head over 4096 bytes,
  431 (the backup's password header can need 1536 of them). A method other than GET, POST, PUT, DELETE and PATCH is answered 405 by ESP-IDF itself.
- A body that nests arrays and objects deeper than 16 levels (`MAX_JSON_DEPTH`) is
  answered 400 `JSON nested too deeply` before any parse, on every route that reads a JSON body, whatever its method or declared type
  (the public routes, the accounts', the recipe install by repository, the others): one pass over
  the bytes counting `[` and `{` outside strings, so a deep parse never grows the stack of the
  thread that serves the request (the deepest real body, a recipe's params at their own limit of 8
  levels inside their envelope, nests 9). A WebSocket message nested over 16 levels is ignored
  the same way.
- On the box the server is one task (ESP-IDF's): it waits at most 2 s for the next bytes of a request (an inactivity gap, so a large upload that keeps flowing is not cut), and a connection that sent its headers and never its body holds that task for 2 s, during which every other request waits. The task answers 408 and moves on.
- In safe mode (see "Supervises its engine") every request that is not a `GET` answers 503
  `{"error": "Safe mode: the engine is stopped"}`, except the account's routes (`/auth/*`),
  `POST /api/v1/system/update`, `POST /api/v1/system/version/check`, `POST /api/v1/system/restart`, `POST /api/v1/plugins/:id/uninstall` (the way out of a script that breaks the engine) and the link with Sowel's (`DELETE /api/v1/system/sowel`, `POST /api/v1/system/sowel/pairing-code`, `POST /api/v1/system/sowel/pair`: the link is made and broken from either side in safe mode too, D129); a restore and a factory reset are refused too.
- A box in safe mode that serves an empty home in place of its own (the bare safe mode, or a home
  that cannot be read) answers 503 `{"error": "Safe mode: the home is not loaded"}` on every
  route behind the gate, `GET` included, whatever the token: never a 401, which Sowel reads as a
  link revoked for good, nor a 403 `Setup required`. `/health`, `/auth/status` and the interface's
  files answer as usual.
- At most 12 connections are open; beyond, the least recently used is closed. At most 4 requests
  are answered at once; a 5th gets 503 `{"error":"Busy"}`.

The interface is served from the firmware: every file is gzip (`Content-Encoding: gzip`), with the
cache headers of the Mac. The engine never waits for the network: a lost link is retried while the
garage runs.

### Protects the home with a password

A home with no password asks for one: no default password exists. The first person to open the
interface (or to call `POST /api/v1/auth/setup`) gives a user name, a display name and a password,
and a person at the box confirms (decisions D47 to D49).

- **The first account**, Sowel's admin: an id, a `username` (1 to 64 characters, no control character), a
  `displayName`, a `language` (`fr` or `en`, `fr` when missing), a creation date. The password is
  8 to 128 characters and at most 512 bytes (400 `Invalid field: password` otherwise). It is
  hashed with PBKDF2-HMAC-SHA256 (a 16-byte random salt, 10 000 iterations stored with the hash)
  and compared in constant time; on the box a hash takes about a second, with the home's lock
  released, so the radio loop is never held by a login. The account and its hash are in
  `auth.json` (`/data` on the box, the data folder on the Mac), written by the saver within 2
  seconds, once per setup or reset, never per login; `{"version":1}` means no account. An
  `auth.json` that cannot be read, or whose version, user, scheme (`pbkdf2-sha256`), iterations
  (1 000 to 1 000 000), salt or hash is wrong, stops the start (`auth: <file>: cannot read:
  <reason>`), never read as "no account". A home from before this change has no `auth.json`: setup
  is required and nothing of the home is changed. The password and the tokens are never stored,
  logged, or sent but in the tokens' own answers.
- **A lost home is said** (on the box). The box keeps outside `/data` a witness that it holds a
  home (an account or a device), written only when that changes: set by a setup, cleared by a
  factory reset, brought up to date after a restore. A start that finds the witness set and neither
  `auth.json` nor `devices.json` logs `storage: the home was lost: ...`, `GET /api/v1/auth/status`
  answers `{"setupRequired": true, "homeLost": true}` (`homeLost` is absent otherwise) and the
  first-start screen says that the home's files are gone and advises to restore a backup. The first
  account can still be made, which ends the warning; until then every start says it, whatever
  devices joined meanwhile (the box keeps that verdict beside the witness). A box whose
  whole flash is erased has no witness and says nothing.
- **Other accounts** (spec 077, Sowel's users): up to 7 more, 8 in all, each `admin` or `standard`
  (Sowel's two roles), with the same bounds as the first. They are in `users.json` (`{"version":1,
  "owner": <the first account's id>, "users": [...]}`, at most 4 KiB, each entry Sowel's `User`
  fields and a password record as `auth.json`'s), **never held in RAM**: a login or a route reads
  it and drops it, as the mode impacts. A `users.json` made under another first account is removed
  at the start (a factory reset by an older release must not bring old accounts back). A
  `users.json` that cannot be read, or past 4 KiB (past 8 KiB it is not read at all, and is not
  taken for a missing one), is logged once: the first account still logs
  in, no other does, and every `/users` write answers 500 `Users file unreadable` (the file is
  never overwritten; the factory reset removes it). The file's parser ignores the fields it does
  not know, so a rollback from a later release keeps the accounts; the next write drops them. The first account is always `admin` and
  enabled: it cannot be demoted, disabled or deleted (400 `Cannot change the first account`), it
  is the way back, and the link with Sowel is bound to it. User names are unique across the two
  files (409 `Username already exists`, case-sensitive). A create past 8 accounts, or whose file
  would pass 4 KiB, is 409 `Too many users` (7 accounts of ordinary names fit; 7 at the longest
  names may not). `lastLoginAt` is kept in RAM since the start for every account, never written.
- **Sowel's `/users` routes** (administrator only): `GET /api/v1/users` (the first account first,
  then by `createdAt`); `POST /api/v1/users` `{username, password, displayName, role?}` (`standard`
  by default) → 201 the `User`; `PUT /api/v1/users/:id` `{displayName?, role?, enabled?}` → the
  `User` (404 `User not found`; 400 `Cannot disable your own account`, then 400 `Cannot remove
  the last admin`, never met while the first account is an admin; 400 `Cannot change the first
  account` when its role or `enabled` would change; 409 `Users file is full` when the file would
  pass 4 KiB); `DELETE /api/v1/users/:id` → 204 (400 `Cannot delete your own account` first, 400
  `Cannot change the first account`, 404). A change of role or `enabled`, a deletion and a password
  change close every session of that account and its open live connections. Unknown body fields are ignored, as Sowel's.
- **Sowel's `/me` routes** (every account): `GET /api/v1/me` → the session's `User`; `PUT
  /api/v1/me` `{displayName}` → the `User`; `PUT /api/v1/me/preferences` `{preferences: {language}}`
  (`fr` or `en`, other keys, `theme` included, accepted and dropped) → the `User`; `PUT /api/v1/me/password` `{currentPassword,
  newPassword}` → `{success, accessToken, refreshToken, expiresIn, user}`, the account's other
  sessions closed (401 `Current password is incorrect`, 401 `Invalid or expired token` for an account disabled or deleted while it hashed, 409 `Users file is full`; two hashes, 2 to 3 s on the box, counted
  with the attempts). The first account's changes are written to `auth.json` by the saver, the
  others' to `users.json` in the request's call (409 while a backup reads the files).
- **What a standard user may do**, Sowel's allow-list: after the token, a `POST`, `PUT`, `PATCH`
  or `DELETE` of a `standard` session passes only for an equipment's or a zone's order, a mode
  turned on or off or applied to a zone, a recipe action, its own `/me`, `/me/preferences` and
  `/me/password`, and the logout; any other write is 403 `{"error":"Admin access required"}`
  before its body is read. Every read is open to both roles but `/users`, `/backup` and `GET
  /settings` (Sowel's admin-only reads) and the box's own `GET /system/resources`, `GET
  /system/supervisor` and `GET /integrations/solite/permit-join` (403). `GET /system/sowel` stays
  open, so everyone sees the link's card. Sowel's own token has this list too, plus the detach of
  its own link.
- **The confirmation at the box.** The core asks an adapter, `Presence`, whether a person at the
  box confirmed. The Mac host (loopback only) confirms always. The box, until its button is wired,
  confirms during the 10 minutes after a power-on boot (power-on, external reset or USB, as the
  pairing window), never after a software restart or a crash; the refusal says "Unplug Solite and
  plug it back in, then try again within 10 minutes". A button adapter (confirms 120 s after a
  press: "Press the button on Solite, then try again") is in the core, not yet wired. A refusal is
  403 `{"error": "<what to do>", "confirmRequired": true}`; nothing is written. The setup hotspot
  does not restart the box when it joins a network: the 10 minutes after the power-on still run,
  so the first account can be made from the home's network right after. The hotspot itself never
  serves `/auth/setup` (403 `Wi-Fi setup only`).
- **Sowel's routes**, mirrored from `src/api/routes/auth.ts`. `GET /api/v1/auth/status` →
  `{"setupRequired": <bool>}`, plus `homeLost: true` when the home was lost (see "A lost home is
  said"). `POST /api/v1/auth/setup` `{username, password, displayName,
  language?}` → 201 with Sowel's `AuthTokens` (`accessToken`, `refreshToken`, `expiresIn` 900,
  `user` as Sowel's `User` with `role`, `preferences.language`, `enabled`, `lastLoginAt`,
  `createdAt`: login, setup and refresh answer the session's own account); an account already there is 403 `Setup already completed` (checked before the body),
  two setups at once make one account. `POST /api/v1/auth/login` `{username, password}` → 200
  `AuthTokens`, else 401 `Invalid credentials` (no account included; a wrong user name costs the
  same hash as a wrong password); a disabled account with the right password is 403 `Account
  disabled` (decided after the password, so a stranger does not learn the name exists). `POST /api/v1/auth/refresh` `{refreshToken}` → 200 a new
  `AuthTokens` (the old session is closed), else 401 `Invalid refresh token`. A renewal whose
  answer was lost can be asked again: the replaced refresh token gets the same new tokens
  (`expiresIn` then what is left) for 60 seconds, while neither of them was used; a logout, a
  password change, a change of role or `enabled` and a deletion end it with its session. `POST
  /api/v1/auth/logout` `{refreshToken?}`, behind the gate → 204; the session of that refresh token
  is closed, its access token too. Bodies are checked as the other routes (`Invalid JSON`,
  `Unknown field: <f>`, `Invalid field: <f>`, `Missing field: <f>`, 415 without `Content-Type:
  application/json`).
- **Sessions** are opaque (not JWTs): an access token (32 hex characters, 15 minutes) and a refresh
  token (30 days), with the account's id and role. At most 8 are kept for all the accounts, in RAM
  only; a 9th login drops the one opened first, whoever's it is, and a
  restart ends them all (the user logs in again; the account stays). A refresh token sent as a
  bearer is refused. `lastLoginAt` is the last login since the start. A session or an attempt dated
  before the box's clock was set moves with the clock's jump, and the account's creation date too
  (`auth.json` is written again). One dated more than 10 s after a request's time is dropped (the
  clock went back); up to 10 s it is kept, since a request keeps the time it read on arrival while it
  hashes a password or waits for its turn, and can pass after another whose time is later. A
  request that read its time before the clock was set drops none.
- **The gate.** Every route of `/api/v1`, existing or not, but `/auth/status`, `/auth/setup`,
  `/auth/login` and `/auth/refresh`, goes through Sowel's gate before the 413 and 415 checks (an
  unauthenticated POST is 401, not 415 or 413), in Sowel's order: no account 403 `{"error":"Setup
  required","setupRequired":true}`; no `Authorization: Bearer <token>` 401 `Authentication
  required`; a token that is not a live access token 401 `Invalid or expired token`. The interface's
  files need no token. The `Host` check comes first (403 `Forbidden host`). The Mac host and the
  box apply the same rules, except that the box answers what it decides from the request's head
  before the gate: 411 `Length required`, 413 for a body announced over 32 KB and 128 bytes, 408 for a body that
  stops (see "Serves Sowel's API from the box").
- **Brute force.** Setup and login together: at most 10 attempts per minute for the whole box (the
  core does not see addresses), then 429 `Rate limit exceeded, retry in 1 minute` without hashing.
  Only an attempt that would hash counts (a 400, 403 or 415 does not). Open sessions and their
  refresh keep working while the limit is reached.
- **`/ws`** needs the token too (see "Live events").
- **Factory reset**: `POST /api/v1/system/factory-reset` (Solite's, an empty body or `{}`), behind
  the gate, then the confirmation (403 as above), then 409 `Pairing in progress` while the pairing
  window is open or a device is still being set up, or 409 `Recipe install already in progress`
  during a recipe job. It erases, with their live events, every
  recipe instance, the installed script recipes (the runtimes dropped, the files removed by the
  saver), equipment, device (forgotten: it stays in the Zigbee network) and zone but the
  root (its name and description back to a first start's), the settings, every account
  (`users.json` removed and the devices' readings emptied: the slots of `device-values.json` on
  the box, the file on the Mac), the history (its places and `history.ring`) and every session, then answers 204; `auth.json` becomes `{"version":1}`. The API then answers 403 `Setup
  required`. It keeps the Zigbee network and its keys (`zigbee.json`), the Wi-Fi settings and the
  network setting, so the deletion is partial: forgotten devices come back when they announce
  themselves during a pairing window.

### Attaches to Sowel

A box becomes an annex of a Sowel: the box stays the owner of its annex and its interface is the
same attached or not; Sowel shows and operates it (decision D125, which replaces D91's read-only
part). The box needs to know nothing of Sowel but the pairing.

The box's on/off reading and order are `on_off_state` and `toggle_power`. A Sowel older than 1.109.0
does not know these names: it does not count the box's lamps as lights and its "all lights" skips
them (a known limit).

- **The pairing code**: `POST /api/v1/system/sowel/pairing-code` (Solite's, behind the gate, an
  empty body or `{}`) answers 201 `{code, expiresAt}`: 6 digits, valid 5 minutes, one at a time (a
  new code replaces the old one), kept in RAM only. 409 `Already attached to Sowel` while attached.
- **The pairing**: `POST /api/v1/system/sowel/pair` (Solite's, no token: the code is the proof)
  takes `{code, name, url?}` (`name` 1 to 64 characters, `url` 1 to 128, no control character) and
  answers 201 `{token, name, version}`, the box's name on the network (`solite-<6 hex>`, `solite`
  on the Mac) and its version. The token is `swl_` and 64 hexadecimal characters, shown once. A
  wrong, an ended, a spent or an absent code is 401 `Invalid pairing code`; 403 `Setup required`
  without an account; 409 while attached; 429 `Rate limit exceeded, retry in 1 minute` after 10
  attempts in a minute (the window is the code's own: it never blocks the login, and the login
  never blocks it).
- **The token** opens `/ws` and the API with the rights of a `standard` session (Sowel's allow-list
  of spec 077) plus its own detach (`DELETE /system/sowel`), with no end date, until a detach:
  every other write is 403 `Admin access required` before its body is read, and the reads a
  standard session is refused stay refused (`/users`, `/backup`, `GET /settings`, the resources,
  the supervisor, the pairing window). The `/me` routes answer it 401 `Not authenticated` (no
  account behind it).
  A detach (or a factory reset) closes at once every live connection opened with it: close code
  4001 `Invalid token`, within a second, on the host and on the box; the other connections stay.
  On `/ws` the token has a seat of its own beside the four pages' (see "Live events", D129), and
  its queue holds 32 KB where a page's holds 8.
  A device renamed or moved to a zone on the box is the live event `device.updated` `{device}`
  (topic `devices`, the whole device as `device.discovered` carries it; Solite's own, D129), so
  that the Sowel the box is attached to follows the name without reading the lists again.
  A box whose home is not loaded (the bare safe mode) never says the token is revoked: it closes
  `/ws` with 1013 and answers 503, so Sowel tries again until the home is back.
  In safe mode the detach, the pairing code and the pairing pass (the link is breakable from
  either side even then, D129). In every mode a pairing and a detach are written to `sowel.json`
  before they answer (through the home's files: the `impacts` thread on the box), not left to the
  saver's next turn: a box switched off as Sowel reads the answer keeps the link Sowel was told of.
  One writer of the file at a time: a request that finds the saver writing it answers once that
  write has ended; the saver then has nothing left to write. During an export the file is left to
  the saver, after the export (in safe mode, to the next change of the link).
  Attach and detach are the live event `system.sowel.changed` `{attached}` (topic `system`, Solite's
  own), which makes an open page's card follow an attach made from Sowel's side.
  The box keeps its SHA-256 only, in `sowel.json` (`tokenHash`, `name`, `url`, `attachedAt`),
  apart from `auth.json`, which keeps its shape, and bound to the account it was made under
  (`accountId`; a link of another account, from a reset made by an older build, is dropped, the
  file emptied and the line logged): a build without this feature never reads it and
  runs the box detached. A missing or invalid `sowel.json` means not attached (logged, the start
  never fails). The file is not in the `/backup` archive; a restart keeps the link, a factory reset
  empties it, a restore leaves the box's own, unless `?accounts=true` brings the accounts of another box: the
  link, made under another account, is dropped and logged at the next start.
- **The state**: `GET /api/v1/system/sowel` answers `{attached, name, url, attachedAt, boxAddress,
  boxName, connected}` (spec 103). `boxAddress` is `http://<IPv4>` of the box on the home network,
  read on the request's own connection (the socket's local address; `:<port>` when the server's port
  is not 80), `null` when the request did not come over the home network (the Mac host's loopback,
  the setup hotspot) or the address cannot be read; the firmware hands the raw address to the core,
  whose `lan_address` keeps an IPv4 address, reads `::ffff:a.b.c.d` as IPv4 and gives nothing for
  the unspecified address or a true IPv6 address. `boxName` is `solite-<6 hex>.local`, the box's mDNS
  name, `null` on the Mac host. Neither is stored: each request reads them again. `connected` is
  true when the box is attached and the live hub holds at least one client opened with Sowel's token
  (false when not attached, even while a Sowel client is still in the hub before its 4001 close);
  it falls to false at once when Sowel closes its socket, and, when its network is cut or its
  machine loses power, once the keep-alive drops the client (about 45 s on the box, 60 s on the host).
  `DELETE /api/v1/system/sowel` detaches (204, the token is revoked at once; 404 `Not attached to
  Sowel` when it is not).
- **The interface** (the Sowel page, "Link with Sowel", spec 103): the card has a status pill (Not
  attached, Waiting for Sowel, Attached). Not attached, one sentence and "Attach to Sowel"; with a
  code, the two values Sowel's form asks for, in its order: "Solite's address" (`boxAddress`, the
  page's own address when it is `null`) with, under it, "Or by its name: `<boxName>`" (left out when
  `boxName` is `null`), then "Pairing code" (6 digits, large, monospace), each with a Copy button
  (the Clipboard API, else a selection and the browser's copy command, as a plain `http://` page on
  the home network has no clipboard, else the value left selected; the button reads "Copied" for
  1.5 s), a bar of the time left (full at 5 minutes, the warning colour under 60 s) with "Expires in
  m:ss" and a "New code" link; a code ended unused shows its message and the primary "New code".
  Attached, the card names the Sowel with a sentence, lists "Connection" ("Connected" or "Not
  connected", from `connected`), "Address" (the Sowel's `url`, a link opening a new tab, left out
  when Sowel gave none) and "Since" (date and time, the browser's locale), and offers "Detach from
  Sowel" (error colour) with a one-sentence confirmation; it reads the state again every 10 s while
  the page is visible, and at once when the page becomes visible again. Attached or not, no banner
  and no write refused: every page behaves as detached.
- **The announce** (spec 102, increment 110b): the radio image announces the mDNS service
  `_solite._tcp` on port 80 through ESP-IDF's `mdns` component once the box has an address and its
  server, with its name as host name (`solite-<6 hex>.local` resolves to it) and instance, and
  the TXT Sowel's attach form reads: `name=solite-<6 hex>`, `version=<the running version>`,
  `attached=1` or `0`. The serving loop reads the link's state every 2 s and sets `attached` again
  when it changed, so an attach or a detach is announced within 2 s. A failure of the announce is
  one logged line (`mdns: <what failed>`) and the box serves as before; without a link nothing
  announces; the announce runs on Wi-Fi and on Ethernet alike. With it the box answers the alias
  `solite.local` for its current address (spec 109), moved with each new lease: before adding it,
  the box asks for `solite.local` for 2 s and adds it only when nobody answers; when another device
  answers, it keeps its own name only (`mdns: solite.local taken, kept solite-<6 hex>.local`). Two
  boxes starting together may both take it. Added, it logs `mdns: solite.local for <ip>`; in safe mode the announce runs (the server does), in the bare safe mode with
  `attached=0`. The box has no IPv6 address and says so (spec 125): the answer to a question
  about its name or `solite.local`, for either address, holds the IPv4 address and an NSEC record
  (RFC 6762, section 6.1) saying the name has no other, so that a page opened by the name does not
  wait for an IPv6 address. Should the box have one, its own name is answered with it and no NSEC,
  and `solite.local`, announced for the IPv4 address only, still says it has no other; a probe's proposed records and a goodbye carry none. The component is ESP-IDF's `mdns`
  1.8.2, vendored with this one change (`vendor/mdns`). The card shows the box's IPv4 address
  first (spec 103).

### Counts energy

An energy meter (spec 096, increment 086b of the energy design, decision D121) shows what it used
this hour, today, this month and this year, in Sowel's names, kept across a restart and a power cut.

- **Tracked meters.** A tracked meter is an equipment with a data binding whose alias is `energy`
  and whose category is `energy` (Sowel's test), bound to a device that has an `energy_total` data.
  At most 5 are tracked (a main meter and four others). The meters tracked keep their place; when
  one is free, the equipments that qualify and have none take it in the equipments' order
  (creation order). When the 5 are taken, a sixth is not tracked and the box logs `energy:
  <name>: not counted, 5 meters already counted` once per change of the equipments that leaves it
  out. A meter that is counted is never displaced: its totals are kept nowhere else (D161). A `switch`, a
  light, a `heater`, a `water_valve`, a `pool_pump`, a `vmc` or a `thermostat`, which come with an `energy` because
  their device measures it, leave two places free for the main meter and the production meter, less those
  these two hold (`energy: <name>: not counted, 2 left for the meters of the house`). An equipment that
  is not counted keeps its bindings and its live values; its page shows no total and does not say why,
  only the log does. The places are
  checked at the start, after every change of the equipments (created, updated, deleted, a binding
  added or removed), after a device is deleted, and when a device gets its first `energy_total`
  (a meter bound before its plug's first counter report is tracked from that report, which sets
  the value it counts from and credits 0), in the same call. A meter whose equipment is gone, or
  no longer qualifies, loses its place and its counters, so a later meter starts at 0. A change of
  type keeps the place while the binding qualifies, and a disabled equipment keeps counting. Two
  equipments on one device are two meters crediting the same Wh.
- **The four counters.** `energy_hour`, `energy_day`, `energy_month` and `energy_year` are the Wh
  used since the start of the current local hour, day, month and year in the home's time zone
  (`home.timezone`, UTC when unset), whole Wh. The credit is the device's counter difference,
  never a sum of events: each meter keeps the counter value it has accounted for (`energy_total`
  in Wh, `round(kWh x 1000)`), and a report credits `counter - accounted`, with the rules of the
  device's own `energy`: no accounted value yet gives 0 and sets it; a counter that went back, or
  a credit above 10,000 Wh, gives 0, sets it again and logs `energy: <name>: counter went back` or
  `counter jumped by <n> Wh, nothing credited`; a credit of 0 changes nothing. A meter that takes
  a place starts at 0 and counts from its device's current counter. Each counter carries the
  period it counts; before a credit and at each turn of the engine one whose period is not the
  current one starts again at 0, so a period that ended while the box was off is closed at the
  first turn after the start and the first report's credit lands in the current periods. A day of
  23 or 25 local hours counts its Wh in one day; the two 02:00 hours of an autumn night are two
  hours. A change of time zone keeps the counters whose period is the same in the new zone (the
  day when the local date is the same, the hour when it starts at the same instant) and starts
  the others again. Before the clock is set (a boot without network) nothing is credited and no
  period changes; at the first turn with the clock set the ended periods are closed, then each
  meter whose device's counter is above its accounted value is credited at once (the Wh held in the
  device's counter), with the cap of 10,000 Wh (above it: 0 and a log line). A clock set back
  starts again the counters whose period changed and credits nothing twice.
- **What is served.** `GET /api/v1/equipments` and `GET /api/v1/equipments/:id` give a tracked
  meter Sowel's `computedData`: four entries in the order hour, day, month, year,
  `{alias, value (Wh, a whole number), unit "Wh", category "energy", lastUpdated}`, `lastUpdated`
  being now, and `null` while the clock is not set. An equipment that is not tracked has no
  `computedData` field. `/ws` sends `equipment.data.changed` with `previous: null` for each of the
  four aliases, in that order: after a credit, at most once a minute per meter (a credit within a
  minute of the last send is sent when the minute is over); at each change of local hour for every
  tracked meter, credited or not (while the clock is set); when a meter takes a place (its zeros);
  and at the first turn with the clock set after a start or the clock's wait, for every meter.
  The events are built only when a client listens.
- **Kept.** `energy.json`, `{"version": 1, "meters": [...]}` (an `equipmentId`, a `deviceId`, the
  accounted value and each counter with its period; about 330 bytes a meter, at most 8,128 bytes),
  is written by the saver every 30 minutes when something changed (a credit, a period closed, a
  place taken or freed), and at a stop, a flush (`saves flush`) and before an update's restart;
  never before the clock is set but at a stop. A meter that takes a place (or gets its first
  accounted value) makes the content due at the next turn, so a cut in its first 30 minutes never
  loses its starting point. It is written a meter at a time. On the box it is a slotted name of
  `energy.slots` (see "Keeps devices, in Sowel's format"): one write is one 4 KB sector, in
  place, no write of the directory or the allocation table, `flash: <n> writes since boot
  (energy.json, <ms> ms: write <a>, sync 0, names 0)`; at most 48 writes a day plus a few for
  stops and meters placed, about 91 erases of a sector in 10 years. The Mac host keeps it as a
  plain file. At the start (after the devices and the equipments) it is read and never fails the
  start: a file missing, unreadable, of another version or over its cap is logged once (`energy:
  file ignored: <reason>`) and every meter starts at 0 from its device's counter; an entry whose
  equipment is gone or no longer qualifies, past the fifth, or a duplicate, is skipped (one line
  with the count). A power cut or a restart costs no Wh once a meter's first write is done: the
  counters and the accounted value are written together and the first report after the start
  credits `counter - accounted`, so the counters come back to the device's figures whatever was
  written last; what a cut moves is where up to 30 minutes of Wh are counted (the period current
  at that report).
- **Reset and restore.** A factory reset removes `energy.json` (on the box its slots are emptied)
  and empties the meters. A restore brings it back when the archive holds it (spec 108; on the box
  into the slots) and never removes it: at the next start the entries of equipments that are not in
  the restored home are skipped, and a home restored onto its own box keeps its counters.
- **Limits.** The counters have no history: the half-hour log, the Energy page, peak and
  off-peak hours and prices, meters that report power only, and the timed action are not in the
  box (the roadmap's Energy row).

### Organises the home in zones and equipments

As in Sowel, nothing acts on a device directly: a **zone** holds **equipments**, and an equipment
binds device data and orders under **aliases**. A device has no room of its own: it is in the
rooms of the equipments that bind it. Zones and equipments are also made from the interface, and an
equipment is completed from it: its bindings added and removed one by one, its devices replaced,
enabled and disabled (see "Shows the home in the browser").

- **Zones**: a tree under the root zone `Maison` (id `00000000-0000-0000-0000-000000000001`,
  always present). `GET/POST /api/v1/zones`, `GET/PUT/DELETE /api/v1/zones/:id` with Sowel's
  rules and messages: the root cannot be deleted, nor a zone with child zones or equipments; a
  zone cannot move under itself or a descendant. Deleting a zone returns its devices to no zone.
  At most 32 zones (the root included).
- **Modes** (spec 061): named states ("Day", "Night", "Away") turned on and off, with Sowel's
  `Mode` (`id`, `name`, `icon?`, `description?`, `group?`, `active`, `activatedAt?`, dates).
  `GET/POST /api/v1/modes`, `GET/PUT/DELETE /api/v1/modes/:id`, `POST /api/v1/modes/:id/activate`
  and `/deactivate` (answer `{"ok": true}`), with Sowel's texts (`Mode not found: <id>`). A list or
  a read gives each mode with its `impacts`, by name. Modes are not exclusive, except within a
  **group** (a name of at most 50 characters, trimmed, empty or `null` for none): activating a
  grouped mode first switches off the other active modes of its group (one `mode.deactivated`
  each), and an active mode moved into a group that has an active mode leaves active the one
  activated last. Activating a mode already active, or deactivating one that is not, changes and
  sends nothing. The calendar and the triggers are not served, and a script recipe's `mode()`
  answers `Not available in Solite`. At most 8 modes (400 `Too many modes (8)`); a name of 1 to 64
  characters. Kept in `modes.json` (the active state survives a restart) and in the backup archive;
  a factory reset deletes them.
- **A mode's impacts** (spec 071, Sowel's `ZoneModeImpact`): what a mode does in a zone when it
  turns on, one per (mode, zone) pair, as a list of actions: `{type: "order", equipmentId,
  orderAlias, value}`, `{type: "recipe_toggle", instanceId, enabled}`, `{type: "recipe_params",
  instanceId, params}`. `PUT /api/v1/modes/:id/impacts/:zoneId` `{actions}` sets the pair's impact
  (a replace keeps its `id`; 404 for an unknown mode or zone; 400 for a malformed action, more
  than 8 actions, or a value or params of more than 256 bytes of JSON; 409 `Mode impacts are
  full` for a 33rd pair or a change that would take the file past 8 KiB; 500 when the file cannot
  be written, and it is left as it was; 409 while a backup reads the files), `DELETE` the same
  path (204, 404 when none), `GET /api/v1/zones/:zoneId/mode-impacts` (the zone's, 404 for an
  unknown zone), `POST /api/v1/modes/:id/apply-to-zone/:zoneId` (runs that impact now, 200, 404
  when none). An action naming an equipment or an instance that does not exist is accepted, and
  skipped when run. **Turning a mode on** (`POST /modes/:id/activate`) first turns off the others
  of its group (their `mode.deactivated`, nothing of theirs runs), then runs each of its impacts,
  each action in order, then sends `mode.activated` (`{modeId, modeName}`): an order goes the way
  `POST /equipments/:id/orders/:alias` goes, a toggle as `POST /recipe-instances/:id/enable` or
  `/disable`, params as `PUT /recipe-instances/:id` with the other params kept; an action that
  cannot run is logged and the others run. The orders go in the request; the recipe actions
  (toggles and params, which call the recipes) run a few milliseconds later on the recipes' task:
  it reads the mode's impacts again and merges the actions per instance in their order (the last
  toggle wins, the params merge key by key, over the instance's own), so every instance of the
  home can be toggled by one activation and two params actions on one instance both apply. The
  latest activation wins, as in Sowel: a run of the same mode waiting for the task is withdrawn
  and the new one goes to the back (Away, Home, Away ends in Away). At most 8 activations (one a
  mode, never refused) and 8 pairs applied by `apply-to-zone` wait; a ninth pair is answered 503
  `Recipes busy`. A delivery already in a call when the mode switches can send
  its order after the mode's orders. Turning a mode off, or on when it already is, runs
  nothing; only `apply-to-zone` runs an impact again. Deleting a mode or a zone, and the factory
  reset, delete their impacts; an equipment or an instance deleted leaves the actions naming it.
  Kept in `mode-impacts.json` (a JSON array, at most 32 impacts, 8 KiB), in the backup archive,
  and **never held in RAM**: each request or activation reads the file (its size first; a file
  over its cap or that does not parse is no impact, logged once, and rewritten at the next change)
  and drops it.
- **The dashboard's widgets** (spec 075): Sowel's `DashboardWidget` (`id`, `type` `equipment` or
  `zone`, `label`, `icon`, `config` with `visibleBindings` and `timed`, `equipmentId`, `zoneId`,
  `family` `lights`, `shutters`, `heating` or `sensors`, `displayOrder`, `createdAt`), at Sowel's
  routes: `GET /api/v1/dashboard/widgets` (by `displayOrder`, then `createdAt`), `POST` (201, at
  the end of the order), `PATCH /api/v1/dashboard/widgets/:id` (`label`, `icon`, `config`: absent
  keeps, `null` clears; an empty label is kept and not answered), `DELETE` (204) and
  `PUT /api/v1/dashboard/widgets/order` (`{order: [ids]}`, each id its index, unknown ids ignored,
  `{ok: true}`). Refused: an unknown equipment or zone (400 `Equipment not found`, `Zone not
  found`), an equipment of a type without rules (400 `Equipment type not supported on the
  dashboard`), a recipe widget (400 `Recipe instance not found` or `Recipe declares no tile`: no
  recipe of the box declares one), a family other than the four (400), an unknown widget (404
  `Widget not found`), a 17th widget or a file past 4 KiB (409 `Dashboard is full`), a label over
  64 characters, an icon over 32, more than 8 shown values or one over 32 characters (400).
  Unknown fields are ignored, as Sowel's. Deleting an equipment or a zone deletes its widgets; a
  widget whose equipment or zone is gone is not answered and dropped at the next change; the
  factory reset deletes them. Kept in `dashboard-widgets.json` (at most 16, 4 KiB), in the backup
  archive, and **never held in RAM**, as the impacts. No live event: another browser sees a change
  when it reads the list again.
- **Equipments**: a tracked energy meter's answer has Sowel's `computedData` (see "Counts
  energy"); no other equipment has the field. A device removed takes its bindings away from the
  equipments, each of which then gets `equipment.updated`. 31 of Sowel's equipment types are accepted, stored, served and filtered
  by (`GET /api/v1/equipments?type=`); `home_battery`, `washing_machine` and `window` are left out on
  purpose: creating or changing an equipment to one of them answers `400 Invalid equipment type: <type>`,
  and the filter by it answers an empty list. Sowel's fields `annexId` and `cameraNotify` are ignored
  in a body and never served. Of the 31, twenty-one have Sowel's binding rules (`light_onoff`,
  `light_dimmable`, `light_color`, `shutter`, `sensor`, `switch`, `thermostat`, `button`,
  `water_heater`, `heater`, `water_valve`, `energy_meter`, `main_energy_meter`,
  `energy_production_meter`, `appliance`, `awning`, `door`, `gate`, `pool_pump`, `pool_cover`, `vmc`),
  and `light_color` counts as a light in the zone aggregation; the other ten (the ones that come
  from a network or a cloud) have no rule and no zone count (a `display` adds nothing to
  `displaysTotal`). A `vmc` is a ventilation with two relays bound as `low` (required) and
  `high` (optional): its speed is off, V1 (low on) or V2 (high on); with one relay it is on or
  off. Created from devices, the first two on/off orders of a device are `low` and `high` (a
  two-output relay gives both; two separate relays give, in the interface, `low` and `low_2` (the second renamed
  `high` by hand), and through the API `low` and the second's own key (`state`), a taken role
  falling back to the key as in Sowel). Recognition never proposes it. The three energy meters bind the `power` and
  `energy` data and no order, the main and the production one the `voltage` and `current` too; the
  `appliance` binds `generic`, `power` and `energy` data and no order. A new light, `switch`, `heater`,
  `water_valve`, `pool_pump` or `vmc` binds the `power` and `energy` its device measures, a
  `thermostat` its `energy`, `humidity` and `battery`, a `shutter` and an `awning` their `battery`, each
  under the device's key. A relay with several outputs measures them together: its power and energy go
  to no equipment on one output, only to a `vmc` that holds both. A `heater` takes those of a meter, not
  those of its own relay, which drives the pilot wire. Except on a `switch`, a `water_heater`, an
  `appliance` and the meters, the form and the missing bindings leave out the power and energy of a
  device when another equipment reads one of them. An equipment that exists keeps its
  bindings; its page offers those it misses. The `voltage` and `current` of the other types are added
  by hand. A
  second `main_energy_meter` is refused on create `409 A main energy meter already exists`, a
  second `energy_production_meter` `409 A production energy meter already exists`; a `PUT` that
  changes an equipment to one of them is allowed even when one exists, as Sowel's; the
  `energy_meter` and the `appliance` have no limit. Recognition never proposes the nine (the four
  of the energy family and the five below): they are picked by hand, and a metering plug is
  proposed as a `switch`. The `awning`, the `door` and the `pool_cover` bind a position (the
  `door` also a `generic` reading, its end-state word) and the shutter's orders (`position`,
  `state`); the `gate` binds its trigger
  (`R1` to `R4`, `command`, `gate_trigger`, or an on/off relay order) under the alias `command` and
  a `contact_door` reading; the `pool_pump` binds its relay (the order `state` and the
  data of the same key). `POST /api/v1/equipments` with `deviceIds` binds a gate's orders under `command` (the
  first; the next keep their key, a key already taken is skipped). A gate's first data binding is
  a **virtual** `state` (id `virtual:gate_state:<id>`, category `opening_state`, type `enum`, empty
  `deviceId` and `deviceDataId`): `open` as soon as one `contact_door` reading is `false`,
  `closed` only when every `contact_door` reading is `true` (a gate with a contact per leaf),
  `unknown` otherwise (no contact, or one that says nothing and none open: no value, or a device
  that is `offline`, whatever it said last); after a successful order on `command` it is `unknown`
  until any data binding of the gate updates (the mark lives in RAM, one per gate, and dies with
  the gate or a restart; a failed order marks nothing). `equipment.data.changed` with alias
  `state` is sent when the press is marked (`unknown`), after each update of a data binding of
  a gate, and when a contact's device goes offline or comes back (the derived value, no `previous`). A pool cover's first data binding is a virtual
  `cover_state` (category `opening_state`): `CLOSED` at a position of 5 or less, `OPEN` at 95 or
  more, `PARTIAL` between (a boolean or an empty reading counts as 0, as Sowel's `Number`), `null` with no position. A gate or a pool cover with no data
  binding is not `offline` for lack of bindings (the virtual binding counts), and adds no device;
  the API, the zone aggregation and the `equipment.status.changed` events agree on it. A `door`
  not `offline` counts in `doorsTotal` (and in `doorsOpen` unless its state is `closed` or
  `unknown`: its word `OPEN`, `CLOSED`, `OPENING`, `CLOSING` or `FAULT` in any case, else its
  position above 0), rolled up into the parent zones; its position is not a shutter's, and the
  awnings, the pool covers and the pool pumps are in no shutter or light count. The `water_heater` binds `state` (its relay's), `power`, `energy` (the Wh since the previous report, as in Sowel) and its water temperature, aliased
  `water_temperature` (its category is `temperature_water`, which keeps it out of the room's average); the `heater` binds its relay
  (data `on_off_state` and `generic`, the order `state`) and a meter's power and energy, relay wiring only (the pilot wire is not produced); the `water_valve` binds `state`,
  `battery` and `generic` data and the orders `state`, `irrigation_duration`, `irrigation_interval`,
  `irrigation_capacity`, `total_number` and `auto_close_when_water_shortage`, aliased `status`,
  `duration`, `interval`, `capacity`, `cycles` and `autoCloseOnShortage` (no device of the box
  produces the irrigation keys yet). On a relay with several outputs, the interface's form binds one
  output to each of these three: its order and the data of the same key, nothing of another
  output, nor the module's power and energy, which count both, and the other data and orders above as
  for any device, except for a `water_heater`, which takes its output's order and data alone; two equipments can share the relay, one per output. Recognition proposes a `water_valve` for a device with an irrigation or flow key; a
  `heater` and a `water_heater` are choices of a relay. As in Sowel, a `weather`
  equipment and a `water_valve`'s bindings stay out of the room's figures, and a valve that is
  not `offline` counts in `waterValvesTotal` (and in `waterValvesOpen` when its binding aliased
  `state` is on, `true` or `"ON"`), rolled up into the parent zones; a valve's flow is not
  counted (`waterFlowTotal` stays absent). The dashboard accepts the equipments of these
  twenty-one types. `POST /api/v1/equipments {name, type, zoneId, deviceIds}` binds every
  data and order of the given devices under their key as alias (`temperature`, `state`...), except a gate's first order (`command`) and a `vmc`'s first two on/off orders of a device (`low`, `high`; a taken role falls back to the key) (the
  interface binds otherwise: see "Shows the home in the browser");
  bindings are added or removed one by one under `.../data-bindings` and `.../order-bindings`.
  Each equipment shows its bindings with their values, `lastChanged`, `stale` (a temperature,
  humidity (of any of their categories but `temperature_device`, a chip's own, which is never
  stale, as in Sowel), pressure or luminosity silent for 65 minutes), and its `status`: `online`,
  `degraded` (a device offline among several, or a binding stale) or `offline` (all its devices
  offline, or no binding), with the reason. At most 64 equipments, 8 bindings of each kind (a stored equipment over the bound loses first its dangling bindings, then keeps its first 8 valid ones of each kind, logged once, `equipments: <name>: <n> data bindings, <n - 8> not kept (at most 8)`, and is written once).
- **What a temperature or a humidity measures** (Sowel's spec 245, D149). `temperature` and
  `humidity` mean the air of the room; the others are `temperature_outdoor`, `temperature_water`,
  `temperature_soil`, `temperature_device`, `temperature_other`, `humidity_outdoor`,
  `humidity_soil` and `humidity_other`. The `category` of a data binding is worked out on each
  read, and everything that reads it (zones, the API, the history, the recipes and their
  proposals) sees the same: the owner's choice; else `setpoint` for a `temperature` bound as
  `setpoint`, `temperature_water` for a `temperature` on a `water_heater` or a `pool_heat_pump`,
  `temperature_device` for one on an `ev_charger`; else the device
  data's category, corrected by its key (`device_temperature`, `soil_temperature`,
  `soil_moisture`). The device data keeps the category it declares. An administrator chooses with
  `PATCH /api/v1/equipments/:id/data-bindings/:bindingId` `{"category"}` (204): a temperature can
  be any temperature category, a humidity any humidity one, `null` or the default chosen again
  is no choice; 404 `DataBinding not found`, 400 `A "<default>" reading cannot be a "<category>"`.
  While there is a choice the binding also carries `defaultCategory`. The choice is stored on the
  binding in `equipments.json` (`userCategory`), so it survives a restart, a change of the
  equipment's type and a backup; removing the binding loses it.
- **Sowel's optional equipment fields** (`energyProfile`, `requireConfirmation`,
  `trackOrderOutcome`, `meteringParentId`, `separateSupply`, `localProduction`, `family`,
  `plugInHybrid`, `usualVehicleId`, `solarProfile`, `invertDirection`, `timedCommand`): kept in
  `equipments.json` as written and shown wherever the equipment is (`GET`, the `equipment.*`
  events); a `null` is not stored (the field is absent, Sowel's default). `PUT` takes
  `requireConfirmation`, `plugInHybrid` (booleans), `trackOrderOutcome` (a
  boolean or `null`) and `family` (one of Sowel's six families or `null`), else 400 `Invalid
  <field>`; Sowel's rules on the resulting type, with Sowel's body `{"error","message"}`: a family
  on a type other than `switch` is 400 `FamilyNotApplicable`, a switch made another type loses its
  family, `SeparateSupplyNotApplicable` and `LocalProductionNotApplicable` for a separate supply or
  local production on a house total, a production meter, a solar panel or a vehicle. The other
  eight fields are refused when given with a value other than the stored one (`false` counts as
  stored for the three flags whose default is `false`; an object is compared by its bytes): 400
  `Not supported: <field>`, nothing changed. `POST` ignores all twelve, as Sowel's create. One
  equipment's fields take at most 1024 bytes of JSON, all equipments' 8192: past either, 400
  `Equipment fields too large (1024 bytes each, 8192 in all)`; at load, a field of the wrong shape
  or past a bound is dropped with a warning.
- **A light on several modules is one light** (spec 122, Sowel's rule). A module of a
  `light_onoff`, `light_dimmable` or `light_color` equipment is a device's `toggle_power` order (the button) or its numeric `set_brightness` one (the slider), one per alias.
  With two modules or more, the light is on when one of them is, on every surface (page, row, tile,
  sheet, phone, the zone's card on the dashboard) and in a recipe's `get(slot, "state")`; a module's
  reading is the data of the same device and key as its order, else that device's only
  `on_off_state`; an offline module's reading is left out unless all are offline; when none of those
  says on or off the light is unknown (a dash, `null` in a recipe). The room's own count,
  `lightsOn`, also counts a light whose only module on is offline, as in Sowel. One press, or a recipe's
  `order(slot, "state", "ON" | "OFF")`, sends the same target to every module, the first one first
  on an ON and last on an OFF. The slider, or a recipe's `order(slot, "brightness", v)`, keeps the
  first dimmer's scale and value and gives each other dimmer the same share of its own scale, never
  its minimum when the share is above 0. The interface sends the orders one after the other. Every
  module is tried: when one refuses, the others have their order and the first failure is the
  answer (shown as any refused order is; answered to a
  recipe). A recipe's `on(slot, "state", fn)` hears the first module only. A mode, a button action
  or an API client that names one alias drives that one. **The plug that meters the light** is not a
  module: when the light's orders come from two devices or more, a device that measures (power,
  energy, voltage or current) and takes no brightness, colour or colour temperature order is the
  plug, unless every device of the light is such a relay; its on/off order binding is served with
  `ofPlug: true` (Sowel's field). When the light's first on/off order is the plug's, the light is
  read and driven by its first bindings alone. A light with one module sends one order and reads its
  first binding.
- **Which binding plays a role** (spec 124, Sowel's rule): every tile, row, page and sheet, and the
  phone's tap, finds a light's or a relay's state, its on/off order, a light's level, a cover's
  position and the orders that go with them by category first, then by the usual alias (`state`,
  `brightness`, `position`); a light or a relay whose on/off order has neither takes its first yes/no
  order. A yes/no setting (a child lock) listed before a light's switch is not taken for it. A
  recipe's `get` and `order` of `state` go by category, then by alias. By category only: the mean
  brightness and position on a zone's tile, its count of lights on, and the zone's orders. A
  thermostat's readings go by alias (`temperature`, `setpoint`).
- **Proposals**: from a paired device's data and orders, the core proposes an equipment type and
  its bindings, the ones the interface's form makes for that device and type, on its first channel:
  a light, a switch, a shutter, an awning, a door, a gate, a pool pump or cover and a ventilation
  take the data and orders of one channel (Sowel's candidates), the other types every data and
  order they may bind (on a relay with several outputs, a heater, a water heater and a valve: those
  of one output, see above). One file of examples,
  `crates/core/tests/fixtures/binding-plans.json`, holds the two together: a rule changed on one
  side only fails a test. What each type binds, and under which name, is one table of the core
  (`equipments::contracts`), which the interface loads; the contract test compares it with Sowel's.
  The type is the first that fits, in Sowel's order: `thermostat` (a setpoint), `water_valve` (a
  data or order key `flow`, `irrigation_capacity`, `irrigation_duration` or
  `irrigation_interval`), `shutter`, `light_color` (an on/off order and a colour data or order),
  `light_dimmable` (an on/off order and a brightness), `switch` (on/off only: a relay, a plug, the
  ZBMINIR2; nothing says it is a light), `button`, `sensor` (a measure of Sowel's sensor
  categories), or none (battery only). A colour bulb (cluster `0x0300`) is `light_color` with
  `state`, `brightness`, `color_temp` and `color` bound both ways. Bindings are under Sowel's
  aliases, `state_2` for a second `state`, at most 8 of each kind. On a thermostat, a thermostat
  device's `toggle_power` order is `power`, and that of a relay (it reads `on_off_state` and has no
  setpoint: a plug's) `state`. A thermostat's `on_off_state` reading is bound from a thermostat
  device only, under `state`: its tile, its sheet and the room's heating then offer "Turn off" while
  it is on. A relay with two outputs or more
  is proposed as one `switch` per output, each bound to its output's `state_l<n>` data and order
  under `state` and named `<device name> L<n>`: the answer is the first one, with a field `more`
  listing the others (absent for any other device); one with a brightness or a colour is proposed
  once, bound to its first output with its brightness (and colour), as the form's first candidate.
  A `switch` proposal also has `otherTypes`: `light_onoff`, `heater` and `water_heater`, each
  `{type, dataBindings, orderBindings}` for that output. Served by
  `GET /api/v1/devices/:id/equipment-proposal` (`{type, name, dataBindings, orderBindings,
  otherTypes?, more?}`, creating nothing; 404 for a device that is none), Solite's own route (D90);
  nothing computes it per measure.
- **Recipe proposals** (spec 063, D90): `GET /api/v1/zones/:id/recipe-proposals` lists the
  catalogue's entries whose `needs` the room meets: `needs` is an optional list of needs, all to be
  met, each a list of alternatives (an equipment type such as `light_onoff`, or `data:<category>`
  such as `data:motion`), at most 4 of each of at most 32 characters, the entry kept without `needs` beyond (logged); an
  entry without `needs`, for a newer firmware, or already instantiated in the room, is not proposed. The room is the zone's enabled
  equipments (sub-zones not counted). Each item is `{recipeId, name, description, icon?, repo,
  installed, params}`; for an installed recipe `params` is the settings of an instance made from the
  room (the zone slot is the room, an equipment slot takes the room's equipments of the types its
  constraint names, all for a list slot, a required slot takes its default), and a recipe whose
  required slot the room cannot fill is left out; `null` for one not installed. On the Devices page, a
  "Set up" button on each device found opens a dialog: the proposed equipment, or one per output of a multi-output relay (each name editable; for a
  relay a "Type" list, `switch` selected, with light, heater and water heater), the
  room (an existing zone, or a new one), then the recipes that fit it, each added with one click
  (installed from the catalogue first when the box does not hold it).
- **Orders**: `POST /api/v1/equipments/:id/orders/:alias {"value": ...}` sends the order bound
  under that alias to its devices, as Sowel: `state` takes `true`/`false`, `"on"`/`"off"`,
  `"true"`/`"false"`, `1`/`0` (any case, spaces ignored; empty means on) or `"toggle"`;
  `brightness` takes 0 to 254 (255 counts as 254); `color_temp` takes a whole number of mireds
  from 150 to 500 (a number or a numeric string); `color` takes `{"x": .., "y": ..}` (0 to 1) or
  `{"hue": .., "saturation": ..}` (0 to 360, 0 to 100), `x`/`y` first when both are given,
  anything else 400 `Invalid value for color`. The value is read back once the device
  acknowledges. A colour order is sent with ZCL options 0, as Zigbee2MQTT: a bulb that is off may
  ignore it while answering success. Answers: `{"success":true}` when a device
  acknowledged; 502 with the reason (`device did not answer`, `device refused the command
  (status 0x..)`, `radio busy`, `device address unknown`) otherwise; 404 `Equipment not found`,
  400 `Equipment is disabled`, 404 `Order alias not found: <alias>`, 400 `Invalid value for
  <alias>`. A device that does not answer is tried once more 2 s later; the answer comes within
  12 s; no attempt is sent with less than 4.5 s left, so an order that could not start in time
  is dropped, never sent late, and a late answer to the first attempt is never followed by a
  second one. The new state is
  read back from the device, then shows in its data, its equipment and the zone aggregation.
  Each device's last network address and endpoint are kept, so a relay is reachable after a
  restart before it speaks. An order bound
  to an output's `state_l<n>` goes to endpoint `n`. `POST .../orders/speed` on a `vmc` (`off`, `v1`, `v2`, or
  `true`/`false`, `0`/`1`/`2`, `on`, `low`, `high`) is not bound to a device: it switches the
  relays **one at a time**, the one to switch off before the one to switch on (so the two relays are
  never commanded on together), and answers success only when every step was acknowledged; the
  first failure stops it, the steps after it are not sent, and the answer is that failure's reason; a
  role bound to two devices needs both to succeed. The 12 s of the order are shared by the steps:
  a slow step can leave the break done and the make not sent, the ventilation off. `v2`
  without a `high` relay is 400 `This VMC has no high-speed relay: V2 is unavailable`, a value
  that is no speed 400 `Invalid VMC speed: ... (expected off, v1 or v2)`, a missing `low` or `high`
  binding 404 `Order alias not found: low`, all before anything is sent. Each step
  gives `equipment.order.executed` (`partOf` `speed`), a failed one `equipment.order.failed` (only for a step whose command was sent; a step never sent, by the deadline or a gone waiter, has no event);
  at the end a summary `equipment.order.executed` on `speed` (`composite`), then
  `equipment.data.changed` on `speed` with the new speed. An order on `low` or `high` themselves
  is an ordinary one: a recipe (which orders by binding), a mode or a request that sends both on
  switches both on, as in Sowel.
  Orders also come from recipes (below): those are never waited for,
  have their own bound (32, one per module of a light; past it an order is dropped and logged), and an order from the API is sent before them.
  **A device that does not answer holds back the orders to itself only**: up to 8 commands are on the
  way at once, 6 of them for the orders nobody waits for (recipes, modes), so a person's order finds a
  place. The orders to one device go one after the other, in their order, and so do the ones to the
  two relays (`low`, `high`) of one ventilation. The 12 s of an order nobody waits for start when its
  turn comes, which it waits for 2 minutes at most. A new order removes the waiting one of a recipe or
  a mode on the same equipment and alias, but for a `toggle`, which neither removes nor is removed. A
  person's order, which goes first, also removes the waiting ones that would undo it on the same output
  of the device, under any alias (a `state` OFF when a brightness is asked, a ventilation's `low` when it
  is turned off): an old order never lands after a person's newer one.
  When many devices answer together, nothing more is sent until their answers are read.
  **An order that failed is never sent again**, whoever gave it: when the device is back, the box cannot
  tell a power cut that ended from somebody who has just used the switch. The log of the recipe that
  gave it says `Order not confirmed: <equipment> <alias> → <value> (<reason>)`.
- **Zone orders** (spec 072): `POST /api/v1/zones/:id/orders/:orderKey {"value"?: ...}` sends one
  order to every enabled equipment of the zone and of the zones under it, as Sowel's
  `executeZoneOrder`, and answers 200 `{"executed": n, "errors": n}`. The keys and what they send:
  `allLightsOn` / `allLightsOff` (lights; `ON` / `OFF` on every `toggle_power` binding),
  `allLightsBrightness` (dimmable and colour lights; `set_brightness`, the value from the body,
  to every dimmer of a light, each at its share: see "A light on several modules is one light"),
  `allShuttersOpen` / `allShuttersStop` / `allShuttersClose` (shutters; the first `shutter_move`;
  `OPEN`, `STOP`, `CLOSE`), `allAwningsRetract` / `allAwningsStop` / `allAwningsExtend` (awnings; the
  same `shutter_move` and values: an awning is no shutter and a shutter no awning) and
  `allThermostatsSetpoint` (thermostats; `set_setpoint`, the value from
  the body); `allThermostatsPowerOn|Off` (thermostats; `true` / `false`) reaches a thermostat's own
  on/off only, the `toggle_power` order of a thermostat device (one with a setpoint) bound under
  `power`: the relay of a plug bound beside it is under `state` and is left alone, and a zone with
  no such thermostat answers `executed: 0` (none of the models of the table has an on/off; a
  thermostat with the On/Off cluster has one); `allHeatersMode` is
  accepted and reaches nothing either, though the box has heaters: a heater's order comes from its
  wiring, which the box does not carry for zone orders.
  Checks, in order: 404 `Zone not found`, 400 `Invalid zone order key: <key>`, 400 `Zone order
  '<key>' requires a value in the request body`, 400 `Zone order 'allHeatersMode' requires a heater
  mode`. A disabled equipment, or one with no binding of the category, is skipped. Each order goes
  as an equipment's order does (same value rules, same radio path), **one at a time**, the home
  free while the radio answers (the order queue holds two): an order whose answer is a success
  counts in `executed`, a refused or unanswered one in `errors` (the others go on). At most 32
  orders per request (the extra ones count in `errors`) and 30 s for the whole request (an order
  not sent by then counts in `errors`); a device that does not answer costs its 12.5 s at most.
- **Zone aggregation** (`GET /api/v1/zones/aggregation`), as Sowel computes it, over each zone and
  its sub-zones: average `temperature` (1 decimal) and `humidity` over every data binding of that
  category, whatever its alias, `luminosity`; `motion`, the
  number of motion sensors and `motionSince` (none while the clock is not set, that is before
  2020-01-01, as on a box that has not reached the time server: the first computation after the
  clock is set gives the time); open doors and windows; water leak, smoke; lights
  on and in total; shutters (one with two motors counts once, open when one of them is; the mean
  position is per motor); doors (open and total, the motorised ones); water valves (open and total); equipments unavailable by category. The root zone also carries `sunrise`, `sunset` and `isDaylight` (see "Keeps the home's settings"); the other zones `null`. It is recomputed after every batch of measures, status change and edit.

Zones, equipments, modes and the home's settings are kept in `zones.json`, `equipments.json`, `modes.json` and `settings.json` beside `devices.json`, written
within 2 seconds of a change (one write for a burst of changes; at once on stop); on load, references to things that no longer exist are dropped or moved
under the root. A `zones.json` or `equipments.json` that cannot be read stops the host, like
`devices.json` and `auth.json`. A damaged `modes.json`, `settings.json` or `recipes.json` (cut short, not text, or not
what this version reads) does not: the file is kept as `<name>.bad` (one per name, a later one replaces it), removed, the
list starts empty, an error is logged (`storage: <name> cannot be read (...): set aside as ...`) and
`GET /api/v1/system/resources` names it until a new file of that name is written; a factory reset removes the copies. A
file the storage cannot read at all, or a copy that cannot be made, still stops the start. So does a damaged one while
an update is on probation: the update is rolled back, and the former version finds the home whole.

### Keeps the home's settings

The home's name, location, time zone and sun offsets, through Sowel's settings routes, and the sun
times computed from them, as Sowel's sunlight manager does.

- **Settings** (`GET /api/v1/settings`, `PUT /api/v1/settings`): Sowel's flat map of strings, nine
  keys: `home.name` (64 characters at most), `home.latitude` (−90 to 90) and `home.longitude`
  (−180 to 180), written `48.8566` (digits, an optional `-` and decimals; no exponent, `+` or
  `inf`), `home.timezone` (a key Sowel names among its global ones; a name of `GET
  /api/v1/settings/timezones`, Solite's own list, `UTC` when unset),
  `home.sunriseOffset` and `home.sunsetOffset` (whole minutes, −180 to 180; 30 and 45 when unset),
  and Solite's own `update.manifestUrl` (a URL the box may fetch from, 512 characters at most; the
  GitHub address of the latest release's manifest when unset or `""`) and `update.autoCheck`
  (`"true"` or `"false"`; on unless `"false"`, D133), see "Updates itself from a signed file", and Solite's
  own `recipes.catalogue` (the address of the script recipes' catalogue, the same rule and 512
  characters at most; `""` or unset reads as the default), see "Runs script recipes".
  A PUT changes the keys it gives and keeps the others; `""` is kept and reads as unset (as Sowel); it is checked whole
  first: 400 `Invalid body`, `Unknown setting: <key>` or `Invalid value for <key>`, nothing
  changed; else `{"success":true}` and Sowel's `settings.changed` event with the keys. The settings
  are kept in `settings.json`, written within 2 seconds of a change, and not written when a PUT
  changes nothing; an entry of the file that breaks its rule (a time zone the list no longer has)
  is dropped at load, with a warning.
- **The home's time zone** (`GET /api/v1/system/timezone`, Sowel's): `{"tz","source",
  "offsetHours"}`; with `home.timezone` set, `source` is `env` and `offsetHours` the offset now
  (`1` in a Paris winter, `2` in summer, `5.5` in Kolkata); unset, `{"tz":"UTC","source":
  "fallback","offsetHours":0}`, a location set or not.
- **Time zones**: a fixed list of 59 names (`UTC`, Europe, the French overseas departments and
  territories, the Americas, Africa, Asia, Oceania), each with today's daylight-saving rule.
- **Sun times**: on the root zone of the zone aggregation, `sunrise` and `sunset` in local
  `HH:MM` (suncalc's times, as Sowel), and `isDaylight`, true from sunrise + the sunrise offset to
  sunset − the sunset offset. Where the sun neither rises nor sets that day (polar day or night),
  `"--:--"` and `isDaylight` from the sun's height. `null` without a location, or while the clock
  is not set (before 2020). Computed at most once a minute and at once after a setting changes;
  when they change, Sowel's `sunlight.changed` event, and the root zone's `zone.data.changed`; a
  change of day or night shows within about 2 minutes without any measure.
### Backs up and restores the whole box

One file, the **backup** (`.slb`, "Solite backup"), holds everything needed to rebuild a box: the
home (devices, rooms, equipments, recipe instances, settings), the installed script recipes, the
energy counters, the Zigbee network (PAN, channel, keys), the Wi-Fi settings, the accounts and the
network link setting. A box replaced or a lost `storage` partition no longer means pairing
every device again and building the home again. Sowel's routes (`GET` and `POST /api/v1/backup`, D89), with Solite's file (a
password-protected archive, not Sowel's ZIP of its database, decision D56); Sowel's `/backup/local`
and `/backup/restore-local` answer 404, and so does the old `/api/v1/system/backup`; behind the
token:

- **Export**: `GET /api/v1/backup` with the password in the header `X-Backup-Password`
  (percent-encoded UTF-8, so any character fits; never in the address). 200
  `application/octet-stream`, `Content-Disposition: attachment; filename="solite-backup.slb"`, sent
  in chunks (the size is not known ahead). The password is 8 to 128 characters: missing, 400
  `Backup password required`; too short or too long, 400 `Backup password must be 8 to 128
  characters`. Another export or restore running: 409 `Backup already in progress`. These
  refusals are whole JSON answers, before the file starts.
- **Restore**: `POST /api/v1/backup` with the file as the body (`application/octet-stream`,
  415 otherwise; on the box a missing `Content-Length` is 411) and the password in the same
  header. `?wifi=true` also restores the Wi-Fi settings and the network link setting (`link.json`);
  without it, the box keeps its own. `?accounts=true` also restores the accounts; without it, the
  box keeps its own. Any other value is ignored.
  Before the body is read, in this order: the token, the content type, the confirmation at the box
  (as the factory reset: 403 `{"error": <hint>, "confirmRequired": true}`), then 409 `Pairing in
  progress` when the pairing window is open and 409 `Backup already in progress`; then a declared
  length over 2 MiB is 413 `Backup too large` and a missing password 400 `Backup password
  required`. Another method: 405. While a restore waits for the restart (below) both routes answer
  409 `A restore waits for the restart`. During a recipe job (an install, update or uninstall of a
  script recipe) both routes answer 409 `Backup already in progress`. The archive holds the
  installed script recipe files, so a restore on an empty box brings the recipes back and the
  restored instances start; a restore never removes a recipe: a script of the box that the archive
  lacks is kept, and an archive without scripts (made by an older release) changes none. A script
  signed with another key is restored and then refused at its load as any such file (`recipes:
  script <id>: ...` logged, its instances stopped).
- **What it holds**: `devices.json`, `zones.json`, `equipments.json`, `modes.json`,
  `mode-impacts.json`, `dashboard-widgets.json`, `recipes.json` and `settings.json` (stored plain, the file's chunks authenticated); the
  installed script recipes, one entry `scripts/<id>.srs` per file (plain: the files are signed; at
  most 8, an id of `a-z`, `0-9` and `-`, 1 to 32 characters, each at most the signed file's bound,
  32,896 bytes: see "Runs script recipes"); `energy.json` (plain, at most 8,128 bytes: on the box read from its
  slots, `energy.slots`, and written back to them); the link setting `link.json` (plain, at most
  256 bytes, `{"link": "auto" | "wifi" | "ethernet"}`: the box's `/data/network.json`; the Mac host has none, its
  `network.json` is the Zigbee network); and the four secrets, **encrypted**: the Zigbee
  network file, `wifi.json` (the box only) and the accounts, `auth.json` and `users.json` (at most 4 KiB each). Its `devices.json` is a whole home,
  readings included, as the export streams them from RAM. An entry the file does not have is
  absent, and a restore treats an absent one as follows. A restore always brings the recipes
  and `energy.json` back when the archive holds them (an archive without `energy.json` leaves the box's file: the load keeps the box's counters of
  the equipments the restored home still has, with the same ids, and drops the others; see
  "Counts energy"). The accounts come only with `?accounts=true`: `auth.json` must hold an account (else 400 `Backup
  holds no account to restore`, nothing staged: a box never returns to its first setup through a
  restore), and `users.json` is optional (a box with one account has none): an archive without it
  removes the box's own `users.json`, the archive's accounts replacing the box's; the answer says `"accounts": true|false`. The restored admin password is the backup's, and the sessions
  (in RAM) end with the restart, so the user logs in again. `link.json` comes only with
  `?wifi=true` (the box's hardware link travels with its Wi-Fi); a `link.json` over 256 bytes or with a value
  other than `auto`, `wifi` or `ethernet` is never a reason to fail: the export leaves it out (logged) and a restore
  ignores it (logged), with or without `?wifi=true`. The link with Sowel (`sowel.json`) is never in it: it follows its own rule at the
  load (kept when its account still exists, dropped and logged otherwise). Never in it: `history.ring` (a restore leaves the box's, so a home restored onto its own box keeps its curves; spec 116), `device-values.json` (a
  restore empties the readings of the home it replaces (their slots on the box, spec 089, and the
  file an older release may have left), so those readings are never applied over the restored
  home; a restore applied by an older release leaves it, harmless: the newer reading
  wins) and `recipe-state.json`. A home file the box has never written is absent from the file, and a restore of an archive
  without one removes the box's own (an archive from a release before the modes restores with no mode,
  one from before spec 071 with no impact, one from before spec 075 with an empty dashboard); only
  these eight home files are removed that way, never a recipe, the energy counters, the link setting or an
  account. A release before spec 062 refuses an archive that holds `modes.json`, one before spec 071 an
  archive that holds `mode-impacts.json`, one before spec 075 an archive that holds
  `dashboard-widgets.json`, and one before spec 108 an archive that holds `energy.json`,
  `auth.json`, `users.json`, `link.json` or a script (`unknown file`):
  restore it on a release that knows the file.
- **The format**: the magic `SOLITEBK`, the format number (1), the key derivation's iterations
  (100,000 at export; a restore accepts 10,000 to 400,000), a random salt and nonce, a key check;
  then each file as chunks of at most 4096 bytes; then a manifest (JSON: the version, Solite's
  version, each file's name, size and SHA-256) and a 32-byte HMAC-SHA256 over every byte before
  it. The key is PBKDF2-HMAC-SHA256 of the password (ten times the account's iterations, because
  the file leaves the box and can be attacked offline: estimated at 11 to 14 seconds on the box,
  ten times the login, and logged `backup: key derived in <n> ms`, once per export or restore,
  a second on the Mac); the secrets are encrypted with ChaCha20 and the whole
  file authenticated (decision D56). The password is used as the UTF-8 bytes received, with no
  Unicode normalisation. A file made by a newer format is refused.
- **What a restore reads first**: before anything is replaced, the staged `devices.json`, `zones.json`,
  `equipments.json`, `modes.json`, `recipes.json` and `settings.json` are read as a start reads them,
  one element at a time. One this version cannot read (an equipment type it does not know): 400 `This
  version of Solite cannot read <name> of the backup: it is damaged, or made by a newer Solite (update, then restore)`, the box unchanged.
- **On the box, off the workers**: an export or a restore runs on a `backup` thread started for
  the job, its stack (10 KB for an export, 16 KB for a restore) in internal RAM, while the API worker that took the request waits: a
  flash access, a read too, is refused by ESP-IDF from a stack in PSRAM (the chip stops and
  restarts). The box's files reach the core only behind a guard that turns a call from a PSRAM
  stack into an error (the export's stream ends without its end, the restore answers 500), never
  a flash access. When the thread cannot start, the answer is 503 `Busy, try again`. The thread
  logs `backup: thread stack <n> of <size> bytes never used` at its end (D59).
- **Streamed, never held whole**: both ways use one 4 KB buffer on the Mac host; the box's export holds two (the archive reader's and the HTTP server's send buffer), so a 1 MB file peaks under 32 KB
  of heap (measured by a test). An export is read from the files as last saved (at most 2 seconds
  behind the home in memory) and makes the Saver write nothing while it runs; if the Saver is
  writing a file when the export starts, it waits up to 5 seconds, else 503 `Busy saving, try
  again`; an export ends after 120 seconds whatever the client. A failure mid-stream ends the
  answer without its end: the client keeps a truncated file, which a restore refuses. During the
  key derivation the box pauses 10 ms every 5,000 iterations, so its watchdog keeps being fed.
- **A restore is checked whole before it changes anything**: the file is read once and written as
  staged copies (`<name>.restore`, readable by their owner only) beside the live files, checking
  as it goes. Refused, with nothing changed: a wrong password (400 `Wrong backup password`, before
  any file is staged), a file that is not a backup (400 `Invalid backup: not a Solite backup`), a
  newer format (400 `Backup made by a newer version of Solite`), a body that ends early (400
  `Invalid backup: truncated`), a changed byte anywhere or bytes after the end (400 `Invalid
  backup: <reason>`), an unknown or repeated file name (a script name that breaks the id rule, or a ninth script, included), a secret stored plain or a plain file stored encrypted, a file over its bound (1 MiB for a
  home file, 8,128 bytes for `energy.json`, 4 KiB for an account file, the signed file's bound for a
  script), a restore whose scripts and the box's other scripts would pass 8 (400 `Too many script recipes (at most 8)`), accounts asked for with an archive that has no account in `auth.json`,
  more than 22 files, a chunk over 4096 bytes, iterations out of range, a body over 2 MiB (413
  `Backup too large`). The staged copies are then removed. The refusal is answered first, then the box reads and drops
  what is left of the declared body (about 10 s at most, plus one receive wait of 5 s) before it
  closes the connection: the client gets the refusal's answer, not a reset (not on the 413, where
  the client is not made to send the file). A refused file may have written up to
  its size in staged copies to the flash before its check fails.
- **Applied at the next start**: once everything holds, the staged copies are synced and a marker
  file, `restore.pending`, names what to do for each file (`promote <name>` or `remove <name>`).
  The answer is 200 `{"success":true,"message":"Backup restored: Solite restarts, log in again
  after it","files":<n>,"wifi":<bool>,"accounts":<bool>}`; the box restarts right after (the update's restart:
  the Saver flushes, then a software reset). The Mac host answers `Backup restored: restart the
  host to load it`, prints `backup: restored <n> files; restart the host to load them` and applies
  the files at its next start. At every start, before anything reads the data folder
  (`backup::apply_pending`), the staged copies are renamed over the live files (the energy counters, on the box, are written to their slots), then the marker
  is removed, logged `backup: <n> files restored` (`<n>`, like `files` in the answer, counts the
  files restored, not the home files removed); a power cut at any point is finished at the
  next start. A staged copy without a marker (a refused or interrupted restore) is removed; a
  marker that does not parse or names a file outside the list is discarded whole, with a warning.
  The home is the backup's, not a mix: a home file the backup does not hold is removed, with its
  leftover temporary copies; an absent network or Wi-Fi file leaves the box's own. `?wifi=true` on
  the Mac host (no Wi-Fi file there) is ignored: `"wifi": false`. Restoring the same file twice
  gives the same result.
- **The Zigbee network after a restore** (best effort, decision D57): the radio forms the
  network of the backup, with its keys, and leaves the one it runs; see "Pairs a device". Before a
  restored network file replaces one of another network, the live one is kept as
  `zigbee-<PAN id>.json`, so no network's keys are lost. What the radio itself holds is not in
  the file (its own address, its frame counter, its list of child devices): some devices may
  need pairing again.
- **Never restore a backup onto a second box while the first one still runs**: two coordinators
  with the same PAN and keys would answer the same devices (the same warning as the Mac host and
  the box sharing one radio network). Switch the first one off, or factory-reset it, first.

### Checks the Sowel contract

Solite is a subset of Sowel: its names and values are Sowel's (`types.ts` wins), or a deviation
kept by a decision. `sh scripts/validate.sh` runs the check (step `Sowel contract`,
`crates/core/tests/sowel_contract.rs`); it compares Solite's code with
`contract/sowel-snapshot.json` (Sowel's unions, interface fields, recipe slot types, events,
`home.*` settings keys, routes and the category table of `src/shared/category-table.ts`, with the
Sowel commit) and, when Sowel's repository is present (`SOWEL_REPO`, else `../sowel`), with that
repository too: a snapshot that differs is a warning, Solite not fitting Sowel's repository is a
failure. The `Sowel contract` workflow (apart from the CI's nightly run) runs the check every night, and by hand, against Sowel's `main`
with `SOWEL_STRICT=1`: a snapshot that differs is then a failure that names each difference and how
to refresh; it never runs on a pull request or a push. It fails on: an equipment type or field of
Sowel's missing in Solite and not listed under **Left out** of `docs/sowel-subset.md`, or a type
Sowel does not have; a data or order category of the catalogue whose type, unit, meaning of `true`
or way of counting is not Sowel's (a unit kept apart is listed under **Meaning deviations**); a data
or order category, data type, status, power source, family, event, settings key, route or JSON
field of a device, zone, aggregation, equipment, binding or recipe that Sowel does not have and
that `docs/sowel-subset.md` does not list as a deviation or a former name; a deviation row that is stale or whose
decision does not exist; a table of `docs/sowel-subset.md` that differs from the code. The
interfaces checked include `ComputedDataEntry` (the energy counters' `computedData`, spec 096). Its last
line: `sowel contract: OK (...)`, naming what it was checked against.

### Runs the motion-light recipe

`motion-light` is a **script recipe** (next section), the port of Sowel's `sowel-recipe-motion-light`
1.1.4 (`recipes/scripts/motion-light.js`): Sowel's id, settings, messages and behaviour, version
`1.1.4`, through Sowel's routes. No recipe is built in: the box runs it once it is installed from
the catalogue or from a file, and the host (Mac) when given `--recipe-script
recipes/scripts/motion-light.js`. With nothing installed `GET /api/v1/recipes` lists `[]` and an
instance of `motion-light` is refused 404 `Recipe not found: motion-light`. Five behaviours are
Solite's engine's own, the adaptations of decision D81: a deleted equipment leaves the settings by
the generic settle; a button that loses its `action` data binding disables the instance; the legacy
`light` setting is not read; a refused order's reason is logged; the echo windows are counted on
the wall clock.

- **What it does**: when motion is seen in its zone, it switches its lights on (`light_onoff`
  equipments of that zone); after the timeout (`10m` by default) with no motion, it switches them
  off. With a lux threshold, it does not switch on above it, and switches off above it plus 10 %.
  A light switched off by hand while motion lasts, or on by hand above the threshold, puts it in
  override until the zone has been still for the timeout; a light switched on by hand with no
  motion goes off after the timeout. The safety auto-off forces the lights off after its duration
  without fresh motion (each report of motion by a sensor of the zone postpones it), also for a light
  switched on by hand during motion; once it has fired, motion does not switch the lights on again
  until the zone has been still, a sensor that was still sees somebody, or a button is pressed, so a sensor
  stuck on motion leaves them off. The recipe's own orders are not taken for somebody at the switch:
  a light it has just ordered on counts as on until it reports it, for 5 s at most, and an off
  reported after that is a manual one; an off is not read as a manual one for 2 s after the
  recipe's own. In override, "Motion detected but override mode active — ignoring" is logged once.
  A button press switches the lights off (override) or on. "Inactive during
  day" keeps the lights off, on motion and at the start, while the root zone's `isDaylight` is
  true (sunrise + offset to sunset − offset, from the home's settings); with no location, or the
  clock not set, it is `null`, read as night. At every start it sets the lights to what the zone calls for (off with no
  motion).
- **Routes**: `GET /api/v1/recipes`, `GET /api/v1/recipes/:id`; `GET`/`POST
  /api/v1/recipe-instances`, `PUT`/`DELETE /api/v1/recipe-instances/:id`, `POST .../enable`,
  `.../disable`, `.../actions`, `GET .../log?limit=`; texts and statuses as Sowel's (`Invalid
  params: <reason>`, `Recipe not found: <id>`, `Instance not found`, `Instance not running`,
  `Invalid body`).
- **Its log**: the last 20 lines of each instance, newest first, each message at most 200 bytes (`?limit=` over 20 gives the 20 kept);
  its state (`overrideMode`, `timerExpiresAt`, `failsafeExpiresAt`) is shown with the instance.
- **What survives a restart**: the instances, in `recipes.json` beside the other files, written
  within 2 seconds of a change; each enabled one is started again (one that no longer validates logs `Failed to restore:
  <reason>` and stays stopped). An instance whose recipe is not installed stays stopped with
  `Failed to restore: Recipe not found: motion-light`, keeps its settings, and starts as soon as
  the recipe is installed (or at the next start); an instance with only the legacy `light` setting
  stays stopped with `Failed to restore: At least one light is required`. A damaged
  `recipes.json` is set aside and the home starts without it (see "Works out of the box with these
  devices"); an entry beyond 16, or with an id already seen, is dropped.
- **Without a clock** (no Internet): times of day wait for it. An instance with a time of day (a
  time setting, or a time of day timer) that starts then logs, once, the warning `The clock is not
  set: times of day wait for it`, and `The clock is set: times of day are followed again` when it
  comes.
- **Its state and log across a restart** (spec 066, D93): each instance's state (a JSON object, at
  most 512 bytes) and its last 20 log lines are kept as `recipe-state.json` (on the box in the
  slots of `state.slots`, spec 089; an older release never reads it), an array of `{id, state, log}` with the log entries as the API
  serves them. It is written at most every 60 minutes (1 write an hour), only when a state or a log
  changed, and at once on a stop or a flush, never with the definitions. A change of what a start
  acts on, `status` turning to or from `running` or `expiresAt` set, moved or removed, is written
  about 2 seconds later instead, at most 48 such early writes in 24 hours (past them it waits for
  the hour). At the next start the
  log is back (its ids go on) and the script finds its state in `api.state` when its `start` runs
  (it rewrites its keys as it likes; Sowel does the same, and neither persists timers: a script
  that wants to resume reads its own expiry key). The state is given once, at the first start
  after the restart; a stop and start later begins empty, but for a state whose `status` is
  `running` at a change of the settings, an update of the script or its failure: it is given to the
  next start (the API still shows `{}` while it is stopped). A **disable** (by a person, a mode, or
  the engine when the settings no longer hold) keeps no state: the instance is out of the game, it
  sends nothing then, and enabling it later begins empty, whatever was running. A file that is missing, cannot be read, is over 128 KB or is not an array
  is no state, an entry that is not whole or names no instance is dropped, and a state over its
  bound is dropped: the start never stops for it. The file is not in the `/backup` archive.
- **Validation texts**: a refused setting answers Sowel's 1.1.4 text, the script's own `validate`
  running before the host's check of the slots: `Zone parameter is required`, `At least one light
  is required`, `At most 16 lights`, `Light equipment not found: <id>`, `Light "<name>" has no
  "state" order binding`, `Invalid duration format: <v>. Use e.g. "10m", "30s", "1h"`, `luxThreshold
  must be a non-negative number`, `At most 16 buttons`, `Button equipment not found: <id>`, `Button
  "<name>" has no "action" data binding`, and, in Sowel's order, `Zone not found: <id>`, `Light "<name>"
  is type "<type>" but this recipe requires light_onoff` and `Light "<name>" does not belong to
  the selected zone`. A script's `validate` sees, for what the params name, `home.equipment(id)`
  (`name`, `type`, `zoneId`, the aliases of its `orders` and `data`) and `home.zone(id)` (`null`
  for a zone that does not exist); the host's texts come only for what the script lets through.
- **When what it uses changes** (decisions D38 and D81; Sowel keeps the stale ids): right after an
  equipment is created, changed or deleted, a data binding added or removed, an order binding
  removed, a device removed, or a zone updated through its route or deleted, the instances settle. A deleted equipment leaves the settings of every instance that names it (its
  id taken out of the lights and the buttons), with the
  warning `Equipment removed from settings: <name>` in its log (the name kept to 64 bytes), and the change is written. The request is answered at once and the instances are settled a few milliseconds later by the `script` thread (spec 099), so a `GET /recipe-instances` right after it can show the settings before their settle; past 8 changes waiting, a new one becomes a check of every instance that disables an instance whose settings became invalid, rather than pruning the deleted equipment from its settings (the log says `recipes: settles over 8, merged`). Every
  enabled instance is then checked as a creation is: one that no longer validates is stopped,
  disabled and written, with the error `Disabled: <reason>` (`At least one light is required`, a
  light no longer in the zone or without its `state` order binding...) and the events
  `recipe.instance.stopped` (when it ran) and `recipe.instance.error`; it sends no order after
  that. A running one whose lights lost an id and still validates starts again with them (its
  start line, its state reset). A button that no longer has an `action` data binding (its
  device removed, its binding deleted) disables the instance, `Disabled: Button "<name>" has no
  "action" data binding`; a button that no longer exists leaves the settings like any equipment.
  `POST` and `PUT /recipe-instances` refuse a button without an `action` binding. A running
  instance that is not restarted resolves its motion sources again at each settle (the enabled
  equipments of its zone and the zones below it), keeping its timers and state: a sensor deleted,
  unbound, disabled or moved out stops resetting the safety auto-off, one added or moved in
  starts to. An instance whose zone is deleted is deleted with its log
  (`recipe.instance.removed`). A renamed equipment, or a change nothing uses, leaves the instances
  untouched; a disabled instance is only pruned. `POST .../enable` on an instance whose settings
  no longer validate answers 400 `Invalid params: <reason>` and leaves it disabled.
- **From the interface**: the instances are made, changed, enabled, disabled and deleted, and
  their log read, from a room's page (see "Shows the home in the browser").
- **Bounds**: 4 instances of `motion-light`, all zones together (D85; the 16 instances of all
  recipes together stay the bound of the engine), 16 lights and 16 buttons each, settings of at most 2 KB and nested at
  most 8 levels deep (deeper: `Invalid params: params nested too deeply` at 9 to 15 levels, with the `{"params": ...}` envelope the body is then 10 to 16 deep; a body over 16 levels is refused first, `JSON nested too deeply`), 128 events waiting for
  the recipes.

### Runs the switch-light recipe

`switch-light` is a script recipe, the port of Sowel's `sowel-recipe-switch-light` 1.0.0
(`recipes/scripts/switch-light.js`): Sowel's id, name, icon, settings, French texts, validation
texts and behaviour, version `1.0.0`, from the catalogue (or a signed file), or on the Mac through
`--recipe-script recipes/scripts/switch-light.js`.

- **Settings**: `zone`, `lights` (`light_onoff`, `light_dimmable` or `light_color` equipments of
  the zone, each with a `state` order binding), `buttons` (button equipments with an `action` data
  binding), and the optional `maxOnDuration`.
- **What it does**: each press of one of its buttons (an `action` event, spec 049: a remote's
  `toggle`, `on`, `off`...) switches its lights off when any is on, on when none is; each press is
  one toggle, two presses in a row toggle twice. A button that is not in its settings is ignored.
  With `maxOnDuration`, the lights it switched on, or that came on, are forced off after that
  duration (warning `Failsafe: lights forced off after <duration> max on duration`); a light
  switched off by any means with none left on cancels the countdown. The countdown is shown as the
  instance's `failsafeExpiresAt` state. Nothing is sent when the instance starts.
- **Validation texts** (Sowel's, in its order): `Zone parameter is required`, `Zone not found:
  <id>`, `At least one light is required`, `Light equipment not found: <id>`, `Light "<name>" does
  not belong to the selected zone`, `Light "<name>" has no "state" order binding`, `At least one
  button is required`, `Button equipment not found: <id>`, `Button "<name>" has no "action" data
  binding`, `Invalid duration format: <v>. Use e.g. "10m", "30s", "1h"`; a light of another type
  is refused by the slot's constraint.
- **Bounds**: those of any script recipe (4 instances, 32 KB of source, 224 KB of memory); 4
  instances of a script of 32 KB use about 242 KB on the Mac.

### Runs the motion-light-dimmable recipe

`motion-light-dimmable` is a script recipe, the port of Sowel's `sowel-recipe-motion-light-dimmable`
1.0.5 (`recipes/scripts/motion-light-dimmable.js`): Sowel's id, name, icon, settings (a slot may
carry Sowel's `group`, served in the info, with the English and French `groups`), French texts, validation
texts and behaviour, version `1.0.5`, from the catalogue (or a signed file), or on the Mac through
`--recipe-script recipes/scripts/motion-light-dimmable.js`. It is `motion-light`'s behaviour for
dimmable lights (`light_dimmable` or `light_color`), with a brightness.

- **Settings**: those of `motion-light` (`zone`, `lights`, `timeout`, `luxThreshold`,
  `maxOnDuration`, `buttons`, `disableWhenDaylight`), and `brightness` (1 to 254, the level when
  no slot matches) and three time slots `slotNStart`, `slotNEnd` (`HH:MM`) and `slotNBrightness`
  (all three or none).
- **What it does**: motion in its zone switches its lights on, then sets their brightness to that
  of the first slot that holds the time (a slot can pass midnight; `end` is excluded), else to
  `brightness`; with no `brightness` nothing but the switch-on is sent. The time is the home's
  (`now().localTime`, its time zone: the one adaptation of Sowel's behaviour, which reads the
  server's clock). The brightness is chosen when the lights are switched on, not while they stay
  on. The off timer, the lux threshold, the safety auto-off, the daylight rule, the buttons and
  the override are `motion-light`'s (the echo window of an off is 5 s too); a brightness reported
  with the lights on, other than the one sent and more than 5 s after the recipe's own switch-on
  or switch-off, puts the instance in override. While
  the clock is not set (the box before its first sync) `now().localTime` is `null` and no slot
  holds the time: the plain `brightness` is used.
- **Validation texts** (Sowel's, in its order): those of `motion-light` for the zone, the lights
  (`... requires light_dimmable or light_color`), the duration, `luxThreshold` and the buttons,
  then `brightness must be between 1 and 254`, `Slot <n>: start, end, and brightness must all be
  provided or all omitted`, `slot<n>Start must be in HH:MM format`, `slot<n>End must be in HH:MM
  format`, `slot<n>Brightness must be between 1 and 254`.
- **Bounds**: those of any script recipe; 4 instances use about 148 KB on the Mac.

### Runs the schedule-on-off recipe

`schedule-on-off` is a script recipe, the port of Sowel's `sowel-recipe-schedule-on-off` 2.0.3
(`recipes/scripts/schedule-on-off.js`): Sowel's id, name, icon `CalendarClock`, settings (with their
`group`s `slot1` to `slot3` and `hiddenWhen`), French texts, validation texts and behaviour, version
`2.0.4` (one past Sowel's: the missed end below is Solite's).

- **Settings**: `zone`, `equipments` (on/off equipments: `switch`, `light_onoff`, `light_dimmable`,
  `light_color`, `water_valve`, `pool_pump`, `water_heater`) and, for each of up to 3 windows N, a
  start and an end: `slotN_start_kind` / `slotN_end_kind` (`time`, `sunrise` or `sunset`), `slotN_*_time`
  (`HH:MM`, for a fixed time) and `slotN_*_offset` (minutes, -180 to 180, for the sun); window 1 is
  required, windows 2 and 3 take both ends or none.
- **What it does**: at the start of a window every equipment gets `state` `ON`, at its end `OFF`
  (a window may pass midnight); the instance's state holds `status` (`idle` or `running`),
  `currentSlot`, `nextStart` and `nextEnd`. Times are the home's (its time zone). A sun boundary uses
  the day's sunrise or sunset plus its offset, read again when it fires and at midnight; where the
  sun gives no time that day it is skipped, with a warning logged once. Equipments are named by the
  first 8 characters of their id in the log (a script does not read names).
- **A missed end**: an instance that starts with `status` `running` (the box was off, or the
  settings changed, when the window ended) and with no window in progress switches `OFF` once the
  equipments the window switched on (kept in the state as `switched`, their short ids; a state
  without it, or more than 32 equipments, means all the listed ones) that are still listed, and
  logs `Fin de créneau manquée : arrêt (<ids>)`; inside a window nothing is sent. Without a clock
  the kept state stays as it is and the question is asked when the clock comes. An equipment taken
  out of the settings meanwhile gets nothing, one added meanwhile neither. A disabled instance is
  not concerned, nor one whose recipe is installed again or failed beyond its three restarts by
  itself: its equipments stay as they are. The `OFF` is given once: a device that does not
  answer then stays as it is, and the log says `Order not confirmed`.
- **Validation texts** (Sowel's, in its order): `Zone is required`, `At least one equipment is
  required`, `Slot 1 start and end are required (a fixed time, or sunrise/sunset)`, `Slot <n> start
  and end must both be set`.

### Runs the state-trigger-light recipe

`state-trigger-light` is a script recipe, the port of Sowel's `sowel-recipe-state-trigger-light`
0.2.3 (`recipes/scripts/state-trigger-light.js`): Sowel's id, name, icon `Bell`, settings, French
texts, validation texts and behaviour, version `0.2.3`.

- **Settings**: `zone`, `trigger` (an equipment of any zone, with a `state` data), `stateValue` (a
  text), `lights` (`light_onoff`, in the zone or its sub-zones), `duration` (default `5m`) and
  `nightOnly` (default true).
- **What it does**: when the trigger's `state` turns to exactly `stateValue` (after any other value:
  a re-report of the target does not fire), and it is night (no daylight, or the sun unknown) unless
  `nightOnly` is off, and no light is already on, the lights are switched on for `duration`, then
  off; a light switched off by hand (after the 2 s echo window) cancels the timer; the end time is
  kept in the state as `expiresAt` and an instance started again resumes it. When that end is already
  past, only a light whose reading is on is switched off: a crash within about ten minutes of the
  trigger leaves the reading of before it, and the light then stays on.
- **Validation texts** (Sowel's, in its order): `Zone is required`, `Zone not found`, `Trigger
  equipment is required`, `Trigger equipment not found`, `Trigger "<name>" has no "state" data
  binding`, `Target state value is required`, `At least one light is required`, `Light <id> not
  found`, `"<name>" is not a light_onoff equipment`, `Trigger equipment cannot also be a light
  controlled by this recipe`, the duration texts and `Duration must be > 0`.

### Runs the presence-thermostat recipe

`presence-thermostat` is a script recipe, the port of Sowel's `sowel-recipe-presence-thermostat`
1.2.0 (`recipes/scripts/presence-thermostat.js`): Sowel's id, name, icon `Thermometer`, settings
(with their `group`s `night`, `preheat` and `cocoon`), French and English texts, validation texts and
behaviour, version `1.2.0`. The `set_mode` action of Sowel's thermostat card does not exist (the
info has no `actions`; `POST .../actions` is ignored).

- **Settings**: `zone`, `thermostat` (a `thermostat` equipment of the zone with a `setpoint`
  order), `comfortTemp`, `ecoTemp`, `timeout` (default `30m`), and optionally a night window
  (`nightTemp`, `nightStart`, `nightEnd`, all three), a weekday preheat window (`preheatStart`,
  `preheatEnd`), a weekend one (`weekendPreheatStart`, `weekendPreheatEnd`) and the cocoon
  (`buttons`, `button` equipments with an `action` data, and `cocoonTemp`, both).
- **What it does**: the setpoint is `comfortTemp` while the zone has motion, `ecoTemp` after `timeout`
  with none; at the start it is set to what the zone calls for. A night window holds `nightTemp`
  whatever the presence and ends with comfort (preheat or motion) or eco. The weekday window (Monday
  to Friday) and the weekend window (Saturday, Sunday) hold comfort without motion, checked every
  minute; a button press holds `cocoonTemp` until the next press (it never times out). A setpoint
  changed by hand (neither the recipe's echo nor within 5 s of its order) suspends the recipe until
  the zone has been still for `timeout`, which ends with eco. The state holds `currentMode` (`eco`,
  `comfort`, `cocoon`, `night`), `overrideMode`, `cocoonMode` and `timerExpiresAt`. Hours and
  weekdays are the home's (`now().localTime`, `localWeekday`); while the clock is not set no night or
  preheat window is active.
- **Validation texts** (Sowel's, in its order): `Zone parameter is required`, `Zone not found:
  <id>`, `Thermostat parameter is required`, `Thermostat equipment not found: <id>`, `Thermostat
  "<name>" does not belong to the selected zone`, `Thermostat "<name>" has no "setpoint" order
  binding`, `comfortTemp is required` and `must be a number` (and `ecoTemp`), the duration text, the
  night, preheat and cocoon texts (`nightTemp requires nightStart and nightEnd`, `preheatStart and
  preheatEnd must both be provided or both omitted`, `cocoonTemp is required when buttons are
  configured`...), `Button equipment not found: <id>`, `Button "<name>" has no "action" data
  binding`.

### Runs the presence-heater recipe

`presence-heater` is a script recipe, the port of Sowel's `sowel-recipe-presence-heater` 1.0.1
(`recipes/scripts/presence-heater.js`): Sowel's id, name, icon `Heater`, settings (the night
settings in the `night` group), French and English texts, validation texts and behaviour, version
`1.0.1`. It is signed with the recipe key at a release, like the other catalogue scripts.

- **Settings**: `zone`, `heaters` (`heater` equipments, each with a `state` order), `timeout`
  (default `30m`), optionally a night window (`nightStart`, `nightEnd`, both or none) and
  `maxOnDuration`.
- **What it does**: fil pilote convention, relay off = comfort, relay on = eco. Motion in the zone
  sets the heaters to comfort (the relay off); `timeout` without motion sets them to eco (the relay
  on); at the start they are set to what the zone calls for. The night window (it may pass midnight,
  the home's time, checked every minute) forces eco whatever the motion and gives comfort back when
  it ends with motion present; while the clock is not set no night window is active.
  `maxOnDuration` forces eco after that long in comfort, motion or not. A relay changed by hand
  (neither the recipe's echo nor within 5 s of its order) suspends the recipe until the zone has
  been still for `timeout`, which ends with eco. The order sent is `state` with `"ON"` or `"OFF"`
  (the box's orders carry no list of accepted values). The state holds `currentMode` (`eco`,
  `comfort`), `overrideMode`, `timerExpiresAt` and `failsafeExpiresAt`.
- **Validation texts** (Sowel's, in its order): `Zone parameter is required`, `Zone not found:
  <id>`, `At least one heater is required`, `Heater equipment not found: <id>`, `Equipment "<name>"
  is not a heater`, `Heater "<name>" has no "state" order binding`, the duration text,
  `nightStart and nightEnd must both be provided or both omitted`, `nightStart must be in HH:MM
  format` (and `nightEnd`).

### Runs the state-watch recipe

`state-watch` is a script recipe, the port of Sowel's `sowel-recipe-state-watch` 3.1.0
(`recipes/scripts/state-watch.js`): Sowel's id, name, icon `Eye`, settings, French texts, validation
texts and behaviour, version `3.1.0`.

- **Settings**: `zone`, `equipment` (of the zone), `dataKey` (a data alias of the equipment, a
  `data-key` slot), `watchValue` (a text, compared with the value as text: `true`, `open`),
  optionally `delay` and a check window `checkStart` / `checkEnd` (both or none, it may pass
  midnight, the home's time).
- **What it does**: while the data equals `watchValue` and the time is inside the window (always,
  with none), an alarm is raised once the `delay` has passed (at once with none): the state holds
  `alarm`, `alarmSince`, `watchStartedAt` (during the delay) and `summary`, a French line
  (`<key> : <value>`, with `après 10 min` and `de 21:00 à 06:00`, `... en alarme` while the
  alarm lasts; `Erreur A01` for a value `error_A01`). A value that leaves, or a window that closes,
  clears it. The window's edges re-evaluate. While the clock is not set the window counts as
  closed. The summary does not use the data's category (a script cannot read it): Sowel's labels
  by category (`Sur batterie`, `Ouvert`...) are not used.
- **Validation texts** (Sowel's, in its order): `Zone parameter is required`, `Zone not found:
  <id>`, `Equipment parameter is required`, `Equipment not found: <id>`, `Equipment "<name>" does
  not belong to the selected zone`, `Data key parameter is required`, `Equipment "<name>" has no
  data binding with alias "<key>"`, `Watch value parameter is required`, the duration text, `The
  check window needs both a start and an end time`, `Invalid start time: <v>. Use HH:MM (e.g.,
  "21:00")`, `Invalid end time: ...`.

### Runs script recipes

A recipe can also be a **script**: one JavaScript text in Sowel's script-recipe format (Sowel's
`roadmap/ai-script-recipes/spec.md`), run by QuickJS, a small JavaScript engine built into the host
and the box. To the API it is a recipe: it is listed by `GET /recipes` (in load
order), its instances are made, changed, enabled, disabled and deleted through the
same routes and from a room's page, with the same log, state and events.

- **Its form**: `recipe({ api: 1, id, name, description, slots, icon?, i18n?, version?, validate?,
  start })`, called once. `api` must be 1; `id` is 1 to 64 lower-case letters, digits and `-` (1 to 32 for an installed
  script), not one already loaded, and never `store` or `install` (`Script recipe invalid: id <id>
  is reserved`, kept from the days the store routes sat under `/recipes`). An
  installed script must declare `version` as `x.y.z` (three numbers of 0 to 65535: `Script recipe
  invalid: version must be x.y.z`); the version of a script given by `--recipe-script` stays free. The slots are Sowel's (`zone`, `equipment`, `number`, `duration`, `time`,
  `boolean`, `select`, `text` and `data-key`: a text of at most 64 bytes, `Invalid params: <slot> must be a text` or
  `<slot>: at most 64 bytes`; a `data-key` names a data of the equipment of the recipe's first single `equipment` slot, which the form offers and the script's `validate` checks), written as an object by slot id, each with Sowel's optional `group`
  and `hiddenWhen` (`{slot, equals}`, served in the info, used by the interface to hide a field); the slot `zone` is added first when missing.
  The settings are checked by the script's own `validate` first, if it has one, so that a refusal
  it makes carries its text (spec 046); then by the program from the slots (`Invalid params:
  <slot> is required`, `... must be a number between <min> and <max>`, `...: invalid duration`,
  `... must be one of ...`, `...: equipment not found`, `...: <name> is not a <type>`, `...: <name>
  is not in the zone`, `...: at most 16 equipments`). A `validate` that throws, or runs out of its
  200 ms, on settings of the wrong shape gives way to the program's check, whose text is the
  answer: a script never makes a setting pass that the slots refuse. A whole number in a slot's
  `min` or `max` is served without a decimal point (`0`, as Sowel's TypeScript recipes).
- **What a script may do**: `on(slot, alias, fn)` when a data of an equipment of a slot is updated;
  `onZone(alias, fn)` at each change of its zone's aggregate (`motion`, `luminosity`,
  `motionSensors`); `onMotionReport(fn)` at each report of a motion sensor of the zone (its
  value, its equipment's id, whether it said motion before or `null`), which Sowel's draft does not have; `get(slot, alias)`; `order(slot, alias, value, only)` (`only`, optional: a list of ids, the slot's among them that the order is for), to every enabled
  equipment of the slot, answering the ones refused (on a light, `state` and `brightness` cover every
  module: "A light on several modules is one light"); timers `after` (at least 100 ms), `every` (at
  least 1 s), `at("HH:MM")` in the home's time zone, `cancel`, at most 16; at most 32 handlers (`on`,
  `onZone` and `onMotionReport` together; the 33rd answers `Too many handlers (at most 32)`); the distinct aliases of `on` hold at most 512 bytes in all; `now()` (`time`, the home's time of day `localTime` as `HH:MM` in its time zone (UTC when it has none, `null` while the clock is not set) and its weekday `localWeekday` (0 = Sunday, as `Date.getDay()`, `null` then too), and the sun);
  `state.set/get/delete` (at most 512 bytes, served as the instance's `state`, kept in memory only: it goes when the instance stops, as Sowel's `stop()` clears it, and a script has no stop hook); `log`, `log.warn`,
  `log.error`, `console.log` (at most 20 lines per call). It names equipments only through its
  slots: a call with another name answers `Unknown slot`, and a script has no way to reach an
  equipment the user did not put in its settings. Instances of the same script recipe share its
  context and its handles, so they can reach each other: the isolation is between recipes (each has
  its own context, with its own globals, in the engine's one runtime) and from the equipments outside
  an instance's settings. An `equipment` or `zone`
  slot cannot have a default (`Script recipe invalid: slot <id>: a default is not allowed for type
  <type>`). A function of a script has no source text: `Function.prototype.toString` answers
  `[native code]` (a difference from Sowel). `mode`, `energy` and
  `history` answer `Not available in Solite`. Its top-level variables are shared by all its
  instances; what belongs to one instance lives inside `start`.
- **Where scripts come from**: on the Mac, `solite-host ... --serve --recipe-script <file.js>`, up to
  2 times, loads each script before the instances start and prints `recipes: script <id> <version>
  from <file> (<KB> KB of source, <KB> KB in its runtime)`; a file that is missing or refused
  (`Script recipe invalid: <reason>`), a third script, or the flag without `--serve` stop the host
  with exit status 2. On both, a script is **installed**: a signed file (below) kept in the data
  folder as `scripts/<id>.srs`, loaded at every start after any `--recipe-script` and before the
  instances start. No script is built into the box's radio image.
- **The signed file (`.srs`)**: a header of 128 bytes, then the script's UTF-8 source, the whole
  at most 32 KB of source and the header (32,896 bytes). Header: magic `SOLITERS`, format `1` (u32), the version (three
  u16), 2 reserved bytes at zero, the source's length (u32), its SHA-256, 8 reserved bytes at
  zero, and the Ed25519 signature (64 bytes) over the first 64. It is signed with the **recipe
  key**, not the firmware's, whose public half is built in (`SOLITE_RECIPE_PUBLIC_KEY`, from
  `release/recipe-key.pub`). Refused with 400, in this order: a length under 129 or over 32,896 bytes,
  the magic, the format (`format 2 is not supported`), the reserved bytes, the length field, the
  SHA-256, the signature (`verify_strict`), then the script's own checks; its `version` must equal
  the header's (`version differs from the signed one`). A build without a valid recipe key answers
  every install, update and refresh with 503 `Recipe installs are not configured` (an invalid key
  is logged `recipes: invalid recipe key, installs refused`). `solite-host --recipe-sign <file.js>
  --key <file> --out <file.srs>` signs (exit 2 for a script with no `x.y.z` version),
  `--recipe-verify <file.srs>` checks a file as the box does (exit 1 with the reason); the key
  pair is made with `--update-keygen`.
- **The catalogue**: `recipes.json`, unsigned (each file is signed and pinned by its SHA-256):
  `{"format": 1, "recipes": [{id, version, name, description, i18n?, icon?, size, sha256, url,
  minVersion?, repo?, category?, author?, tags?}]}`, at most 32 entries and 32 KB (`repo`: `owner/name`, at
  most 100 characters, unique, `solite-recipes/<id>` when absent; `category` and `author` at most
  64 characters, and a `category` outside Sowel's six (`lighting`, `climate`, `water`, `schedule`, `safety`, `energy`) is dropped; at most 8 tags of 32 characters), `size` at most 32,896 bytes; refused as a whole, the
  last good list kept, when over a bound, not JSON, of another format, an entry's `i18n` is not a JSON object, an entry's `repo` is malformed or repeated (`Invalid catalogue: <id>: repo`), or an entry's `url` breaks
  the update URL rule (https, or http on the home network). Its address is the setting
  `recipes.catalogue` (at most 512 characters, the same rule, 400 at the save; empty or unset
  means `https://github.com/mchacher/solite-recipes/releases/latest/download/recipes.json`). It is
  held in RAM only, read by a refresh, before an install when none is held and by the automatic check every hour (so held again after the first automatic check following a restart), as entries read once per catalogue read (each entry's `i18n` kept as its raw JSON text and served
  as it came, `groups` and `options` included; any other unknown field dropped), not parsed again at each request.
- **The install's steps in the log** (the box): each step of a recipe job logs `recipe install:
  <step> internal <free>/<lowest>`, the internal RAM free now and its lowest since boot (on the box; QEMU's figures are per-phase minima), in bytes; a step that fails logs its line too;
  the steps are `catalogue downloaded`, `catalogue read`, `download`, `check`, `load`, `store` (an
  install), `update load`, `update store` (an update), `removal unloaded`, `removal stored` (a
  removal). The engine's allocations of 512 bytes or less stay in internal RAM, larger ones are in
  PSRAM (`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL=512`, D86).
- **Routes** (Sowel's `/plugins` routes, administrator, D89; the old `/recipes/store`,
  `/recipes/install`, `/recipes/:id/update` and `/recipes/:id/uninstall` are gone, `GET
  /recipes/store` meets `GET /recipes/:id` and answers 404 `Recipe not found`):
  `GET /api/v1/plugins` answers what the box holds, never the network: Sowel's `PluginInfo` of
  each script recipe running (the `--recipe-script` ones too): `{"manifest": {id, name, version,
  description, icon?, repo, "type": "recipe", category (`other` when the catalogue gives none), author?}, "enabled": true, "installedAt"
  (ISO 8601, `null` when the clock was not set at the install or the box restarted since),
  "status": "connected", "deviceCount": 0, "offlineDeviceCount": 0, "latestVersion"? (the held
  catalogue holds a newer one), "source": "registry"}`; a file refused at start is not listed (its
  reason is in `GET /system/resources`). `GET /api/v1/plugins/store` answers Sowel's bare list of the
  catalogue's entries that are neither installed nor built in: the manifest fields with `compatible`,
  `compatReason` (`Requires Solite >= <x.y.z>` when `minVersion` is above the running version),
  `isOfficial` true, `tier` `official`, `i18n?` served whole and `tags?`; `[]` before any read. `POST
  /api/v1/plugins/store/refresh` reads the catalogue again and answers `{"count", "source":
  "remote"}` (at most once a minute: 429; 503 `The clock is not set yet: reading the recipe
  catalogue needs the date`; a failed read keeps the list and answers `source: "local"`, the
  reason in the log and in `catalogue.error` of `GET /system/resources`). `POST
  /api/v1/plugins/install` with `{"repo": "owner/name", "confirmed"?, "expectedSha256"?}` (the
  catalogue's entry of that repository; the last two are ignored: the signature is the check) or an
  `application/octet-stream` body (a signed file of at most 32,896 bytes: 32 KB of source and its header), 200
  `{"success": true}`; a body with no valid `repo` is 400 `Invalid 'repo' field (expected
  owner/repo)`, a repository the catalogue lacks 404 `Plugin not found`, an installed one 409
  `Recipe already installed`. `POST /api/v1/plugins/:id/update` (the body is optional and ignored;
  the catalogue's version must be newer: 409 `<id> <x.y.z> is not newer than <x.y.z>`; an upload of a signed file
  of an installed recipe updates it the same way; an upload's id is read from the `id: "..."` text of its `recipe({...})` call without loading it, 400 when there is none, and the load refuses a script that declares another) and `POST /api/v1/plugins/:id/uninstall` answer 200 `{"success": true}`.
  Install is refused, in order: the build's key (503), the one-job rule (409, below), the internal
  RAM (503), a `repo` the catalogue lacks (404 `Plugin not found`), the id of a `--recipe-script`
  (409 `<id> is built in`), a loaded id (409 `Recipe already installed`), eight script recipes
  loaded (409 `Too many script recipes (at most 8)`), a `minVersion` above the firmware (409 `<id>
  <x.y.z> needs Solite <minVersion> or later`), an unreachable catalogue or a failed download
  (502 with the reason; the download is resumed as an update's, at most three times), a size,
  SHA-256 or version that differs from the entry (400), the file's checks (400), the memory (409).
- **One job at a time**: an install, update or uninstall (a **recipe job**), a catalogue refresh
  and the automatic check (from its manifest to its catalogue) hold the release check's single session. A recipe job is refused with 409 while a recipe job
  (`Recipe install already in progress`), a refresh (`Recipe catalogue refresh already in
  progress`), an update check (`Update check already in progress`), a pull, an update received or
  installed (`Update already in progress`), an update installed and waiting (`An update is
  installed and waits for the restart`), a backup or a restore (`Backup already in progress`) or a
  restore waiting (`A restore waits for the restart`) is under way; a refresh while a recipe job, a
  refresh, a check or a pull. A check, a pull, an upload, a backup, a restore, a restart and a
  factory reset are refused while a recipe job runs (a restart and a check also during a refresh),
  each with its own text.
- **Install, update, uninstall**: an install loads the script, writes `scripts/<id>.srs` (one
  flash write) and starts the instances kept for that id (stopped by a restore or an
  image that carries no such script, with `Failed to restore: Recipe not found: <id>`); a write
  that fails unloads it again (500 `Could not save the recipe`). An update stops the instances,
  drops the old runtime, loads the new file and writes it over the old one, then starts the
  instances with their settings; a new version that does not load leaves the old one running (400
  with the reason); a write that fails gives the old one back (500); an old file that does not
  load again fails the recipe as a script that fails (500 with both reasons). An uninstall
  keeps the recipe's instances, as Sowel's (stopped, enabled or not as they were, `Recipe not
  found: <id>` in their log, still listed with their settings; an install of the same id starts
  the enabled ones again, as at start), drops the runtime and removes the file (a file that failed its checks too; 500 `Could not remove the recipe`), 404
  without a file, 409 `<id> is built in` for a `--recipe-script`.
- **At start** the files of `scripts/` are read in the order of their ids (a lone `<id>.srs.new`
  left by a power cut is promoted, a `.tmp` ignored) and go through the same checks; the enabled
  instances of the loaded recipes then start. A file refused (changed, format 2, a third file, a
  the id of a `--recipe-script`, not enough memory) is left in place, logged `recipes: script <id>: <reason>` and
  shown `refused` with its reason; an uninstall removes it, an install or an upload of that id
  replaces it. In the safe mode no file is loaded (`Safe mode: not loaded`); the uninstall goes
  through, install, update and refresh answer 503. The factory reset removes the installed
  recipes: the runtimes dropped, the files removed by the saver.
- **Admission by memory**: a recipe is admitted when the engine's runtime holds at most its limit
  less 160 KB (room for a script of 32 KB and its instances; 409 `Not enough room in the script
  engine for <id>: <n> KB held of <m> KB, <k> KB needed`) and the PSRAM free now, less those 160 KB,
  is at least 512 KB (409 `Not enough memory for <id>: <n> KB free, <m> KB needed`; checked at
  install, update and start; on an update the old context is dropped first, its memory counted as
  freed); before a recipe job or a refresh starts its thread, the
  largest block of internal RAM must hold 16 KB for the TLS session (503 `Not enough internal
  memory: largest free block <n> KB, <m> KB needed`); on the box the `recipe` thread (20 KB) is
  made once at start, so an install, an update or a refresh needs only those 16 KB and an uninstall,
  which opens no TLS session, needs none; where a thread is made for each job (the QEMU run), the
  thread's 20 KB count too (36 KB, 20 KB for an uninstall). When the box's `recipe` thread could
  not be made at start (no 20 KB block), it logs it, and each recipe job runs on a thread made for it, the admission then counting its 20 KB (36 KB for an install, update or refresh, 20 KB for an uninstall). The Mac reads no memory: its admission always passes.
- **Where it runs on the box**: the download, the checks, the write and the removal run on the
  `recipe` thread, made once at start, which also runs the automatic check's manifest and catalogue reads (D133), whose stack is in internal RAM (the flash is never touched
  from a task whose stack is in PSRAM), one job at a time; the load and unload of a runtime on the
  `script` thread (core 1, stack in PSRAM), with no lock held, the home's lock taken only to register the result (an installed script's file read again goes through a thread whose stack is in internal RAM: nothing the `script` thread runs touches the flash). The installed
  scripts are in the full backup (see "Backs up and restores the whole box"): a restore brings
  them back, up to 8 on the box in all.
- **Bounds**: 8 scripts of at most 32 KB, at most 4 instances of each and 16 in all (a fifth is
  refused: 400 `Too many instances of <recipe id> (max 4)`; on restore the fifth and later fail to
  restore with that text and stay stopped); all run in one QuickJS runtime of at most `SHARED_MEMORY_LIMIT` (732 KB, the instances' bookkeeping
  included) on the
  box (twice that on the Mac, whose pointers are twice as large), each in a context of its own, shared by
  its instances. Each recipe has a share of at most 224 KB (448 KB on the Mac): the bytes allocated
  while its code runs (its load, its calls, its timers), less those freed then, are counted to it
  (on the box the allocator remembers the owner of each block in three bytes of QuickJS's own block
  header, counts each block with the heap's own header, a block that grows keeping its first owner,
  owner numbers of 24 bits given again only after 16,777,215 claims, and refuses an allocation past the
  share; on the Mac the core counts what the runtime gained around each call and holds QuickJS's own
  limit to the share for the call, which makes the count approximate there: a collection inside one
  recipe's call frees another's garbage and is subtracted from the caller only), and a recipe that goes past its share, or
  finds the runtime full, fails alone (`Script recipe failed: out of memory (limit 224 KB)`), the
  others run on. Each recipe's share also holds its instances' bookkeeping (handlers, timers, state): an
  API call that would take it past the share, or the runtime past its limit, fails the recipe alone with the
  same `out of memory (limit 224 KB)`. An installed script's source is not kept in RAM: a rebuild after a failure and an
  update's rollback read its file again (`scripts/<id>.srs`), checked as at the boot load (the
  recipe key's signature, and the version that was loaded: otherwise the recipe stays failed with
  `the script's file: <reason>` or `the script's file is version <v>, not <w>`); a recipe's
  definition is at most 8 KB (`Script recipe invalid: definition too large`); the runtime's job
  queue is drained under the slot, deadline and share of the recipe that queued each job; a script given by `--recipe-script`
  keeps its text. Removing or updating a recipe drops its context, its share returns to 0; loading a script stops
  after 1000 ms (`Script recipe invalid: the script took more than 1000 ms when loaded`); a call
  into a script stops after 200 ms, its stack at 16 KB; the events and timers go to the scripts in
  the order they came, one call at a time, with no lock held (spec 099); after 300 ms of calls in a
  row the `script` thread pauses 10 ms (the one under way finishes: one call per instance, or per
  equipment holding a reporting motion sensor, each of at most 200 ms); a failed script's restart,
  one recipe at a time, may take up to its 1000 ms load limit. The events wait for the recipes in a
  queue of 128 (the oldest dropped, counted: `recipeQueue.dropped`). A call that leaves
  the runtime or the recipe's share over 85 % of its limit, or the runtime 32 KB more than the last
  collection left, is followed by a garbage collection (one also runs inside a call once the recipe
  has used three quarters of its room, before it is failed for its share). The engine keeps each instance's handlers, timers and state, and
  each call's log lines, itself, once (the state an instance serves and saves is the one its calls keep), and holds their bounds at each call of the API (the state a JSON
  object of at most 512 bytes, at most 16 timers, 32 handlers, aliases of at most 64 bytes and 512 bytes in all (a ninth distinct alias of 64 bytes answers `Too many alias bytes (at most 512)`), at most 21 log lines).
  A script reaches what the engine keeps only through the API. A call that leaves its nearest
  monotonic timer due past 2^53 ms fails the recipe. A call into the engine made with less than 1.5 KB of the script's stack left (the box's build) fails the recipe as a stack overflow, as a deep JavaScript call does. A fifth instance never runs, whichever way it
  is started (a restart after a failure leaves it stopped, `Failed to restart: Too many instances
  of <recipe id> (max 4)`). On the box the scripts' memory is in PSRAM and every call into a script
  runs on the `script` thread's stack of 32 KB, in PSRAM, made at boot (the engine thread, 24 KB of
  internal RAM, runs no script; the API's requests that change something run on the `api` thread,
  16 KB in PSRAM, but the account's routes `/api/v1/auth/*`, which stay on the worker). The box's storage refuses a flash access made from a
  PSRAM stack (`flash access from a PSRAM stack refused`, logged once per boot) instead of letting
  the chip stop.
- **When a script fails** (a call that throws): `Script error: <message>` in the instance's log, and
  the instance runs on (`Failed to start: Script error: ...` if it was the start); a throw inside a
  promise's `then` that no `catch` handled is `Script error: <message>` too, and a stack overflow
  there fails the recipe. **When a script
  recipe fails** (a call over its time, its memory or its stack): its running instances stop with
  `Script recipe failed: <reason>` and the events `recipe.instance.stopped` and
  `recipe.instance.error`; they stay enabled and are not written, the rest runs on, and a settle
  leaves them alone. A minute later the recipe is started again with its enabled instances (`Script
  recipe restarted (<n> of 3 in 24 h)`), at most 3 times in 24 hours; then its devices stay as they are, and it comes back by itself once the first of those restarts is 24 hours old, or before that by `POST
  .../enable` on one of its instances, a create or change of one, or a restart, which start all its
  enabled instances (a recipe that fails again at once answers 500 `Script recipe failed:
  <reason>`).
- **On the box**: the radio image logs `recipes: script <id> ...` for each installed file at start and, with each `heap:`
  line, `scripts: <id> <n> instances, <n> calls, average <µs> µs, max <µs> µs, heap <KB> KB (peak
  <KB> KB)`.

### Answers a health check

`GET /api/v1/health` is Sowel's route (`src/api/routes/health.ts`), public and never 401, with Sowel's two
answers (spec 065, decision D92). Without a token, or with one that is wrong or expired, or before the first
setup: 200 `{"status": "ok", "uptime": {"ms": <n>, "human": "2h 50m"}}`, for an uptime monitor (`human` as Sowel's
`formatUptime`: `5s`, `4m 5s`, `3h 4m`, `2d 3h 4m`). With a live token (a session's or Sowel's): also
`"integrations": {"solite": {"status": "connected"}}` (`error` while the safe mode holds the engine stopped),
`"devices": {"total", "online", "offline", "unknown"}`, `"version"` and Solite's own `"mode"`: `"normal"`, or
`"safe"` while the safe mode holds the engine stopped (D129), so that the Sowel the box is attached to shows it
before an order fails. While the box's clock is not set (no time server answered since it started),
the signed-in answer also has `"clockSet": false` (Solite's own; absent once it is set). A stranger
(no token, a wrong one) gets neither `version` nor `mode`. The uptime is the time since the program started
(the home is built at start; a restart of the box starts it again). Another method: 405. The route is served in safe mode.

### Keeps a year of history of the numeric data

The engine records the readings of the numeric data bound to an equipment by **Sowel's default rule**
(`src/shared/history-defaults.ts`, the function `history::recorded`; spec 116, decision D145): the
category, as the device declares it or as the binding measures it (spec 117), is one of
`temperature`, `humidity`, `pressure`, `luminosity`, `power`, `voltage`, `current`,
`shutter_position`, `battery` (and the water, soil, other, outdoor, device, rain, wind, CO2, VOC and
noise ones), or the alias is `setpoint` or `power`, and the alias is not one of Sowel's defaults OFF; the
cumulative `energy` and `energy_total` are the energy meters' and are not recorded here. Booleans
and texts are not recorded. A series is one (equipment, alias), as in Sowel: an equipment renamed
or a binding's device changed keeps it. At most **32 series**; a 33rd is not recorded (`history: 32
series taken, <equipment>/<alias> not recorded`, once per run); a series whose equipment or binding
is gone is freed when a place is wanted. Nothing is recorded before the history is ready (the
directory read, the clock set, the hour in progress loaded back); a reading that is not finite (as
a 32-bit float too: 1e39 is not) is ignored.

What is kept: the **mean of each 5 minutes for 7 days**, and a **minimum, mean and maximum per UTC
day for 371 days**, across restarts, in `history.ring`, one file of 1,130,496 bytes (276 sectors of
4 KiB) of the data partition: a directory (two copies, the series' equipment ids, aliases and first
hours), 168 hour records of 32 cells (12 five-minute means each) and 53 pairs of day sectors (A and
B, 7 days of 32 cells each). Every cell and header has its own CRC and the file its random id, so a
sector torn by a power cut reads as no data and a file made again never shows an older one's. The
history in RAM is one allocation of about 3.6 KB: the places (hash, first hour, the 12 means of the
hour in progress) and the closed hour waiting to be written. The saver writes **once an hour**, at
its first tick after the hour ends: the directory when a series came or went, then the hour; after
the hour it closes the days: on a tick where no hour is waiting and no write failed, every day
before today (back to 7 days) that is not closed yet has its 24 hour records read back place by
place and its group written to the other copy (a day with no hour record needs none, a day whose
hours a later week overwrote is left alone); the last closed day is kept in RAM and the first pass
after the file is known is the catch-up of a box that was off at midnight, so a day is closed
whether or not a reading came in its last hour. A close that fails is tried again every minute on
its own and never holds the hour writes. A power cut loses the hour in progress and the closed hour not yet written, never
a closed day; a stop that saves (restart, update, `saves flush`) writes both; a write that fails is
logged (`history: cannot write hour <h>: <reason>`) and tried again at the next tick, a stop's
failure is never the stop's error; `saves hold` holds the hourly write (a hold over an hour loses
the hours after the first closed one, logged `history: hour <h> lost: <reason>`). The file is made
when it is missing or has another size (extended to its size without writing its data, in
milliseconds, `history: ring made in <ms> ms`: the file id and the CRCs make whatever the partition
held in its sectors no data; the partition's free space is read first and a making that fails is
tried again once a day) and never made again for an error of reading or writing: the handle is
reopened. The file is **not in the backup**; a restore leaves it as it is; the factory reset
empties the places, raises the history's generation (what the saver held before the reset is
dropped) and removes the file.

Three routes, Sowel's (`src/api/routes/history.ts`), behind the home's password, served in safe mode
from what the file holds (the safe mode starts no saver: its home reads the file's directory once
at start, on a thread allowed to touch the flash):

- `GET /api/v1/history/<equipmentId>`: `{"aliases": [...]}`, the aliases of the equipment that have
  a place in the store (read from RAM only).
- `GET /api/v1/history/sparkline/<equipmentId>/<alias>`: `{"values": [...]}`, the means of the last
  48 half hours, the oldest first, a half hour with no reading skipped.
- `GET /api/v1/history/<equipmentId>/<alias>?from=-24h&to=&aggregation=auto`: `{"points": [{"time",
  "value"}...], "resolution", "dataType", "category"}`. `from` and `to` are ISO 8601 or relative
  (`-30m`, `-24h`, `-7d`, `-365d`); `aggregation` is `raw`, `1h`, `1d` or `auto` (Sowel's
  `autoResolution`, the range in hours not rounded: `raw` up to 6 hours, `1h` up to 7 days, else
  `1d`; for `power`, `raw` up to 24 hours, else `1h` whatever the length, where the box holds hours
  for the last 7 days only). `raw` is the 5-minute mean
  (`"resolution": "raw"`, the last 7 days), a `raw` range over 48 hours is answered as `1h`
  (`"resolution": "1h"`); `1h` (the last 7 days) and `1d` (today and the 370 days before it, UTC
  days) carry `min` and `max` (those of the 5-minute means). At most 600 points. Points exist only
  where data exists (not before a series' first hour, not past the retention). An unknown equipment
  is 404 `Equipment not found`, a bad `aggregation` or date 400, an alias with no series
  `{"points": [], ...}`. A missing or refused file answers the points RAM holds. Sowel's `status`,
  `retention`, `bindings`, the `PUT` flag, the zone sparkline and Sowel's per-binding `historize`
  choice are not served (404 or the default rule).

A query reads the file with the home's lock released: the route copies from the home what it needs
into a ticket, lets the home go, reads only the cells of its place (calls of at most 8 KiB, through
the `impacts` thread on the box) and sends the answer as text, a piece of about 2 KB at a time, so
no answer is held whole. The equipment's page shows the history panel (one row per recorded alias,
a range of 6 h, 24 h, 7 d, 30 d or 1 year, a chart with the minimum to maximum band) and, in the
Values card, the "Last 24 hours" line with the sparkline of each recorded measure. The history is
counted in the memory budget's worst case (the 32 places and the closed hour full, the largest
answers served): see "Stays within a memory budget".

### Shows its resources

`GET /api/v1/system/resources` (a Solite route, administrator) answers `{"internal": {"free",
"minFree", "largestBlock", "total"} | null, "psram": {"free", "minFree", "total", "reserve"} | null,
"storage": {"used", "total" | null}, "scripts": [{"id", "version" | null, "source": "builtIn" |
"installed", "state": "ready" | "failed" | "refused", "reason" | null, "held", "limit",
"instances", "calls", "averageUs", "maxUs"}], "runtime": {"held", "limit", "recipes"}, "catalogue": {"readAt"
(ISO 8601) | null, "error" | null}, "recipeQueue": {"waiting", "dropped", "settlesMerged"}, "network": {"link": "wifi" | "ethernet", "speedMbps"}, "radio": {"lastMessageAt" (ISO 8601) | null, "perHour", "devices", "silentAfterMin" | null, "silent"}, "saveFailure": {"file", "at" (ISO 8601)}, "setAside": ["<name>"]}`, bytes and microseconds as numbers. `saveFailure` (Solite's own field, left out when nothing fails) is the file whose writes by the saver have failed for the longest, `at` being the first failure in a row (kept in RAM; a failed write of the history's ring or of a file a request writes itself is not in it); `setAside` (left out when empty) names the damaged files a start set aside (see "Works out of the box with these devices"). The "Resources" card shows a line for each. `radio` (spec 114, Solite's own field, always sent by the core, Mac and box) is what the radio heard from the paired devices: `lastMessageAt` the last message of a paired device (a measure, a report, an announce or a ping answer; a stranger's frame is not counted; `null` before the first since the start, the box's first engine turn), `perHour` the messages of the last 60 minutes (a count per minute in a ring of 60 slots, saturating at 65,535 a minute; kept in RAM only, lost at a restart), `devices` the paired devices, `silentAfterMin` 10 when a paired device is on mains and 1500 (25 hours) otherwise (battery devices and those of unknown power), `null` with no device, and `silent` true when there is a device and the time since the last message (the start, before any) is strictly more than `silentAfterMin` minutes: the silence of the radio as a whole, decided by the core; one device quiet while others talk is the offline rule's. A clock set late moves the last message and the start with the other dates, and `perHour` counts only the minutes after the jump for the next hour. `network` (spec 109, Solite's own field) is the box's active link, with the Ethernet's speed in Mbit/s once its link is up (left out on Wi-Fi); the Mac host leaves `network` out. `recipeQueue` (spec 099) is the recipes' task's queues: the events waiting for the recipes (128 at most, the oldest dropped first), the events dropped since the boot, and the settle merges since the boot; the counters of `scripts` and `runtime` are the ones the task last published (they do not wait for a call in progress). A script's `held` is its share
as counted, its instances' bookkeeping included, and `limit` its share's limit; `runtime` (left out while no script recipe is loaded) is
what the engine's one runtime holds in all (the instances' bookkeeping included), its limit and `recipes`, the number of script recipes the engine holds at most (8); `catalogue` is when the recipe catalogue
was last read and why the last read failed (they were in the store's answer before D89). `builtIn` is a
script given by `--recipe-script`; a refused file has `held` 0. The Mac answers `internal` and
`psram` `null` and `storage.total` `null` (`used`: the files of its data folder). The storage
figures are never read by the request (a worker's stack is in PSRAM and must not touch the flash):
they are read at start and after each write or removal, by the thread that did it, and kept.
`internal.total` is read once by the box (`heap_caps_get_total_size`); the host and a box that does not give it answer `internal` `null`.
The Resources page of Administration has one "Resources" card (the lines over time, the recipes and
storage bars, the recipe detail one click away; see "Shows its health over time") and, under it, the
"Health" card; the Plugins page of Administration lists
the recipes (see "Shows the home in the browser").

### Shows its health over time

The engine's loop takes one sample a minute (spec 112, D140), on the Mac and on the box: the free
internal RAM and PSRAM (the memory probe of the recipe installs; the Mac reads none), the longest
wait for the home lock in that minute (the `load:` line keeps its maximum since the boot), the
flash writes since the boot and the Wi-Fi station's RSSI (the box only), and the active link
(`network`, spec 109; Ethernet is down while it has no speed). While a firmware update is
installed (from its claim, the download included, until the restart), a sample has no memories:
the download's buffers and TLS are not the box's steady state, so a normal update never colours
the lows. In safe mode the engine does not run: no sample; that start is counted by the next run's
first sample.

- **The last 24 hours**, in RAM, lost at a restart: 48 half hours aligned on the clock's (:00,
  :30, UTC), each with its lowest internal RAM and PSRAM in KB, its longest lock wait in ms, and
  its link (the lowest RSSI in dBm on Wi-Fi, the minutes down on Ethernet). Before the clock is set
  the minutes are kept in one pending half hour, joined to the first dated one. A fixed ring of
  768 bytes.
- **One summary per local day** (`home.timezone`, the day closing at its midnight, at the new
  midnight after a change): the date, the lowest internal RAM and PSRAM, the longest lock wait
  (but in a run's first half hour: a start's waits, the catalogue read, the Wi-Fi join, the
  recipes' load, stay on the half-hour line but never reach the day, and so the verdict),
  the minutes up that day, the restarts with their reasons (each start of the engine adds one at
  its first sample, with the supervisor's boot cause, `power-on` included; the starts that ended
  before their first sample, a crash loop into the safe mode, are added then too, from the
  supervisor's kept record: the file keeps the run whose restart it holds, its boots since the
  power-on and the supervisor clock at that boot, and the boots between it and this one count
  under the supervisor's last incident, `other` when it kept none, the first start of a new
  power-on as `power-on`; the Mac has no record; at most 4 reasons named, the rest as `other`),
  the flash writes of that day and the link (the kind of its last link, the worst Wi-Fi RSSI and
  the Ethernet's minutes down, both kept when the day changed link: a lost cable that restarts
  the box on Wi-Fi keeps its minutes down in the day). No day is dated before the clock is set; the minutes taken before belong to
  the date the engine started on, and that day closes at the first dated sample when it is not
  today. The last **30** days are kept in `health.json` (compact rows, about 2.5 KB, at most 8,128
  bytes, written and read without a JSON tree; on the box in `health.slots`), written **once a day**, when a day closes; a 31st drops
  the oldest. A stop that saves (an asked restart, an update, the supervisor's last rung, the
  console's `saves flush`) also writes the day so far, and the next start continues that record
  (lowest of the lowests, the longest wait, the sums); a crash or a power cut loses the figures
  since the last midnight, never a closed day. A file that cannot be read is logged
  (`health: file ignored, an empty history: <reason>`) and the history starts empty. Not in the
  backup; a factory reset keeps it.
- `GET /api/v1/system/health` (a Solite route, administrator) answers `{"series": {"internalKb",
  "psramKb", "lockMs", "link"}, "step": "PT30M", "from", "linkKind", "limits", "floors", "days",
  "verdict"}`: each series 48 numbers or `null` (a half hour not measured) from `from` (ISO 8601,
  the first half hour's start), `lockMs` with one decimal, `link` the lowest RSSI on Wi-Fi or the
  minutes down on Ethernet (`null` for a half hour of the other kind); `linkKind` `wifi`,
  `ethernet` or `null`; `limits` the colours' thresholds, `{"warning", "error"}` for `internalKb`
  (15 % and 10 % of the internal RAM's total free, 57 and 38 KB without a total, as on the Mac:
  a field alarm, apart from the 64 KB margin the QEMU check keeps while developing), `psramKb`
  (30 % and 15 % of the PSRAM's total, `null` on the Mac), `lockMs` (20, 100),
  `rssiDbm` (-70, -80) and `downMin` (1, 5); `floors` the dashed lines (`internalKb` its red limit,
  `psramKb` the install reserve, `lockMs` 20, `rssiDbm` -70); `days` newest first, today on top
  once the clock is set, each `{"date", "internalMinKb", "psramMinKb", "lockMaxMs", "uptimeMin",
  "restarts": [{"reason", "count"}], "incidents", "flashWrites", "link": {"kind": "wifi" |
  "ethernet", "worstRssi", "downMin"} | null, "today": true}` (`today` only on today;
  `incidents` the restarts whose reason is a fault, `server-stuck` and `workers-stuck` included; in `link`,
  `kind` is the day's last link, `worstRssi` is there once Wi-Fi was used that day, `null` while
  never joined, `downMin` once Ethernet was); `verdict`
  `{"kind": "empty"}`, `{"kind": "stable", "days"}` or `{"kind": "watch", "signal", "value",
  "days"}`. Stable is every day green and the internal RAM's lowest down by 4 KB at most from the
  first day to the last; otherwise the reddest signal, ties in this order: `restarts` (incidents:
  1 in a day is orange, 2 red), `internalLow`, `internalDown` (more than 4 KB, orange), `psramLow`,
  `lockSlow`, `wifiWeak` or `ethernetDown`. Lower is worse for the memories and the RSSI (red under
  `error`, orange under `warning`), higher for the wait and the minutes down (red above `error`,
  orange from `warning`).

### Shows the home in the browser

With `--serve`, `http://127.0.0.1:<port>/` opens the interface (built by `npm run build` in
`ui/`, served from `ui/dist`, or from the folder given by `--ui <folder>`). Without it, the API
still answers, `/` answers 404 `Interface not built: run npm run build in ui/`, and the host
prints `interface: <folder> not found, run npm run build in ui/`. `cd ui && npm run dev` serves
it on `http://localhost:5173` with the API of a host running on port 8080. The interface pairs
the devices (Devices), makes the rooms (Topology) and the equipments (Equipments, the "+" of
a room's Equipments panel), sets the recipes (a room's Behaviours panel) and the home's location and time zone (Property), as well
as showing them. It also shows an equipment's page (its values, devices and bindings, completed or
changed one by one, enabled or disabled) and a device's page (its data and orders). The interface also opens at
`http://<box address>/` or `http://solite-xxxxxx/` (when the router resolves DHCP names), from the
copy embedded in the radio image at build time. A second page, `wifi.html`, is the setup hotspot's
(its own bundle, under 25 KB gzip, French or English by the browser's language; see "Joins Wi-Fi
from a phone"); it is served in every reach, and `/wifi.html` is served beside `/` and
`/assets/<file>`.

- **First start and login**: the interface first reads `GET /auth/status`. With no account it shows
  the **first-start screen** (Sowel's setup page): the Solite mark, "Create the first administrator account to get started." (and, when the home was
  lost, the warning of "A lost home is said"), user
  name, display name, password and confirmation; "Passwords do not match" and "At least 8
  characters" (8 to 128 characters, counted as the host counts them) are checked before sending;
  the host's refusal (for example the confirmation at the box) shows under the form; on success the
  home shows. With an account and no stored token it shows the **login screen** (user name,
  password, "Log in"; "Invalid credentials" or the host's text on a refusal). The tokens are kept in
  `localStorage` (`sowel_access_token`, `sowel_refresh_token`); a refresh that gets no answer, or a
  busy one, at the load of a page keeps them and shows "unreachable" with a retry button, the page
  trying again by itself (after 2 s, 4 s... up to 30 s); every request carries `Authorization:
  Bearer <access>`; a 401 asks `POST /auth/refresh` once (one at a time) and repeats the request, a
  refresh refused clears the tokens and shows the login screen, unless another tab wrote other
  tokens meanwhile: the page then takes those (and renews once with them if it was still loading);
  a 403 `setupRequired` shows the
  first-start screen. `/ws` offers `bearer.none` and `bearer.<access>`; a close 4001 refreshes the
  token and reconnects, and a refresh that fails without being refused is tried again after the
  reconnection's wait.
- **Sidebar**: on a phone, behind the top bar's menu button, in a drawer that closes when an entry is
  picked; the Solite mark (Sowel's smiling house with an antenna) and the wordmark "solite", then Sowel's **Dashboard** entry
  ("Accueil" in French, the `LayoutDashboard` icon) that opens the dashboard, a line, then the rooms as a tree (Sowel's `SidebarZoneTree`: the root as a Home link, deeper rooms with a chevron that folds and unfolds their children, a `Layers` icon for a room with children and `DoorOpen` for the others; the root open, the others folded, the branch of the room shown unfolded by itself, the folded state kept while the page lives), which scrolls alone, then Modes, then, pinned at the bottom of the column under a line, the Administration section (spec 073, as Sowel's, v1.92.0): its title (a shield; its red dot below), then three captioned groups, **Property** (Property, Home Topology, Equipments, Devices), **Connections** (Plugins with the count of installed recipes the catalogue has newer as a badge, Sowel) and **System** (Users, Version, Resources, Backup), in French Logement, Connexions, Système; Sowel's Energy group and the pages of features the box lacks are not there, and, at the bottom of the column above Log out, Sowel's **Settings** entry, which opens My account (spec 077); open on an administration page (also on an equipment's or a device's page, Equipments or Devices marked), opened or closed by its title (Modes, on top, does not open it); the root of the tree is Sowel's "Home" entry ("Maison", the Home icon), which opens the root zone; under it, **Log out** (`POST /auth/logout`, the tokens cleared, the login screen); the room shown is kept in the address
  (`#/zone/<id>`); an address with no page (`#/`, none) and `#/dashboard` open the dashboard. The Solite mark is in the sidebar and the drawer, not in the phone's top bar.
- **Top bar**: on every page of the home, the home's name (the Property page's name, "Home" when none, a
  grey placeholder while it loads) and where you are (the room's path, "Dashboard" on the dashboard,
  or the administration page); on the right the home's time when the browser sits in another time zone, the sunrise and
  sunset of the root zone with a sun by day and a moon by night ("Set the location", a link to
  `#/house`, when no location is set; nothing while the box's clock is not set), and the link
  indicator: nothing while connected and for 3 s after, then "Connecting..." or "Disconnected". On
  a phone the bar holds the menu button, the home's name with the page under it, and the
  indicators as icons. The name and the time zone are read again when the connection opens and
  after the Property page saves.
- **Users** (`#/users`, spec 077, Sowel's page, administrators only): the inline form that makes
  an account (user name, display name, password of at least 8 characters, role, `standard` by
  default), then a row per account (display name, `@username`, the role, the enabled pill, a
  trash that asks before deleting); one's own row and the first account's have their role and
  enabled controls off, and no trash. A forgotten password: the administrator deletes the account
  and makes it again.
- **My account** (`#/settings`, spec 077, Sowel's page, every account): two tabs, **Profile** (the
  user name and role, read only; the display name, editable; then Sowel's **Preferences** card,
  spec 078: the language, English or Français, and the theme, Light, System or Dark) and
  **Security** (the password: current, new, confirmation). A language click changes the whole
  interface at once, is kept in the browser (`solite_language`) and sent to the account
  (`PUT /me/preferences`), so it follows the person: the interface applies the account's language
  at login, at setup and at the first refresh of a page load (a later refresh applies none, so a
  choice whose request failed stays until the next reload or login, which applies the account's
  language). A theme click applies at once and is kept in the browser
  (`sowel_theme`, applied at start); it is sent with the preferences and the box ignores it.
- **The device's name** (spec 103): the interface (its two translation files and the setup page's
  texts) and the server's messages it shows call the device "Solite" (French and English), never
  "boîtier" nor "box" ("Restart Solite?", "Solite is restarting").
- **A standard user** (spec 077) sees what Sowel shows them: no Administration block on a
  desktop, and Home Topology and Equipments as plain links in the phone's drawer; the update
  failure's reason is for administrators only; no update pill or red dot; an administration address sends them to the
  dashboard; no Edit on the dashboard; on a room's page no "+", no Modes slice, no recipe "+" and
  no recipe settings or enable switch (the journal and the Global commands stay); on the Modes page
  no "Add mode" and no pencil (the switches stay); Home Topology is as the administrator's; on
  Equipments no create, and on an equipment's page no Edit and no Configuration card (its controls
  stay). The interface does not ask them for the administration's reads (pairing, resources,
  supervisor, plugin updates). Their top bar shows "Maison" for the home's name, as Sowel's
  (`GET /settings` is for administrators).
- **A reading that never came** (as Sowel): a leak, smoke, contact or motion sensor, and a relay
  (light, plug, water heater, water valve, pool pump), with no value or a word the box does not know
  reads as a dash "–", never OK, Closed, Clear or Off, on its row, its tile, the phone's card and
  sheet and its page. A contact's drawing says what its word says (open door when open, closed door
  when closed, a question mark when unknown). A press on a relay in that state sends `ON`; its room
  row shows the dash beside the button. A heater with no reading shows its unknown mode, with a
  comfort and an eco button. A room's pills and zone tile count such a sensor as no leak and no
  smoke.
- **The dashboard** (spec 075, Sowel's home page, "Accueil" in French): a grid of tiles of the same height,
  two columns on a phone, three from `sm`, four from `lg`, in the order the administrator set.
  From `lg` the title and Sowel's lights line of the whole home above it. A tile is an equipment
  or a zone and a family, with Sowel's look and controls: a light (on or off by a click, its
  brightness for a dimmer or a colour bulb), a shutter (its position, open, stop, close), a
  thermostat (temperature, setpoint stepper), a sensor or a button (its values or its last
  action, or the ones chosen; a low battery drawn), a plug (on or off), an energy meter (its live
  power in W or kW, a dash and the age when the reading is stale or missing, green for the
  production meter, and never an energy figure: the counters are on the equipment's page), an appliance (off, or
  its state and its power: on from 1 W up, or the word of a `state` binding), a ventilation (a fan,
  its speed Off, V1 or V2 and one button per speed, Off and On with one relay; the clicked speed
  stays lit until the relays report it; both relays reported on read V2); the mode of the recipes
  driving it as a pill. A zone tile covers the zone and its sub-zones: lights (how many on, all
  on, all off, the brightness when every light dims), shutters (how many open and their mean
  position, open and close all, stop when every one can), heating (mean temperature, on and off
  when a thermostat of the zone has its own on/off, a `toggle_power` order under `power`, the
  setpoint stepper),
  sensors (a smoke then a leak alert first, in red, on the tile, the phone's card and its sheet;
  then the mean temperature and humidity; an offline sensor is left out); "No equipment" when the zone has none of
  the family. On a phone, Sowel's cards: a tap
  acts at once or opens the tile's sheet with its controls. A box with no tile shows Sowel's empty
  state and its "Add a widget" button; a read error shows "Retry"; a spinner while it loads. A
  tile's title opens the equipment's page, whose Back link returns to the dashboard (the address
  carries `?from=dashboard`). The phone's card joins its state lines with " – " and writes an
  unknown value "–", as Sowel.
  An equipment that is offline (and has data bound) has
  Sowel's offline tile, whatever its type: its icon at rest and the badge, no value and no control (on a computer, a sensor keeps its low battery sign);
  on a phone a tap sends nothing, and opens, for the types that have one, a sheet that shows the
  same. An order that the box refuses, from a tile, a sheet or a room's commands (on the dashboard
  or a room's page), is said for 5 s in a line at the bottom of the screen (the equipment's name and
  the box's text; for a room's order, how many failed); a setpoint's refusal is its stepper's.
  **Edit mode** ("Edit", or "Edit the dashboard" under the grid on a phone, then "Done"): drag a tile to
  reorder (or the keyboard), rename it in place, change its icon, choose a sensor's shown values,
  remove it (a refused change is shown above the grid); "Add a widget" opens Sowel's window with two tabs, Equipment (a room, then its
  equipments of the twenty-one types with rules) and Zone (a room and one of the four families). The
  edit mode, its window and the phone's sheet load on first use.
- **The room** (spec 069, as Sowel's zone page): the room's name as the title from `lg` (below it the top
  bar names the room) and Sowel's lights line ("1 light on") from `sm`; Sowel's pills (temperature,
  humidity, luminosity, motion, lights, and for a room with shutters "<open>/<total>, <position>"
  with a comma); then two columns from `lg` (one on a phone), in a 1,200 px wide block:
  on the left Sowel's **Equipments** panel with its count and a "+" button that opens the equipment
  form with the room chosen, the equipments by family in Sowel's order (the openings' icon a
  shutter's); on the right the room's Behaviours panel. A room with no equipment shows Sowel's empty
  state ("No equipments", "<room> has no equipments yet.", a "Create equipment" button that opens the
  form); a home with no room but the root shows Sowel's welcome state ("Welcome to Home", its message
  and a link to the Topology page); while the zones are read a centred spinner shows, and an address
  naming a zone that is gone (deleted from another browser, or a stale link) shows Sowel's "Zone not
  found" card with a "Back to Home" link, not another room.
  Under the pills, Sowel's **Global commands** toolbar (spec 072): icon buttons that send a zone order
  (above) for the room and its sub-rooms: "All lights on" and "All lights off" when the
  room's aggregation counts lights; "Open all shutters", "Stop" (only when every shutter of the room
  and its sub-rooms can stop) and "Close all shutters" when it counts shutters; no toolbar with
  neither. The pressed button spins and every button is disabled until the answer; a failure shows
  nothing, as Sowel's, the devices' states showing what happened.
  Each equipment is a row as Sowel's `CompactEquipmentCard` for the types the box has: an icon tile in the colour of its family (a lit
  light glows, a shutter's tile draws its position), the name over the whole row as a link to the
  equipment's page (two lines, scrolling when cut), then readings that give way first on a narrow
  screen, then controls that never go and keep their own clicks. A **light** (on/off, dimmable or
  colour) has its power button and, when it has a brightness order, a slider that sends once on
  release; a light with no state order shows its state as a reading. A **switch** has its power
  button and, when it meters, its live power in W (its age when the reading is stale). A **sensor**
  shows its first value and a low-battery alert, the other values as readings that give way. A
  **shutter** shows its state pill and has open, stop (when the shutter can stop) and close buttons
  and, from `sm`, a position slider that sends once on release. A **thermostat** shows the inside
  temperature and a setpoint stepper that sends one `set_setpoint` order after a pause between
  clicks (no power button). An **energy meter** (sub, main or production) shows its live power in W or kW, or a dash and the
  age when the reading is stale or missing (green for the production meter), never an energy figure (the counters are on the equipment's page); an
  **appliance** shows Off, or its state word and its power; neither has a control. An **awning**,
  a **door** and a **pool cover** have the shutter's pill (deployed and retracted for the awning,
  the door's word for the door) and buttons (retract and extend, open and close, left and right
  for the cover); a **gate** shows its state pill and one button; a **pool pump** has the light's
  toggle. A button is read as a sensor (its readings, no control); any other type shows
  its first binding's value, with no control. An equipment with a device offline among several shows an icon-only badge after its name;
  with every device offline it shows a minimal row (muted icon, name, badge, no reading or control);
  a disabled light, switch, shutter or thermostat shows its icon and name only (no reading, state
  pill or control), a disabled sensor keeps its values, and none is dimmed. A refused order shows the
  box's text under the row for 5 s, for every control of the row.
- **The room's modes** (spec 071, as Sowel's `ZoneModesSection`): the first slice of the Behaviours
  panel, shown when the box has a mode: "Modes" with "N active" (else the number of modes
  configured here) and a "+" that lists the modes with no impact in this room. A mode with an
  impact here is a row as Sowel's: its name (green with a green edge and an "Active" badge when
  it is on), "N actions" and "globally active", and a gear that opens its editor: the actions as
  rows (an order reads "Garage light, Off"; the pencil edits an order or a toggle, the bin removes
  one), "Add action" (an order of one of the room's equipments with its value, or a recipe of the
  room enabled or disabled), and **Delete** for the whole impact. Every change is saved at once
  (`PUT`, or `DELETE` when the last action is removed); the box's refusal (a full file, a backup
  running) shows in the editor and the actions stay as they were.
- **The room's recipes** (spec 070, as Sowel's `ZoneRecipesSection`): in the right column, Sowel's
  **Behaviours** panel ("Comportements") with the number of the room's recipe instances plus the
  modes configured here, and inside it, under the Modes slice, the **Recipes** slice (the chef hat, its count, a "+"). The
  slice is shown when the box has at least one recipe installed or the room holds an instance.
  Each instance is a row as Sowel's: the recipe's icon tile (a red dot when it is in alarm), its
  name (French from the recipe's `i18n.fr`) as a button that opens the journal, a second line with
  the names of its equipments (three, then `+N`) then the summary the recipe publishes
  (`state.summary`) after a comma, in red while the instance is enabled and in alarm
  (`state.alarm`); a countdown to the off timer and an "Override" pill while enabled, a pill per
  cycle action the recipe declares (a click sends the action, the next option of the cycle); a
  switch that enables or disables it (dimmed when disabled; a refusal shows its text for 5 s).
  Two or more instances of one recipe in the room read as a group: the recipe's name and the
  number of instances once, then one line per instance, the group where its first instance was.
  A click on the name opens the journal: inline under the row on a desktop, in a bottom sheet on a
  phone; the log newest first, `HH:MM` and message, errors and warnings in their colours, read
  again every 5 s while open ("No entries"; "The journal could not be read" when the first read
  fails), with a **Settings** button (none for a recipe the host does not know). Settings opens
  a dialog on a desktop, a full page on a phone, with the form filled from the instance, Save,
  and at its foot, away from Save, **Duplicate** and **Delete** (confirmed). Duplicate picks
  another room, and an equipment of the instance's slots among the compatible ones of that room
  (the only one is chosen), then makes the same instance there: the zone slot is the chosen room,
  an equipment slot the target room cannot fill is left empty, and the box's refusal (a required
  slot left empty, for example) shows in the dialog. The form follows Sowel's slots: the
  consecutive slots of one `group` sit together under its title (the recipe's `i18n.<lang>.groups`,
  else the key; every group is shown, none is added or removed by a button); an `equipment` slot
  offers the room's equipments, those of the room and its sub-rooms with `includeDescendants`,
  those of every room with `crossZone` (a name from another room is followed by its room's name),
  as the box's check accepts them. The "+" of the slice lists the installed recipes the room's own
  equipments can serve (a recipe whose required equipment slot has no equipment of its type in the
  room is not listed; one with no equipment slot always is; the room's sub-rooms are not looked
  at), each with its name and description (a bottom sheet on a phone); picking one opens the same
  form in a dialog, with Create, and a refusal stays in the dialog. A room with no instance says
  "No active recipe for <room>" and an "Add a recipe" link that opens the list. With no recipe
  installed on the host there is no "+": the panel says "No recipe is installed" with a link to
  the Plugins page of Administration, below the instances the room still holds.
  An instance whose recipe id is absent from the recipe list (a home restored on another box, or
  saved with a recipe since uninstalled) shows itself as it is, in the room whether or not another
  recipe is installed: named by its recipe id, dimmed, its switch off and disabled (it cannot
  run), a "Recipe not installed" label and a Delete (confirmed) in the row.
  **The form** is built from the recipe's slots, in their order, each with its name (`*` when
  required) and description: the zone is the room; an equipment list is a checkbox per equipment
  of the room of the slot's type; a duration is a number of minutes ("min"), sent as `"<n>m"` (a
  fractional number of minutes as seconds: 0.5 is `"30s"`); a
  number, a checkbox for a boolean, a select for `select`, a time field (`HH:MM`) for `time`, a text field otherwise; defaults from
  the slots (the timeout 10). As Sowel's, the lux threshold shows only when the room has a
  luminosity, the buttons only when the home has a button equipment; a field not shown keeps the
  value the instance holds when it is saved again. A required slot left empty
  shows "<slot> is required" and sends nothing; a refusal shows the host's text under the form,
  which stays open. Every `recipe.instance.*` event reads the instances again (a burst read once,
  then once more after 1 s). The recipe list is read again when a room page opens and after an
  install, an update or a removal on the Plugins page; a first read that fails is tried once more
  after 2 s, and until a read succeeds no "not installed" label or "No recipe is installed" line
  shows; when that retry fails too, the panel says "The recipes could not be read" with a Retry
  button. A duration typed as a fraction of a minute goes to the box in seconds, at least one. Duplicate leaves out an equipment slot saved empty.
- **Devices**: `#/devices`: every device by name, with its status, name (editable), manufacturer,
  model and Equipment column ("Room › Equipment" for each equipment that binds it, the room a link
  to its page, the equipment's name a link to its own page; "None" when none) and when it was last
  seen (spec 114: Sowel's "Last seen" ("Vu le") column at the right, hidden under the `sm` width, the
  device's `lastSeen` as Sowel's live relative time, "never" ("jamais") when it was never heard, no
  sort button); delete (confirmed; a refusal shows its text for 5 s). A click on a row opens the device's page,
  except on the name editor, delete, "Set up" and the links, which keep their action. A device has
  no room select.
  **Pairing** (spec 115, an administrator's): the header's primary button "Allow pairing"
  ("Autoriser l'appairage", `Radio` icon, icon only under `sm`) opens pairing for 180 s. While it
  is open the button is hidden and a strip (`bg-primary-light`, a light `border-primary/20`, `rounded-md`)
  shows between the header and the list: a pulsing dot (still with `prefers-reduced-motion`),
  "Pairing allowed: put the device in pairing mode", "N found" (nothing at zero), at the right the
  countdown from the route's `remaining` (tabular figures) and "Stop"; the radio's refusal shows
  under the strip. The page reads the route when it opens: pairing opened from another tab shows the
  strip with the time left, a failed read shows its text in the error line and keeps the button.
  At the end of the countdown or on "Stop" the strip goes and the button comes back. A device
  discovered while the page is open, whether pairing was allowed from the page or not, is marked
  "New", comes first (the latest first, the others by name, inside each tab too), its row
  highlighted (`bg-primary-light`), with "Set up" beside delete (the dialog above); "N found"
  counts the marks of the visit (it does not restart when pairing is allowed again). A marked
  device removed leaves the list, the count and its dialog. The marks stay when pairing ends and
  go when the page is left; at most 64. The empty page says "No device yet" and, to an
  administrator, "Allow pairing, then put the device in pairing mode"; a standard user has no
  button, no strip and no "Set up".
- **Device page** (`#/devices/<id>`): a back link "Devices"; a radio icon, the name (editable, as
  on the list) and the status badge (online, offline, unknown), read like the list's, so a rename
  and a status change show at once. The information: manufacturer and model, the source device id,
  the IEEE address, when it was last seen ("never" when it was not) and when it was created; a
  field the device does not give is left out. The **Data**: key, category, value with its unit ("None"
  when none) and when it was updated, sorted by category then key ("No data" when empty); the
  **Orders** (only when the device has some): key, type and range (min to max with the unit, or
  the values of an enumeration). It follows `device.data.updated` live, and a
  `device.removed` for it shows "Device not found". **Delete** (confirmed; the device stays
  in the Zigbee network) goes back to the list; a refusal (for example "Device is being paired")
  shows its text. An unknown device shows "Device not found" with the back link; another failure
  shows its text and "Retry". A malformed or empty id (`#/devices/%`, `#/devices/`) shows the
  list.
- **Topology** (`#/zones`): the tree from `Maison`; add a zone (under the root) or a sub-zone; edit
  its name, parent (never under itself or a descendant) and description; delete it (confirmed;
  refused with Sowel's text when it has sub-zones or equipments, shown 5 s). The root is renamed but never deleted or moved.
- **Modes** (`#/modes`): each group of modes is one choice (one tap picks the mode and turns the
  others of the group off, a tap on the active one clears the group); the modes with no group are
  switches. "Add mode" and a pencil per mode open a form (name, group with the existing groups
  suggested, description, icon; delete, confirmed). It follows the `mode.*` events live.
- **Equipments** (`#/equipments`): grouped by room, each a card with a 36 px icon tile, its name (a
  link to the equipment's page), its type under it (", Disabled" when it is), status and number of
  devices; "Add equipment" in two steps: type (light on/off,
  dimmable light, colour light, shutter, sensor, switch, thermostat, button), name and room, then
  the devices (those ticked first, then the compatible ones, all on demand); none is needed: with
  none ticked, "Create" makes the equipment without bindings and its page opens, the hint under the
  list saying devices can be added later from that page; devices ticked that give nothing the type
  uses still block "Create". Only what the type uses is bound, under Sowel's names
  (`state`, `brightness`, `position`, `battery`; `battery_2` for a second one), a selected device
  that offers the type several channels (a two-output relay for a light, a switch, a pool pump, a
  gate, a water heater, a heater or a water valve) shows Sowel's list "Pick the channel to bind", one radio button per channel with its keys,
  the first picked, and only the picked one is bound; one request per
  binding after the equipment's; if one is refused the equipment is deleted again and the form
  shows the text; edit the name and room; delete (confirmed). An equipment of a type the form does not
  offer (made through the API, `door`...) keeps its type when edited, shown as written; the room is chosen there. A refusal keeps the form open with its
  text. At most 64 devices chosen; a warning when they give more than
  8 values, of which only 8 are bound.
- **Equipment page** (`#/equipments/<id>`): a back link to the equipment's room ("Equipments" when
  its room is unknown), or to the dashboard when the page was opened from a dashboard tile; the header: the type's icon, the name, the status badge (with its reason),
  and under it the type, the room and "Disabled" when it is, with an **Edit** button (name and
  room, the type locked). **Controls**, only while it is enabled: a light, plug or switch whose
  on/off order is bound has its power button (`ON`/`OFF`; a refusal shows its text for 5 s); an
  equipment with sensor data shows the values the room's row shows, also when disabled; an
  appliance shows a panel with its state and its power (off, or the state word, and the watts); a
  gate shows its state and its button; an awning, a door and a pool cover the shutter's control. An
  energy meter (main, production, or a submeter: an `energy_meter`, or any other type with a numeric
  `power` or `energy` binding) has Sowel's **Energy** card: its counters (current hour, today, this
  month, this year, in Wh or kWh; "Production" on a production meter), shown when it is tracked, and
  its live power, voltage, current and power factor (each when bound; a dash, "outdated" and the age
  when the power is stale); the card is hidden when neither has anything to show, and the counters
  follow the live events. The
  **Configuration** card, in this order:
  - **What the sensor measures** (as Sowel): there when a temperature or a humidity of the
    equipment counts as the room's or was placed by the owner, never on a weather station. Its
    summary says what each measures; opened, one list per reading (temperatures first) and "Only
    the air of the room counts in the zone's average."; a refusal is shown under the list.
  - **Activation**: "Enabled" or "Disabled", and, opened, a switch that sends `enabled` to the host
    and waits for its answer; a refusal shows the host's text in the row and the switch goes
    back.
  - **Devices**: closed at first, the number of devices bound; opened, each with its name (a link
    to its page), when it was last seen ("never" when it was not) and "<n> data points, <m> orders"
    bound to it; "No device associated." when none. **Change device** (or "Add" with none) opens a dialog with
    the creation form's device list for the equipment's type, nothing ticked at first: "Save"
    removes every binding, then writes what the type uses from the devices ticked (under Sowel's
    names, at most 8 of each kind), one request after the other. The first refusal stops it and
    shows the host's text; what was written so far stays (the bindings list shows it). "Save" stays
    disabled with no device ticked or when the devices give nothing the type uses (a heater, water
    heater or water valve holding both states of a two-output relay and no order is repaired here:
    tick the relay, pick the channel, save); for a type with
    no binding rules (one of Sowel's ten others) it says "This type is completed binding by
    binding".
  - **Bindings**: closed at first, the total count; opened, the data bindings (alias, category,
    device, key, value with its unit, "None" when none) and the order bindings (alias, type, device,
    key), each list with an "Add" button and, on each row, a remove button (on hover, always on a
    touch screen) that removes it at once, without confirmation; a refusal shows its text for 5 s
    under the list; "None" for an empty list. "Add" opens a dialog: the devices, then the device's
    data (or orders) with their key, category or type and value; a click picks one and fills the
    alias with Sowel's name for it (`state`, `brightness`, `battery`...), editable. "Add" sends it
    with the alias trimmed; nothing is sent for an empty alias, an alias the equipment already
    uses in that kind ("already in use") or one over 32 characters ("At most 32 characters"); the
    host's refusal (the 17th binding, a device item gone) shows in the dialog, which stays open.
    When the devices bound give data or orders the type uses and the equipment does not bind
    (read only once the section is opened, one device after the other, a device that cannot be
    read skipped; for a device with several channels, only those of the channel already bound, and
    none of a channel when several are bound), a banner "<n> new bindings available from its devices." has a "Review" button: a dialog lists
    them all ticked (alias, data or order, device, key), "Add <n>" writes the ticked ones one after
    the other, the first refusal stops it and shows its text, and what was written leaves the list.
    Removing a binding a recipe needs disables that recipe (the core's rule: a motion light whose
    light loses its `state` order binding is disabled), and putting the binding back does not
    enable it again: it is enabled again from the room's Behaviours panel.
  - **Delete equipment** (confirmed): goes back to the list; a refusal shows its text.

  An id the equipments do not hold shows "Equipment not found" with the back link (nothing before
  the first read; when the equipments cannot be read, the error and "Retry"); an equipment deleted
  while its page is open shows the same. Values, status, bindings and the enabled state follow the
  equipment events. A malformed or empty id (`#/equipments/%`, `#/equipments/`) shows the list.
  The dialogs close on Escape and on a click outside.
- **The administration pages** (spec 073; spec 068's Settings page and its tabs are gone): each has its
  title as the top-level heading and its cards. **Property** (`#/house`, Sowel's `HousePage`): the **Name and location** card
  (Sowel's): name, latitude, longitude (a typed `,`
  becomes `.`), sunrise and sunset offsets, and the time zone, picked in the list (`UTC` when
  unset); Save shows when something changed and sends the whole settings map, read just before
  (`GET /api/v1/settings`) with its own six keys changed, so no other key is dropped (every save of
  these pages does the same, D71); a refusal shows the host's text. Under it, **Today**: "Sunrise 08:12,
  sunset 16:58, day" (commas), live from the root zone; "Set the location to get the sun times" when
  unknown. **Sowel** (`#/sowel`): the **Link with Sowel** card. **Version** (`#/version`, Sowel's
  `VersionPage` and its version card): the card holds the **version badge** (below), then the
  **Updates** card and the **Restart** card. **Resources** (`#/resources`): the **Resources** card and
  the **Health** card. **Backup** (`#/backup`): the Backup card, then the **Factory reset** card in the
  error colour. `#/settings` is My account (spec 077); an old link with Sowel's `?tab=` lands
  where Sowel's `legacySettingsTarget` sends it for an administrator (`general` on `#/house`,
  `system` on `#/version`), on My account for a standard user.
  The **version badge** (Sowel's, in the Version page's card): nothing until `GET /api/v1/system/version`
  answers; then the pill `vx.y.z`, a check button (`POST /api/v1/system/version/check`, a spinner,
  then the version read again; one line for 5 s, "Up to date" when nothing newer is found, or the
  server's text for a refusal: 429, 503, 500, 409) and, when `updateAvailable` and `latest`, the red
  `vx.y.z` button of the new version. A release whose `minVersion` is above the running version is
  not available: no red button, no pill, no dot, and the badge's title says it cannot be installed
  directly from this version, with the notes link. The red button opens a confirmation (the box
  downloads and installs, restarts in about a minute, goes back by itself if the new version does
  not start, the user logs in again; a "Release notes" link to `releaseUrl`, a new tab, absent when
  null or `""`; Cancel sends nothing). Update closes it, opens the **update overlay** at once and
  posts `/api/v1/system/update` with no body (it answers once the image is installed, up to about
  10 minutes); a refusal (400, 409, 413, 429, 500, 503) closes the overlay and opens the dialog again
  with the server's text; a network error keeps the overlay.
  The **update overlay** (Sowel's, mounted at the root above every page and the login screen):
  full screen, a spinner, "Update in progress", "Solite is updating. The page will reload by itself
  in a few moments.", and the box's last `system.update.progress` message; after 3 minutes a "Reload
  now" button. It shows while an update is in progress: set by the Update click, by a `.sup` upload,
  by the Restart, and by any `system.update.progress` event (so another browser shows it too, from
  the box's first `writing` step; the box sends no event while it downloads). It polls `GET
  /api/v1/health` every 3 s and at each reconnection of the live stream (never two at once, each
  with a 5 s timeout, errors ignored) and reloads the page once the box answering started after the
  one that was running (the uptime, Sowel's `isSwapDone`); an image that does not start rolls back,
  which is a restart too, and the badge shows the old version. A `system.update.error` event, or the
  update request's 500 after the overlay opened, shows the failed overlay: "Update failed", the text,
  "Solite still runs the previous version.", and Close. The top bar shows Sowel's pill (the refresh
  icon and "1", "1 update available", linking to `#/version`), the Version item of the sidebar a red dot while an installable release is
  available (`GET /api/v1/system/version` at start and `system.update.available` events), and the
  Administration title (open or closed) the same dot while a release is available or an installed
  recipe has a newer version in the catalogue (Sowel's `updateAvailable || pluginUpdateCount > 0`);
  a box that cannot be read shows no pill and no Version dot.
  The **Updates** card (Version): a checkbox "Check for new versions every hour (software and recipes)", checked unless
  `update.autoCheck` is `"false"`, is that setting, saved at once; under "Advanced", a field for `update.manifestUrl` (the default
  GitHub address as placeholder, `""` returns to it) with its Save; the refusals show. Under its own
  heading, "Install from a file": a file input (`.sup`), an "Install" button, disabled until a file
  is chosen and during the upload ("Installing..."); the upload opens the overlay, a refusal (400,
  413, ...) closes it and shows the server's text under the input. The file goes as the body,
  `Content-Type: application/octet-stream`, with the bearer token. French and English labels.
  The **Resources** card (Resources page, specs 068, 112 and 113) is one card that reads, once each
  when the page opens, `GET /api/v1/system/resources`, `GET /api/v1/system/health` and
  `GET /api/v1/plugins` (the recipes' names; a recipe shows its id when it fails). From top to
  bottom: the title "Resources" ("Ressources") with, at its right, one **badge**, the worst of the
  verdict (`stable` green, `watch` orange whatever its value, as its line says "Watch",
  `restarts`: one incident in a day orange, two or more red), the last measured half hour of each line (whatever
  the toggle shows, so the toggle never changes the badge), the Recipes and Storage bars and the
  radio's silence (`radio.silent`: orange; a radio not silent, with no device or with no message yet
  adds nothing): "All
  good", "Watch", "Critical" ("Tout va bien", "À surveiller", "Critique"), none while nothing has
  answered or there is nothing to colour; the **error line** when a route fails (one line, the
  first failure's text); the **network line** from `network`: "Network: Ethernet, 100 Mbit/s"
  ("Network: Ethernet" while the speed is unknown), "Network: Wi-Fi", none when `network` is absent
  (French "Réseau : ..."); the **Zigbee line** from `radio` (spec 114), under it, in the same style:
  "Zigbee: last message 12 s ago, 85 in the last hour" (the age is Sowel's live relative time,
  which ages on its own), "Zigbee: no message since the start", "Zigbee: no device paired"; the
  same words in orange when `radio.silent`; none when `radio` is absent (an older box; French
  "Zigbee : dernier message il y a 12 s, 85 sur la dernière heure", "Zigbee : aucun message depuis
  le démarrage", "Zigbee : aucun appareil appairé"); a **toolbar** with the verdict at its left ("Stable today", "Stable over
  the last 7 days", "Watch: fast memory up 2 % in 7 days", "Watch: fast memory used up to 84 %",
  "Watch: memory used up to 88 %", "Watch: 1 restart after an incident"..., the memories' figures
  in % of their total, the rise rounded to at least 1 %, in KB free as the box sends it when a
  total is missing; none for `empty`) and at its right the segmented toggle "24 h | 30 days"
  ("24 h | 30 jours"), 24 h by default; then **four lines**, Fast memory, Memory, Responsiveness
  and Wi-Fi signal (or Ethernet, time down), then the axis ("24 h ago" ... "Now", "30 days ago"
  ... "Now"). Each line has its label, under it the **worst of the period shown** coloured by
  `limits` ("worst: 84 %", "pire : 84 %": the highest % for the memories, the longest wait, the
  weakest RSSI, the most minutes down; it follows the toggle; none without a point), the last
  value at its right and the line under it (gaps where not measured), coloured by its last value
  against `limits`, with its floor as a thin dashed line (none for Ethernet); a pointer over the
  line, a tap or the arrow keys show that point's time (or date) and value in place of the last
  one. **The two memories read in % used**: a point is `100 x (1 - lowest free KB x 1024 /
  total)` held between 0 and 100, with `total` from `internal.total` (Fast memory) and
  `psram.total` (Memory), labelled "Fast memory, highest use" and "Memory, highest use" ("Mémoire
  rapide, au plus haut", "Mémoire, au plus haut"); the pointer adds the free KB, "84 %, 60 KB free"
  ("84 %, 60 Ko libres"); the colour still comes from the free KB against `limits`
  (`internalKb` 15 % / 10 %, `psramKb` 30 % / 15 % of the total free), the dashed floor is the floor
  turned into % the same way, and the scale is fitted to the points and the floor but never
  narrower than 10 % (centred on the points and the floor). Without a total (`internal` or `psram` `null`, a
  total of 0, the resources route failed) the line stays in KB free ("Fast memory, lowest", "Memory,
  lowest"); the memory lines wait for the resources route, so they never change from KB to %. A
  line whose series has no value is not shown (the Mac's memories and link). The 24 h view draws
  from the first measured half hour, the earlier ones empty; the 30 days view has 31 places,
  today at the right, a day not recorded an empty place, a day with an incident marked by a short
  tick at the top of each line. With nothing to draw the card says "Collecting: the first point
  in up to 30 minutes." (24 h) or "The first day closes at midnight." (30 days) in place of the
  lines. Under the lines, two small bars side by side (one under the other below 480 px),
  **Recipes** (the script runtime held against its limit) and **Storage**, each with its % at the
  right and its figures under it ("555 KB of 784 KB"; for Recipes also "7 recipes installed out
  of 8 possible" from `runtime.recipes`): green below 70 %, orange from 70 % to 85 % included,
  red above 85 % (the exact value, the text rounded); a bar whose figures are missing (`null`, a
  total or limit of 0) is not shown, a % is held between 0 and 100. At the foot, two buttons side
  by side, each opening its panel in place under the foot, closed by default (`aria-expanded`) and
  independent (Daily details' panel first): "Daily details" ("Détails par jour"; "Hide daily
  details"), shown when there is a day, opens the table: newest first, "Today" on top, a date
  missing between the newest and the oldest as "Off", at most 31 rows: day, fast memory, memory
  (both in % used when their total is known, in KB free otherwise), longest wait, time up ("24 h"
  for a whole day), restarts (coloured by the incidents; the reasons on hover and on a tap) and
  network (the worst RSSI, "<n> min down", or both for a day that lost its cable, "-55 dBm,
  Ethernet 2 min down", coloured by the worse), each figure coloured by `limits`; on a phone the
  table scrolls sideways inside the card while the lines stay. "Recipe details" ("Détail des
  recettes"; "Hide recipe details"), shown once the resources route has answered, opens "Each
  recipe": one bar per script recipe with its name (its id when the plugins list has none) and the
  % of its own limit, no version; a refused or failed recipe shows its state and reason in the
  error colour; "No script recipe." when there is none; then the catalogue's last read and why a
  read failed. When health fails, the card has the error line, no toolbar, lines or Daily
  details, and keeps the network line, the Zigbee line, the bars and Recipe details (the badge from the bars and the radio);
  when resources fails, the error line, the lines and the verdict in KB free, no network line,
  no Zigbee line, bars or Recipe details; when both fail, the title and one error line. On the Mac (no memory,
  `storage.total` `null`) the memory lines and the Storage bar are not shown. French and English.
  The **Health** card (Resources page, spec 065) shows `GET /api/v1/system/supervisor`:
  the mode (a safe mode in the error colour, with a line saying the engine is stopped, the interface and the updates still work, and the
  box tries again by itself), why the box last started, the last incident (`None` when there is none; a reason the interface does not
  know is shown as the box wrote it) and the restarts counted in the last hour and the last day. French and English.
  **The banner** (spec 092): while the mode is `safe` or `safe-bare`, a line
  under the top bar of every page of the home says that the box restarted too often, its
  automations are stopped, the interface and the updates still work and the box tries again by
  itself (restarting it or installing an update also ends it); in the bare safe mode it adds that
  the home is not loaded. An administrator also sees a "Health" link to the Resources page. It is
  shown to administrators (a standard user's session does not read the route, D105), not on the
  login, setup or unreachable screens. The interface reads `GET /api/v1/system/supervisor` when the
  home starts and each time the live socket opens, so a restart of the box shows or removes the
  banner; a read that fails shows nothing. French and English.
  The **Restart** card (Version): a "Restart" button, a confirmation ("Restart Solite? It
  is back in about a minute."; Cancel sends nothing), then `POST /api/v1/system/restart`, whose 200
  opens the update overlay titled "Restarting" ("Solite is restarting. The page will reload by
  itself in a few moments."); a refusal (409, 501, ...) shows the server's text under the button and
  no overlay. The **Factory reset** card (Backup page, under the Backup card, in the error colour): a button: what is erased, a confirmation dialog (what is
  erased, "Erase everything"); success clears the tokens and shows the first-start screen, a refusal
  (the confirmation's text, "Pairing in progress") shows the host's text. French and English.
  The **Backup** page (`#/backup`, Administration, System group; Sowel's `/backup`, "Backup and
  restore"): under "Export", a password and its confirmation (8 to 128 characters, the two
  equal; else the button stays disabled and the reason shows under it) and an "Export" button
  ("Exporting..." while it runs, a few seconds on the box), which downloads
  `solite-backup-<date>.slb` or shows the host's refusal; under "Restore", a file input (`.slb`),
  the backup's password, the checkboxes "Also restore the Wi-Fi settings" and "Also restore the accounts" and a "Restore" button,
  disabled until a file and a password are given, which opens a confirmation dialog (the devices,
  rooms, equipments, recipes, settings and the Zigbee network are replaced, its installed recipes
  and energy counters are brought back, the account is kept only when the accounts box is not
  ticked, the box restarts; one more line when the Wi-Fi box is ticked, and when the accounts box
  is ticked the line that the backup's accounts and passwords replace Solite's own), then "Restoring..." during the
  upload, and the answer's message or the host's refusal ("Wrong backup password", the
  confirmation's hint). French and English.
  The **Plugins** page (`#/plugins`, Administration, Connections group; Sowel's page cut to script
  recipes, with no category filter): two tabs with their counts, **Installed** (each installed
  recipe of `GET /api/v1/plugins` with its name and version, Update when it names a `latestVersion`, Remove (two
  clicks: "Confirm?"; the recipe's instances stay, stopped, as Sowel's uninstall keeps them; no Remove for a recipe of the host's own `--recipe-script`, read from the resources' `builtIn` rows; the
  files refused at start with their reason, read from the resources, with Remove) and **Store**
  (`GET /api/v1/plugins/store`, with Install by the entry's `repo`, disabled with the entry's `compatReason` when it is `compatible: false`; the refusal of a file of that id
  when there is one; the error of the last read, from the resources), a search field over the id, name and description of the tab shown; it offers no upload of a signed
  file (that stays the API's route, `POST /api/v1/plugins/install`, for the developer). It asks the refresh when it
  opens and shows the list held when that answers 429; the server's own words show for a refusal.
  French and English.
- **Live**: values, motion and lights change as the events arrive (spec 013's `/ws`); when the
  connection is not open for 3 s (also at the first load) the top bar's link indicator says so:
  "Connecting..." while it tries, "Disconnected" between tries; the interface reconnects (1 s, 2 s, 4 s... up to
  30 s). The link counts as back at the `connected` message (or after 10 s open), and only then does
  the wait start again at 1 s and everything is read again, three reads at a time; a read that got
  no answer (network, 429, 503) is tried again after 2, 4, 8, 16 and 30 s. A screen the box has no
  seat for (closed with 1013 before `connected`, with a reason other than `Home not loaded`) says
  "Too many screens" in the top bar, on a phone too. A page that comes back to the screen (or gets its network back, or is restored from the
  browser's cache) sends a `ping` on a socket that says it is open and replaces it after 5 s of
  silence; hidden for 30 s or more, it also reads everything again. An HTTP answer never undoes a
  newer live event, nor a newer answer. While `GET /api/v1/health` says `clockSet: false` (read at
  each opening of the link, then every 30 s), every page says under the top bar that the dongle does
  not know the time yet and that schedules wait for it.
- **A light's button** sends the order (`ON` or `OFF`); the button waits, and the light shows its
  new state when the device confirms it; a refusal shows its text for 5 s.
- **Language**: before any login (the first-start and login screens), French when the browser is in French, English otherwise; after a login, the account's language, kept in the account, applied at login in any browser and kept in the browser's `solite_language`. An account made on the Users page or at setup starts in French (Sowel's default) until its person chooses in My account.
- The pages carry headers that forbid showing them inside another site's page.

### Runs without the dongle

`--sim <scenario>` replaces `--radio tcp://<address>:6638` in every command (identify, `--pair`,
`--listen`, `--serve`): a simulated radio and simulated devices, speaking the same protocols as the real
ones, play a scenario file; the lines are the same, `radio: sim <scenario>` first. The simulated
radio runs on the Mac, in the emulated ESP32, and in the measuring image, which is built for the Dongle Max.
`--speed <1..100>` runs the scenario's clock faster (the pairing time is not affected).
When the engine's run ends (the scenario's end, or the stop of `--serve`), the host logs the same `load:` line once.

A scenario (JSON, at most 1 MB) names the radio (EZSP version 13 to 19, stack version, address,
`"network": "none"` or `"formed"`), up to 64 devices and up to 10 000 events: `join` (as soon as
pairing is open) and `report` (measures by Sowel category, allowed per kind), at times such as
`40s` or `1m30s`. Its errors name the file and the line, or the device or event and its field.

| Kind | Identity sent | Sends |
| ---- | ------------- | ----- |
| `temperature-humidity` | eWeLink TH01 (Sonoff SNZB-02) | temperature, humidity, battery; asleep except 10 s after joining or reporting |
| `motion` | eWeLink MS01 (Sonoff SNZB-03) | enrolled at pairing; then `alarm true` on motion, and `alarm false` 60 s of scenario time later |
| `relay` | SONOFF ZBMINIR2 | `on_off_state on` / `off` after an On, Off or Toggle command |
| `color-light` | TEST CLR01 (synthetic colour bulb, mains) | `on_off_state`, `light_brightness`, `light_color_temp`, `color_x`/`color_y` (and `color_hue`/`color_saturation` when read) after its commands (on/off, level, colour temperature, XY, hue and saturation, applied even when off); a report takes `on_off_state`, `color_temp` (150 to 500) and `color` (`{"x", "y"}`, 0 to 1, one message) |
| `button` | TEST BTN01 (synthetic remote, battery, output clusters On/Off and Level) | once bound, the command a report's `action` names (`on`, `off`, `toggle`, `brightness_move_up`, `brightness_move_down`), the same one twice if the scenario says so |
| `shutter` | TEST SHT01 (synthetic shutter, mains) | answers Up, Down, Stop and Go To Lift Percentage by moving 10 points a second towards its target (1 s of scenario time, shortened by `--speed`), reporting each step; starts closed; a report takes `position` (0 to 100, 100 open) and puts it there at once |
| `thermostat` | TEST THM01 (synthetic thermostat, mains) | answers the read of its temperature and setpoint and the Write Attributes of the setpoint (the write is answered, then reported); a report takes `temperature` (the measured one) and `setpoint` (5 to 30 °C) |
| `relay-duo` | SONOFF MINI-ZB2GS (Sonoff MINI DUO, two outputs on endpoints 1 and 2) | on_off_state on / off of the output an On, Off or Toggle was sent to, from its endpoint; a report takes on_off_state and endpoint (1 or 2, 1 by default) |
| `lumi-weather` | LUMI lumi.weather (Aqara WSDCGQ11LM) | temperature, humidity and pressure reports; `battery` is in millivolts and goes as Lumi's structure (Basic 0xFF01, frame control 0x1C, code 0x115F, the tags of a real sensor); refuses a Bind and a Configure Reporting (counted, none is sent by the host) |
| `lumi-contact` | LUMI lumi.sensor_magnet.aq2 (Aqara MCCGQ11LM) | `contact` as an On/Off report (0 closed, 1 open); `battery` in millivolts as above |
| `lumi-motion` | LUMI lumi.sensor_motion.aq2 (Aqara RTCGQ11LM) | `motion` as an Occupancy report with the bit set (never "no motion": only `true` is allowed), `illuminance` (lux as it is) as an Illuminance report; `battery` in millivolts |
| `lumi-leak` | LUMI lumi.sensor_wleak.aq1 (Aqara SJCGQ11LM) | enrolled at pairing (zone type 0x002A); `water_leak` as a zone notification, enrolled or not; `battery` in millivolts |
| `lumi-button` | LUMI lumi.sensor_switch.aq2 (Aqara WXKG11LM); `"model": "lumi.remote.b1acn01"` for the other | `action`: On/Off reports (`single`) and click counts (`double`, `triple`, `quadruple`) for the aq2, Multistate Input values (`single`, `double`, `triple`, `hold`, `release`) for the b1acn01; `battery` in millivolts |
| `radiator-valve` | Schneider Electric iTRV (Wiser valve, mains) | the thermostat's frames and writes; `battery` in millivolts as a Power Configuration voltage (100 mV), refusing the percentage in its Configure Reporting |
| `odace-dimmer` | Schneider Electric NHPB/UNIDIM/1 | lists endpoints 21 then 3; the dimmer's answers come from endpoint 3 |
| `legrand-shutter` | Legrand ` Shutter switch with neutral` and 3 NULs | the shutter's moves; refuses the Window Covering Configure Reporting without Legrand's code 0x1021, accepts it with the code |
| `plug` | TEST PLG01 (synthetic metering plug, mains) | `on_off_state` after its commands; answers the reads of the scale (power and voltage divisor 10, current and energy divisor 1000, multipliers 1); a report takes `on_off_state`, `power` (W), `current` (A), `voltage` (V, 0 to 500), `power_factor` (−1 to 1) and `energy` (kWh, the counter) |

The simulated radio keeps its network and its devices in `solite-data/sim/` (or `--data`),
apart from the real dongle's backup, so a second run resumes. Shipped scenarios:
`scenarios/snzb02.json` (one sensor), `scenarios/garage.json` (a sensor, a motion sensor, a
relay), `scenarios/relay-duo.json` (one two-output relay), `scenarios/color-light.json` (one colour bulb), `scenarios/button.json` (one remote), `scenarios/button-light.json` (a remote and a relay, for `switch-light`), `scenarios/plug.json` (one metering plug), `scenarios/plug-restart.json` (the same plug, its counter above `plug.json`'s last, for the restart's credit, spec 090), `scenarios/energy-meter.json` (the same plug, a counter report every 5 simulated minutes for 2 hours, 10 Wh each, for the energy meter's counters, spec 096), `scenarios/energy-meter-restart.json` (its counter above that file's, for the restart's and the power cut's credit), `scenarios/shutter.json` (one shutter), `scenarios/thermostat.json` (one thermostat) and
`scenarios/brands.json` (the eighteen devices of "Works out of the box with these devices": the
Aqara and Schneider kinds above, the others under their real identities, Legrand's with their NUL
bytes; with `--serve`, pair them in the interface, the Aqara motion sensor's 90 s is real time).

`SOLITE_PASSWORD=<password> sh scripts/demo-garage.sh [<port> | <address>[:<port>]]` sets the garage up through the API (the two scripts read the password from `SOLITE_PASSWORD`, never from an argument, and the user name from `SOLITE_USER`, `admin` when unset: they ask `/auth/status`, set the account up when it is required (display name = user name), else log in, and send the token on every request; without `SOLITE_PASSWORD`: `<script>: set SOLITE_PASSWORD (the password of the box)`, exit 2; a refused login or setup prints the host's text, exit 1; the password is never printed): a
number alone is a port on `127.0.0.1`, anything else an address (port 80 by default); nothing
listening: `demo-garage: no host answers at <address>:<port> ...`, exit 1.
`SOLITE_PASSWORD=<password> sh scripts/measure-api.sh <address>[:<port>] [--keep]` sends, one after the other, the 17 requests
of an equipment with 8 data and 8 order bindings (the same data and order under 8 aliases),
times each one (its login is not counted), and prints `measure: 17 requests, <k> answered 201, <b> Busy, total <s> s, slowest
<t> s (request <i>)`; it exits 0 only when the 17 answered 201, none was 503 and the total is at
most 10 s, else 1 with the first answer that was not 201. It needs a device with an order (`no
device with an order: pair a relay first`, exit 1), refuses when a zone `Measure 33` exists, and
deletes its zone and equipment afterwards (kept with `--keep`). It is run on the Mac against the
simulator (`--sim scenarios/garage.json --serve`, then `SOLITE_PASSWORD=<password> sh scripts/measure-api.sh 8080`); against
the box at most once per milestone, inside `box.sh saves` (decision D39), and no script loops it.

### Updates itself from a signed file

A box is updated from a **signed update file** (`.sup`, "Solite update package") sent to Sowel's
`POST /api/v1/system/update`, or pulled by the box itself from the latest release (see "From a
release"). The file is a header of exactly 128 bytes, then the image (the ESP32
application image of the slot, as `esptool elf2image` writes it, the same as `scripts/box.sh` and `scripts/release.sh` make). Integers are little-endian.

| Offset | Bytes | Field |
| ------ | ----- | ----- |
| 0 | 8 | magic, ASCII `SOLITEUP` |
| 8 | 4 | format, `1` |
| 12, 14, 16 | 2 each | version: major, minor, patch |
| 18 | 2 | reserved, 0 |
| 20 | 4 | image length in bytes, at least 1 |
| 24 | 32 | SHA-256 of the image |
| 56 | 8 | reserved, 0 |
| 64 | 64 | Ed25519 signature (RFC 8032) over bytes 0 to 63 |

- **The key.** The signature is checked against a public key given at build time, in the
  environment variable `SOLITE_UPDATE_PUBLIC_KEY` (64 hexadecimal characters, either case), read by
  the host and the firmware; the core takes it as a value. No private key, seed or test key is in
  the repository. A build without the variable has no update key: the route answers 503 `Updates are
  not configured: this build has no update key` and the start logs `update: no key, updates
  refused`. A value that is not 64 hex characters, not an Ed25519 point or a weak key is the same
  case, logged `update: invalid key, updates refused`. With a key, the start logs `update: key
  <first 8 hex characters>`.
- **The checks, before anything is written**, in this order: magic (400 `Not a Solite update`),
  format (400 `Unsupported update format <n>`), reserved bytes zero and length at least 1 (400
  `Malformed update header`), signature (400 `Invalid signature`; a non-canonical signature is
  refused), version strictly newer than the running one, compared as (major, minor, patch) (400
  `Version <x.y.z> is not newer than <running>`), image length within the slot (413 `Image too
  large for the update slot`; the slot holds 5 MB; a box still on the old 4 MB table refuses by its own slot's size, read on the chip, before any write). A file shorter than 128 bytes is 400
  `Truncated update`. No downgrade goes through the API: an equal or older version is refused, a
  downgrade is a flash.
- **Streaming.** The image is never held whole. It is read at most 4096 bytes at a time into one
  buffer, hashed and written to the inactive slot, so the memory of an installation is the header,
  that buffer and the hash state, whatever the image's size (1 MB peaks under 32 KB of heap in the
  tests). A source that ends early or fails: 400 `Truncated update`; one more byte than declared:
  400 `Update longer than declared`; a SHA-256 that differs from the header's: 400 `Image does not
  match its signature`; a write or finish that fails (the platform finds the image invalid, for
  instance): 500 `Update failed: <message>`, logged `update: failed: <message>`. Each of these
  drops what was written: the slot is not bootable and the boot record is unchanged, so a power
  cut at any point before the end leaves the running image as the one that boots. Only when the
  whole image matches does the slot become the next boot, on probation; the answer is 200
  `{"success": true, "message": "Installed <x.y.z>, restarting"}`, logged `update: <x.y.z>
  installed, <KB> KB`.
- **One at a time.** An installation in progress: 409 `Update already in progress`; an update
  installed and waiting for the restart: 409 `An update is installed and waits for the restart`;
  the running image still on probation: 409 `The running image is not confirmed yet` (the inactive
  slot holds the image to fall back to). No key: 503. A recipe job (see "Runs script recipes") or
  a catalogue refresh shares the session: a check is refused while either runs (`Update check
  already in progress`), a pull (`Update already in progress`), and an upload while a recipe job
  runs (`Update already in progress`).
- **Probation.** A newly booted image is on probation. It is confirmed (the running image is kept
  from then on, logged `update: running image confirmed`) once it has run healthy for 60 s without
  a break; a break restarts the minute. Healthy means the engine's loop is running, the API
  server is listening and the PSRAM is there (its size read from the heap, D79; every Solite image
  expects it); the Wi-Fi link is not required, so a router that is off does not roll back a
  good update (decision D54). The reason an image is not healthy is logged once, when it changes
  (`update: unhealthy: no PSRAM`, `engine stopped` or `API not listening`). The OTA thread starts
  without PSRAM too, with no chunk buffer: every update call then answers 503 `No memory for an
  update` and the probation ticks, so an image without its PSRAM is rolled back at 300 s. The host
  has no PSRAM to expect and always reports it present. An image not confirmed 300 s after its start is rolled back (logged
  `update: not confirmed in time, rolling back`): the previous image becomes the next boot, and the
  box restarts into it. A confirmation or a rollback that fails is logged (`update: confirm
  failed: ...`, `update: roll back failed: ...`) and tried again at the next tick, about one
  second later. The time is the monotonic clock, so a jump of the wall clock changes nothing.
  Installations are refused while on probation (above) and accepted once confirmed.
- **A crash, a restart or a power cut before the confirmation** is rolled back by the bootloader
  at the next boot (ESP-IDF's app rollback, `CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE`). Unplugging
  the box during the minute after an update brings the old image back; the update is then simply
  installed again. The setting belongs to the **bootloader**, which an update over the air never
  replaces: it reaches the box only through `scripts/box.sh flash`. Until the box has been
  flashed once over USB with an image that carries it, a new image is never put on probation
  (its state stays new, nothing is pending) and nothing rolls back. The sim and QEMU images get
  the setting too; with `otadata` erased they boot `ota_0` as before.
- **The routes**, behind the token (401 and 403 as every route, before any body byte is read):
  `GET /api/v1/system/version` answers 200 `{"current": "<version>", "latest": <x.y.z or null>,
  "updateAvailable": <bool>, "releaseUrl": <url or null>}` (Sowel's `VersionInfo` without its two
  Docker fields) from the last check, never from the network: `latest` is `null` and
  `updateAvailable` false before any successful check; `POST /api/v1/system/version/check` checks
  now (see "From a release"); `POST /api/v1/system/update` takes the signed file as its body, sent
  as `application/octet-stream` (415 `Unsupported Media Type` otherwise), **or** an empty body
  (`Content-Length: 0`, or neither `Content-Length` nor `Transfer-Encoding`; any content type),
  which pulls the latest release (a deviation from Sowel's route, which takes no body, decisions
  D53 and D65). Another method on any of them: 405. The body limit (32 KB and 128 bytes) does not apply to the
  update route; a declared `Content-Length` over 128 bytes + 5 MB + 1 is 413 before any read, and
  on the box a chunked upload is 411. The body ends at `Content-Length` bytes, so the check for a
  longer file never waits on the socket. Every refusal of this route that leaves body bytes unread
  (401, 403, 405, 409, 411, 413, 415, 503, a header refused, an error mid-image) closes the
  connection after its answer, so the image's bytes are never read as a next request. A refusal
  that comes while the body is still being read (a header refused, an error mid-image) is answered
  first, then the box reads and drops what is left of the declared body, about 10 s at most (plus
  one receive wait of 5 s), before it closes: the client gets the refusal's answer whatever was left of its upload, not a reset (not
  on the 413, where the client is not made to send the file). Through the
  core's plain request handler (tests and tools, which cannot stream) the update and check routes
  answer 501 `Updates need the streaming handler`.
- **From a release.** The box reads the release's `manifest.json` (see "Publishing a release"),
  says whether a newer release exists, and downloads and installs it on request, through the same
  installation as the upload (signature, streamed hash into the inactive slot, no downgrade,
  probation, rollback).
  - **The manifest.** Fetched whole, at most 16 KB (`Manifest too large`); `format` must be 1
    (`Unsupported manifest format <n>`); `version`, `minVersion` (null, absent or `x.y.z`),
    `image.size` (129 bytes to 128 + 5 MB), `image.sha256` (64 hex characters) and `image.url`
    are checked (`Invalid manifest: <field>`); the notes and the date are not kept. One entry is
    kept (the cache): the version, the minimum version, the file's address, size and hash, and the
    release page, which for a GitHub asset address is `https://github.com/<owner>/<repo>/releases/tag/<tag>`
    and `null` for any other. A failed check keeps the previous entry.
  - **The check.** `POST /api/v1/system/version/check` (no body read, no content type needed)
    checks now and answers 200 with the `VersionInfo` above. `updateAvailable` is true when `latest`
    is newer than the running version and `minVersion` is not newer than it. Refusals, in order:
    the clock not set 503 `The clock is not set yet: checking a release needs the date`; a check
    or a download in progress 409 `Update check already in progress`; a check started less than 60
    s ago 429 `Please wait <n>s before checking again`; a failure 500 `Update check failed:
    <reason>` (`<url>: <status>`, `too many redirects`, `redirect without Location`, `plain http
    is refused for <host>`, `redirect from https to http refused`, `invalid URL`, `timed out`,
    `took longer than <n> s`, a connection error, or the manifest's message), logged `update: check
    failed: <reason>`; a success logs `update: check: latest <x.y.z>, running <x.y.z> (<manifest
    address>)`, so the log says which server answered. The cache is in RAM only: a fresh start has
    `latest` null, and a check always reaches the network, the cache filled or not. The setting
    `update.manifestUrl` names the manifest; the clock must be set (a date before 2020 is not).
  - **Where the box may fetch from.** Every address (the setting, `image.url`, a redirect) is at
    most 2048 visible ASCII characters: `http` or `https`, a host of letters, digits, `-` and `.`
    (no user, no IPv6), an optional port, an optional path; anything else is `invalid URL`.
    `https://` to any host; `http://` only to an IPv4 literal of `10/8`, `172.16/12`, `192.168/16`
    or `127/8` (four decimal numbers, no leading zero) or to `localhost`, so a test server on the
    local network works and a name or public address does not (D66). Redirects (301, 302, 303,
    307, 308) are followed with a GET, five at most, never from `https` to `http`; a `Location` is
    an absolute address or a path starting with one `/`. Nothing but a GET is sent, with
    `User-Agent: solite/<version>`, no cookie and no authentication header.
  - **The pull.** `POST /api/v1/system/update` with an empty body, in this order: the clock not
    set 503; a check or another pull in progress 409 `Update already in progress`; no key 503; an
    installation in progress, an update waiting for the restart or the running image on probation:
    the 409s above, before any network access (and an upload meanwhile gets them); then the
    manifest (the cache when its check is younger than 10 minutes, else a check now, with the check's
    messages and its 60 s: a second one within a minute of a failed one is 429, without a new
    connection); `latest` not newer 400 `No update available`; `minVersion` above the running
    version 400 `Version <latest> needs <minVersion> or later first (running <current>): install
    <minVersion> before it` (the intermediate release is uploaded from its GitHub page, then the
    latest pulled); an image over the slot 413. The file is then fetched: a declared length that
    differs from `image.size` is 400 `Download size differs from the manifest` before any write;
    the body is read through a reader bounded to `image.size` + 1 bytes that hashes and counts every
    byte, given to the installation as its source; the header's length and version must agree with
    the manifest (400 `Download does not match the manifest`, before anything is written), then the
    installation's checks run, and after the image, before the slot becomes the next boot, the
    count and SHA-256 must equal the manifest's (else the same 400, the slot dropped). A body longer
    than announced is 400 `Update longer than declared`. Every read waits at most 30 s, the whole
    download 10 minutes (a check alone 15 s and 30 s). A connection that drops, a read error, a
    timeout, the total time passed or a body that ends early drops the slot as a truncated upload
    does and answers 500 `Download failed: <reason>` (`connection lost`, `timed out`, `took longer
    than 600 s`, the adapter's error), logged `update: download failed: <reason>`; the next attempt
    starts over from byte 0, once the resumes below are spent or refused. The answer is the
    upload's 200 `{"success": true, "message": "Installed <x.y.z>, restarting"}`, sent when the
    file is installed. Between reads the download hands the CPU back every 64 KB.
  - **A cut download resumes.** After the download's first answer, a read that fails (reset, or
    no byte for 30 s) or a body that ends before `image.size` bytes does not fail the pull at
    once: the cut body is dropped (its connection closed), the core waits, and fetches `image.url`
    again from the start of its redirects (a GitHub asset's signed address expires within
    minutes), every request carrying `Range: bytes=<bytes already read>-`. A 206 whose
    `Content-Range` is exactly `bytes <count>-<size - 1>/<size>`, whose `Content-Length` (when
    given) is the rest and whose `ETag` (when both answers have one, at most 256 characters) is
    the first answer's continues the same installation: the same hash, the same count, the same
    slot; nothing is kept on flash across pulls. At most 3 resumed requests per pull, waiting 2, 4
    then 8 s before each, all within the 600 s (the total time is never resumed); a resumed
    request that fails, answers a 5xx or is cut again counts as one attempt. Each logs `update:
    download cut at <count> of <size> bytes (<reason>), resuming (<n>/3)`. The pull fails cleanly
    (the slot dropped, 500 `Download failed: <reason>`) and the next one starts over from byte 0
    when: the attempts are spent (`<reason> (after 3 resumes)`); the server answers 200 to the
    range request (`the server does not resume (200 to a range request)`); it answers 416 or a
    206 that is not the rest asked for or whose `ETag` changed (`the file changed on the server`,
    and the cached manifest is dropped, so the next pull reads it again); or another status
    (`<url>: <status>`). Whatever the number of resumes, the count must equal `image.size` and the
    hash the manifest's, then the signature check runs, before the slot becomes the next boot
    (D72).
  - **The automatic check.** It is on unless the setting `update.autoCheck` is `"false"`
    (unset and `""` mean on, D133, which replaces D67). A check runs 10 minutes after the start,
    then every hour, when the clock is set and no other job holds the session (otherwise it waits for
    the next minute); it fills the cache like the route, logs the same lines, never installs, and its
    failures wait for the next hour without counting for the 60 s of the route. Turning it on
    again after the first 10 minutes checks at the next minute. Right after the manifest, in the
    same job and under the same one-job mark (so a check, a recipe job or a refresh is refused
    with 409 `Update check already in progress`, a pull with `Update already in progress`, and a
    restart, a backup or a restore with the 409 of a running check, for both reads), it reads the
    recipe catalogue, whether the manifest read succeeded or not: the list and its date
    (`catalogue.readAt`, the wall clock when the check started) are kept as a refresh keeps them,
    a failed read keeps the last list and its reason (`catalogue.error`), and the same log lines
    are written. It skips the catalogue, with one log line, when the build has no recipe key or
    when the internal RAM refuses it as it refuses a refresh; it does not count for the refresh's
    once a minute. A build without script recipes has no catalogue step. On the box the whole
    check runs on the permanent `recipe` thread (no thread started per check); when that thread is
    busy it is asked again a minute later, and only a box whose `recipe` thread could not start
    falls back to an `update-check` thread, logged.
  - **The settings.** `update.manifestUrl` is a URL of the rule above, 512 characters at most
    (default `https://github.com/mchacher/solite/releases/latest/download/manifest.json`; another
    value 400 `Invalid value for update.manifestUrl`); `update.autoCheck` is `"true"` or `"false"`
    (400 `Invalid value for update.autoCheck`). Both are in `settings.json`; the previous release
    drops them with its warning and writes the file again.
- **The host** keeps its slots as files in `<data>/update/`: `slot-0.bin`, `slot-1.bin` and
  `boot.json` (`{"boot": 0|1, "pending": <bool>}`, absent meaning slot 0, not pending), each
  written through a temporary file and a rename. It does not run the image it stores nor restart:
  after an installation it prints `update: <x.y.z> written to slot <n>; restart the host to put it
  on probation`. At start, a `boot.json` with `pending: true` puts the host on probation, logged
  `update: slot <n> on probation`, and `update: running image confirmed` follows a minute later. The
  `update:` lines are printed without `--verbose`. A stalled upload ends within 30 s (the door's
  idle read timeout), the installation counts as truncated and the next upload is accepted. The
  host fetches `http://` by itself (a body delimited by `Content-Length` or by the connection's
  end; a chunked answer is refused, `chunked answers are not supported over http`) and `https://`
  through the system's `curl` program (`https needs the curl program` without it; no TLS library
  is in the workspace, D69); a check or a pull runs on the API worker that took the request, the
  automatic check (manifest and catalogue) on a thread of its own, asked once a minute.
- **The box** (radio image) serves the same route. One OTA thread, with a 6 KB stack in internal
  RAM, does every call that touches the flash (the API workers' stacks are in PSRAM and never
  touch the flash, a read neither), receives them through a channel one request at a time, and ticks the probation
  every second (and runs the supervisor's tick); a chunk crosses in one 4096-byte buffer in PSRAM.
  The installation itself (the body read, the header's signature check, the image's hash, the
  answer) runs on an `update` thread started for the request, its 16 KB stack in internal RAM,
  while the API worker that took the request waits: the signature check alone needs about 9 KB of
  stack, more than a worker's 12 KB holds with the request's own frames. When the thread cannot
  start, the answer is 503 `Busy, try again` and the connection closes. The thread logs `update:
  thread stack <n> of 16384 bytes never used` at the end of every attempt, accepted or refused
  (D60). A check (`POST /system/version/check`) and a pull (an empty `POST
  /system/update`) run the same way on an `update-check` or an `update-pull` thread, 20 KB of
  stack in internal RAM (D68), one at a time (the 409s of "From a release"): the worker that took
  the request waits for the thread, the automatic check, which runs on the permanent `recipe` thread, is not waited for (the box asks
  whether it is due about once a minute), and neither holds the home's lock while it waits on the
  network. The box fetches through ESP-IDF's HTTP client, https verified with ESP-IDF's common
  certificate bundle (the authorities of most of the web, GitHub's included), redirects followed
  by the core, one TLS session at a time; an empty body on the update route reaches the core with
  a declared length of 0 (a chunked update stays 411, and so does the backup restore without a
  length). The threads log `<name>: thread stack <n> of 20480 bytes never used`; a thread that
  cannot start answers 503 `Busy, try again`. After a success of an upload or of a pull the answer is sent, then the engine stops (its
  final save runs) and the box restarts, logged `restarting`. Its start lines are the host's. A restart the supervisor makes before the confirmation
  (a panic, a watchdog, the last rung of the ladder, a stuck thread) rolls the image back like any other restart,
  and an image that boots into the safe mode is not healthy (its engine's loop does not run): it
  rolls back 300 s after its start like any image that does not confirm.
- **Restarts on request.** `POST /api/v1/system/restart` (Sowel's route, Solite's answer, D79; the session's, 401 without;
  an empty body) answers Sowel's 200 `{"success": true, "message": "Restarting"}`, then the box restarts as after an update: 500 ms
  for the answer to leave, the engine stopped (its final save runs, 10 s at most), then the boot's
  cause is `asked` (D58: not a crash, the restart count and the safe mode clear). A second request
  while a restart is under way is answered the same, and the box restarts once. Refused with 409: while
  an update is received or installed (`Update already in progress`), while an update check runs
  (`Update check already in progress`), while a backup or a restore runs (`Backup already in
  progress`), while a recipe job (`Recipe install already in progress`) or a catalogue refresh
  (`Recipe catalogue refresh already in progress`) runs, and while the running image is on probation (`The update is being checked, restart in
  a minute`: a reset would roll the update back). Allowed when an update is installed and waits for its restart, or a
  restore waits for its: the box is about to restart. The safe mode lets the route through (the way
  out of it; the engine is already stopped, no wait). An open pairing window is closed by the restart.
  The Mac's host answers 501 `{"error": "The host does not restart itself"}`.

#### Update events

The update path tells the live stream (topic `system`, Sowel's `EngineEvent` shapes, spec 065, decision D92):
`system.update.available` `{current, latest, releaseUrl}` when a check (asked, a pull's, or the hourly
automatic one) finds a release the box can install (newer than the running one, its `minVersion` not above it;
`releaseUrl` is `""` when the manifest gave none); `system.update.progress` `{step, message}` while a file is
installed, from an upload or a pull: `writing` ("Writing the update: 10 %", at each 10 %, ten at most), then
`verifying` ("Checking the image") and `installed` ("Installed <version>, restarting"); `system.update.error`
`{error, operation: "update"}` once for an attempt that fails after it was accepted: a check or a download that
fails, a refused or truncated file, a build with no update key. An answer that is a refusal for a job already
running (409), the 60 s pace (429) or an up-to-date box (400 `No update available`) sends nothing. The events are built only
when a client listens, and the restart route sends none (Sowel's `operation: "restart"` is never sent).

### Supervises its engine

The radio image watches its engine and its other permanent threads. When the engine thread ends on
an error, or stops answering, or when another watched thread hangs, the whole box restarts and says
why; too many restarts put the box in a **safe mode** that keeps the way in. Nothing of this writes
the flash.

- **The reasons.** Every restart has a reason, a short text kept across the restart: `radio-stopped`
  (the radio's restart ladder refused a 4th restart in 10 minutes), `radio-silent` (the radio answers
  at no speed), `radio-start` (any other radio failure before the loop runs), `engine-error` (the
  home cannot be loaded, or the loop ended on a storage or data error), `panic` (the previous run
  ended on a panic), `watchdog` (a watchdog reset the chip), `brown-out` (the supply dropped),
  `unexpected` (a software or other reset that nothing of Solite asked for), `asked` (a restart
  asked on purpose: the console's restart, an installed update, a restore, an update's rollback)
  and `safe-mode-retry`; `cable-lost` (the Ethernet cable lost for 60 s, or tried again, see
  "Chooses its network"); and one per watched thread that hung, `script-stuck`, `api-stuck`,
  `recipe-stuck`, `live-stuck`, `workers-stuck` and `server-stuck` (see "The other threads"); the first four of these are
  counted like the faults. A power-on (power, reset button, USB reset) is not a restart: its cause
  is `power-on`, and it clears everything the supervisor kept. A brown-out is shown but never
  counted, nor are `asked`, `safe-mode-retry` and `cable-lost`, nor `workers-stuck` and
  `server-stuck`: the engine is sound, and any device of the network can cause them without a
  password, by sending its request a byte at a time.
- **The last rung.** The radio's ladder runs first (at most 3 restarts of the radio in 10 minutes).
  When it ends (`radio-stopped`, or `radio-silent`), when the loop ends on another error, or when
  the start fails, the engine saves what is due once (an error is logged and does not stop the
  restart), writes the reason, logs `supervisor: restarting the box after <reason>: <detail>`
  and restarts the box one second later. A stop asked by the console or an update is not an error:
  nothing is done, the asked restart wins.
- **The record.** 32 words (128 bytes) in the ESP32's RTC slow memory, in a section the boot does not
  initialise: it survives a software restart, a panic and a watchdog reset, and is ignored after a
  power-on or when its magic number, version, checksum, a reason or its count is wrong. Its first 24
  words are the whole record of 0.14, which reads them as they are; the last 8 have their own
  checksum and start afresh when 0.14 wrote the record. It holds
  the pending reason, the last incident, the supervisor clock (milliseconds run since the last
  power-on, across restarts, written every 10 s), the start of the safe mode, the times of the last
  6 counted restarts, two counters, the start of the normal running without a counted restart, and
  the number and the time of the restarts that are spaced out instead of counted (a held server, the
  cable tried again). No NVS, no file.
- **The boot-loop guard.** Each boot logs `supervisor: boot after <cause>, <n> restarts in the last
  hour, <m> in the last day` (plus `, safe mode` or `, bare safe mode`). With 3 counted restarts
  within the last 60 minutes of the supervisor clock, or 6 within 24 hours, the box enters the safe
  mode and logs `supervisor: safe mode: the engine stays stopped, the API and updates stay up;
  retried in <t>`. A crash in the safe mode does not end it; 3 counted restarts since it began make
  it the **bare safe mode**, where the home's files are not even read.
- **The safe mode.** The console, the update thread, the Wi-Fi station and the server run as usual;
  the engine thread does not start (no radio reset, no loop, no saver, no boot marker, no pairing,
  no recipe: the `script` thread is not started, and the `api` thread carries the requests that change something with the safe mode's answers). The home is loaded (on a `safe-home` thread whose 24 KB stack is in internal RAM, as
  the engine thread's, logged `safe-home: thread stack <n> of 24576 bytes never used` by the job thread) and served, so one can log in, look for a release and install an update; a home that
  cannot be loaded is replaced in RAM by an empty one (logged), and the stored files are never
  touched but `sowel.json` after a detach or a pairing (D129). Every request that is not a `GET` is refused with 503 but the account's, the update's, the release check's (`POST /api/v1/system/version/check`),
  the restart's (`POST /api/v1/system/restart`, D79), a script recipe's uninstall (`POST /api/v1/plugins/:id/uninstall`) and the link with Sowel's (the detach, the pairing code and the pairing, D129; `sowel.json` is written before the answer, as in normal mode);
  no installed script recipe is loaded (each is shown `refused`, `Safe mode: not loaded`);
  a restore and a factory reset need the presence a power-on gives, so they are refused too: the
  restart and the update are the ways out over the network (a restart asked for clears the safe
  mode), otherwise a USB flash or a power-on. The first-password
  setup follows the reset reason as always, so a safe mode never opens it. The safe mode is
  retried: after 1 hour the first time, 4 hours the second, 24 hours from the
  third on (counted since the power-on, or since the box last ran 24 hours in normal mode with no
  counted restart, which other restarts do not interrupt), the box restarts once with the cause `safe-mode-retry`, the restart times cleared; a
  fault that persists brings the safe mode back after 3 more restarts. A power-on or a restart
  asked also ends it.
- **Restarts asked.** Before each restart Solite asks for on purpose, the firmware writes `asked`:
  the next boot counts nothing and ends a safe mode.
- **Panics.** A panic aborts (the target's strategy); ESP-IDF prints the panic and restarts the
  chip, and the next boot reads the reset reason `panic` and counts it. Nothing catches a panic.
- **The watchdog.** The engine thread and the `saver` thread are each subscribed to the task
  watchdog, whose timeout is 20 seconds and which restarts the chip (the other threads are watched
  by counters, see "The other threads"). The engine feeds its own at every read of the radio's
  serial link (every 50 ms at most, so every radio wait), at each turn of its loop and before each
  step of the radio's restart ladder; the `saver` thread feeds its own at each tick and before each
  file it writes, and leaves the watchdog before it ends. The longest known block of the engine's
  loop is no longer a flash write (the saves are on their own thread, unless it could not start); a write that hangs on the
  `saver` thread for more than 20 s restarts the chip (`watchdog`). The two idle tasks stay watched
  with the same timeout and restart the chip too.
- **The other threads** (spec 081). The `script`, `api` and `recipe` threads, the `live` thread and the
  four HTTP workers each keep a liveness counter (bumped when a job ends or a loop turns) and a
  count of the work waiting for them (the units waiting for the `script` thread: recipe writes,
  settles, events, a load; the requests waiting for the `api` or recipe thread, the
  connected live clients, the worker slots taken). The supervisor's one-second tick declares a
  thread stuck when its counter has not moved for its limit while work waits: 300 ticks for
  `script` and for `api`, 900 for `recipe`, 120 for `live` and for the workers (work waits for the workers only
  when all four slots are taken). The limits are counted in ticks, so a late tick counts once; a
  thread with no work waiting is never stuck, however long it is silent. When two are stuck the
  first of `script`, `api`, `recipe`, `live`, `workers` is named; the workers are not counted while the
  `api`, `script` or recipe thread has work waiting and is still (a hung `api` thread blocks the workers
  that wait for it, which must read `api-stuck`; a worker waiting for a hung `script` thread answers 503 after 5 s, or waits for the
  `script-stuck` restart once its write was taken). The restart is the last rung's: the log line `supervisor: <thread> stuck: no
  progress for <n> s with <w> waiting` (for the server: `supervisor: server stuck: <f> health
  calls failed, <s> s of silence`), the reason in the RTC record, `supervisor: restarting the
  box after <reason>: <detail>`, no save first (the stuck thread may hold the home's lock); a stop
  asked by an update or the console wins, and the watch says nothing more once it has named a
  thread. The `live` thread sends each frame on the server's task and waits for it, so
  a held server makes it still too: while the server is stuck by its own rule the server is named,
  and when a health call only failed since the thread stopped moving, its limit is 420 ticks in
  place of 120 and the restart's reason is `server-stuck` (the log line names the `live` thread). The `ota` thread (which hosts the tick), the console, `pair-watch` and the short job
  threads are not watched.
- **The health call** (spec 081). Once the HTTP server runs, in normal and in safe mode, a `health`
  thread calls the box's own `GET /api/v1/health` over `127.0.0.1` every 30 seconds (connect,
  write and read timeouts of 5 s, the socket closed after each call). Any status line is a
  success (a 503 too: the server answered); a refused connection, a timeout or no status line is a
  failure; a socket that cannot be made (none free) is neither, and is not counted. The server is
  declared stuck (`server-stuck`) after 4 consecutive failures (about 2 minutes) or when no call has
  ended for 120 ticks, but only once a call has succeeded since the boot: a loopback that never
  answered logs `health: loopback unreachable` once and restarts nothing.
- **A server held from the network.** `server-stuck` and `workers-stuck` restart the box, and what
  bounds them is time, not the safe mode: after the first restart the next one comes at least 10
  minutes later, then 1 hour, then 4 hours each (the two reasons together; a day without one
  starts again), 8 restarts in 24 hours of an attack that never ends. While a restart waits the box
  logs once `supervisor: <what is stuck>; no restart for <n> min, the automations keep running`:
  the engine, its recipes and the radio run on, only the interface does not answer, and the other
  threads stay watched. In a safe mode, where no automation runs, every wait is 10 minutes and the
  line ends at `<n> min`.
- **The test hooks** (spec 081, a build feature). An image built with the feature `watch-hooks`
  (USB flash only, `box.sh flash --image radio --hooks`, never a release or an update; the release scripts and the CI workflow never name
  it) serves `POST /api/v1/test/hang/<thread>` (`script`, `api`, `recipe`, `live`, `workers` or `server`),
  administrator only, answering 202: the thread parks at its next job. Without the feature the
  route does not exist (404).
- **The status.** `GET /api/v1/system/supervisor`, behind the token, answers 200 `{"mode":
  "normal"|"safe"|"safe-bare", "bootCause": "<reason>"|"power-on", "lastIncident":
  "<reason>"|null, "restartsLastHour": <n>, "restartsLastDay": <n>}`; `lastIncident` is the last
  reason other than `asked`, `safe-mode-retry` and `cable-lost` since the power-on. Another method: 405. The
  host program answers the default (`normal`, `power-on`, `null`, 0, 0), or the mode `--force-safe-mode` names (then `panic`, `panic`, 3, 3). A deviation from Sowel,
  which has no supervisor (decision D58).
- **Not supervised.** The host program (it has no restart of its own), the image QEMU runs and the
  box's image without the radio: only the radio image is.

### Publishing a release

A release is made by the CI from a tag, and by `scripts/release.sh` (which the CI runs) on the Mac.
The steps a maintainer follows are in `docs/release.md` (the `/solite-release` skill points there).

1. **Key, once.** `cargo run -p solite-host -- --update-keygen <file>` writes a new signing key
   (32 random bytes, as 64 hex characters and a newline) to `<file>`, created new with mode `0600`,
   and prints `public key: <64 hex>`. It refuses an existing file and a path inside a git working
   tree (a `.git` in the file's folder or above), exit 2 with the reason. Keep the file outside the
   repository, offline (an encrypted volume or a password manager), and back it up: a lost key
   means a box can only be updated by a USB flash. `*.update-key` and `*.sup` are ignored by git.
   The public key is committed as `release/update-key.pub`; the private key is the secret
   `SOLITE_UPDATE_KEY` of the GitHub environment `release` (deployment rule: tags `v*` only).
2. **Tag.** A tag `vX.Y.Z` on the merge commit of `main` starts `.github/workflows/release.yml`.
   Its `firmware` job (no environment, no secret, `contents: read`) refuses a missing
   `release/update-key.pub`, a tagged commit that is not on `main` and one whose CI did not pass
   (`scripts/release-verdict.sh`, with `actions: read`: of the runs of `ci.yml` on the commit, a
   pull request's aside, the newest that ended in success or failure must be a success; none is a
   refusal too) before its build, then runs
   `sh scripts/release.sh X.Y.Z --build-only` and uploads `app.bin` and `flash.bin`. Its `sign` job
   (the environment `release`, `needs: firmware`) refuses (before the host is built, an
   `::error::`) an empty secret (`SOLITE_UPDATE_KEY_PREVIOUS` too when `release/update-key.bridge`
   is in the tagged tree, point 7), a missing `release/update-key.pub`, a tagged commit that is not
   on `main` and, with the same script, one whose CI did not pass; it builds the host program only (no ESP32 toolchain, no npm), downloads the artifact
   and runs `sh scripts/release.sh X.Y.Z --key-env SOLITE_UPDATE_KEY --prebuilt <folder>`. Its
   `publish` job (`needs: sign`), the only one with
   `contents: write`, makes the GitHub release (not a draft, not a pre-release; an existing release
   for the tag makes it fail: a release is never replaced). Run by hand (Run workflow), the
   workflow is a dry run: a throwaway key, the script, and only `manifest.json` and `SHA256SUMS`
   kept as an artifact; nothing is published and no secret is read (with a bridge file in the tree,
   the dry run makes a second throwaway key and a bridge file of its own and runs the bridge's
   checks with them, point 7). The concurrency group is
   `release-<event>`: a dry run never cancels a tag run, and a second tag run waits for the first.
3. **The script.** `sh scripts/release.sh <x.y.z|vx.y.z> (--key-file <path> | --key-env <NAME>)
   [--prebuilt <folder>] [--public-key-file <path>] [--out <folder>] [--notes <file>]
   [--min-version <x.y.z>] [--repo <owner/name>] [--next-key-file <path> | --next-key-env <NAME>]
   [--bridge-file <path>]`, or `sh scripts/release.sh <x.y.z> --build-only
   [--public-key-file <path>] [--out <folder>] [--notes <file>]`. It refuses (exit 2, nothing built) a version that is not `x.y.z` or that is not
   the `version` of `Cargo.toml`'s `[workspace.package]`, of `firmware/Cargo.toml` and of
   `ui/package.json`; no key option, both, a key variable that is unset or empty, or a key file
   that is missing or inside a git working tree or the output folder; a public key file
   (`release/update-key.pub` by default) that is missing or not 64 hex characters; no section
   `## <version>` in `docs/release-notes.md` (or an empty one); a non-empty output folder
   (`target/solite-release/<version>` by default); a `--min-version` that is not lower than the
   version. A probe (16 bytes signed and verified) stops a key that does not match the public key
   (exit 1) before the build. `--build-only` takes no key (a key option is refused, exit 2), makes
   every check above that needs none, builds, and writes only `app.bin` and `flash.bin` to the
   output folder (the line `release: built, not signed (--build-only)`); no probe, no signing.
   `--prebuilt <folder>` takes `app.bin` and `flash.bin` from that folder instead of building (it
   needs a key; a missing file is exit 2) and refuses (exit 1, `the prebuilt image does not carry
   <public key file>'s key`) an `app.bin` that does not hold the public key's 64 hex characters.
   The build is the radio image with `SOLITE_UPDATE_PUBLIC_KEY` set to
   the public key and `SOLITE_RECIPE_PUBLIC_KEY` to the recipe key's (`release/recipe-key.pub`; the script and the
   workflow refuse to build without that file: `release: release/recipe-key.pub is missing: make the recipe key first`, exit 2), in `firmware/target/release-radio` (never `target/radio`), checked as
   `box.sh flash --image radio` checks it, made into the application image (`esptool elf2image`,
   as `box.sh`) and a full-flash image (`esptool merge_bin`: bootloader at `0x1000`, partition
   table at `0x8000`, application at the `ota_0` offset, from `0x0` padded with `0xFF`). The
   application is signed (the line `signed: no application descriptor` is refused here) and the
   signed file is verified with `--update-verify` and the public key. The radio build, before it
   is accepted, must hold the public key's text (`grep`). The signing key is never in the
   environment of a job that builds with third-party tools (the `firmware` job has no secret, the
   `sign` job builds only the host program), and the script takes it from the environment before
   assigning any variable (`--key-env` and `--next-key-env` read it with `printenv`, then unset it,
   both keys of a bridge), so no command it
   runs inherits it; it is neither on a command line, in the output nor in the log; the staging
   folder and the log are searched for it before anything is kept. A signal (Ctrl-C) stops the
   script's whole process group (the build's children included) and removes its folders.
4. **What a release holds**, in the output folder and as the GitHub release's assets:
   `solite-<version>.sup` (the signed update file), `solite-<version>-flash.bin` (the full-flash
   image for a first USB flash, written at `0x0` after a whole erase), `SHA256SUMS` (`<sha256>`,
   two spaces, the name; sorted; `shasum -a 256 -c` reads it; not signed) and `manifest.json`;
   the folder also holds `notes.md` (the release's text on GitHub, not an asset).
5. **`manifest.json`**, at `https://github.com/<repo>/releases/latest/download/manifest.json`:
   `{"format": 1, "version", "releasedAt" (UTC, ISO 8601 to the second), "notes", "minVersion"
   (null, or `x.y.z`: a box below it goes through an intermediate release), "image": {"name",
   "size", "sha256" (of the `.sup`), "url"}}`, two spaces of indent. Solite's own JSON, not
   Sowel's (decision D63). A running box reads it (see "Updates itself from a signed file", "From a
   release").
6. **Install** from the version badge of the Version page (Update to x.y.z), or a `.sup` chosen in its
   Updates card (see "Shows the home in the browser"),
   or `POST` the `.sup` to `/api/v1/system/update` with the token. A box never flashed with Solite
   takes the full-flash image over USB (`docs/release.md`).
7. **A bridging release** rotates the signing key (D70; the steps are in `docs/release.md`). It is
   declared by the file `release/update-key.bridge` in the release's tree (`--bridge-file <path>`
   overrides the path): `version <x.y.z>` and `previous <64 hex>` once each, `#` lines and blank
   lines ignored, else `release/update-key.bridge: <reason>`. The image carries the new public key
   (`release/update-key.pub`, as always); the `.sup` is signed with the old private key
   (`--key-file` / `--key-env`), and the new private key is given too (`--next-key-file` or
   `--next-key-env`, read like the signing key, 64 hex characters), so that boxes never move to a
   key nobody holds. The script refuses, before the build and with nothing written: a bridge for
   another version (`a bridge is one release; remove the file after it`); a `previous` that is not
   64 hex characters or is the current public key; a signing key that does not match `previous`; a
   missing next key; a next key that does not match `release/update-key.pub`; a `--next-key-*`
   without a bridge file, or with `--build-only`. After signing, `--update-verify` must accept the
   `.sup` with `previous` and refuse it with the new key (else `the bridge's file verifies with the
   new key: nothing is published`); the script prints `release: key bridge: signed with
   <previous8>, the image carries <pub8>`. The manifest has no field for a bridge: a box accepts the
   bridge by its compiled (old) key and trusts the key its new image carries once it is confirmed,
   refusing the old key's files (`Invalid signature`). In `release.yml`, the `sign` job with the
   bridge file in the tagged tree needs the environment secrets `SOLITE_UPDATE_KEY_PREVIOUS` (the
   old private key) and `SOLITE_UPDATE_KEY` (the new one), read by that job only, and runs the
   script with `--key-env SOLITE_UPDATE_KEY_PREVIOUS --next-key-env SOLITE_UPDATE_KEY`; an empty
   `SOLITE_UPDATE_KEY_PREVIOUS` is an `::error::` and no release. Without the file, the command is
   the normal one. The Mac's chain test (`crates/host/tests/rotation.rs`) builds the host with two
   keys and checks that a box before the bridge refuses a file signed by the new key and the box
   after it refuses one signed by the old.

`solite-host --update-sign <image> --version <x.y.z> --key <file> --out <file>.sup` writes the file
above and prints `signed: <out>, version <x.y.z>, <bytes> bytes, key <first 8 hex>` (the bytes are
the image's). It refuses (exit 2, nothing written) an empty image or one over 5 MB, a version that
is not `x.y.z` of numbers up to 65535, a key file that is not 64 hex characters, and an existing
`<out>`. When the image is an ESP32 application image (first byte `0xE9`, magic `0xABCD5432` at
offset 32), the version of its application descriptor (offset 48, 32 bytes) must equal
`--version` (else exit 2); an image without a descriptor (the Mac demo's bytes) is signed with the
line `signed: no application descriptor, version not checked`. The core only verifies; the signing
is in the host.

`solite-host --update-verify <file> --public-key <64 hex>` checks a signed file as the box does,
without installing it: the header (as the box, with a running version of `0.0.0` and the slot's
capacity), then the image's length and SHA-256 against the header. It prints `verified: <file>,
version <x.y.z>, <n> bytes, key <first 8 hex>` (exit 0). A public key that is not 64 hex characters
or not a valid Ed25519 key, an unreadable file, a file shorter than the 128-byte header, a refused
header, an image shorter or longer than the header says, or a digest that differs: exit 2 with
`update-verify: <reason>`. One of `--update-verify` and `--public-key` without the other: usage, exit 2.

### Audits its dependencies and takes flaw reports

The released firmware is built from third-party code; Solite checks it on every run of its CI and
takes reports of a flaw privately (spec 079, D107).

- **The audit.** `sh scripts/validate.sh --only audit` runs
  `cargo-deny --manifest-path <tree> --config deny.toml --locked check` on both Rust trees
  (`Cargo.toml`, `firmware/Cargo.toml`) with the root's toolchain (`RUSTUP_TOOLCHAIN`, read from
  `rust-toolchain.toml`: the firmware's `esp` channel is not needed to read its lockfile), then `npm audit --audit-level=high` in `ui/`,
  `tools/z2m-coverage/` and `tools/e2e/` (development packages included). It stops at the first
  check that fails, with that check's exit status, and ends with `validate --only audit: OK`. It
  runs whatever the change and the other options: a docs-only pull request runs it in full.
  Without `cargo-deny` on the PATH it fails, exit 1, and prints the command that installs the
  version the CI uses. No other run of `validate.sh` includes it.
- **The policy, `deny.toml`.** Advisories of RustSec's database, read at each run: a
  vulnerability, an unmaintained or unsound crate, direct or transitive, and a yanked version are
  refused. Licences allowed: AGPL-3.0-only, MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception,
  BSD-3-Clause, ISC, Unicode-3.0, Zlib, Unlicense. A `*` version is refused (Solite's own crates
  are `publish = false`, so their path dependencies are not); two versions of one crate are shown,
  not refused. crates.io is the only source.
- **An ignored advisory** is written in `deny.toml` with its reason (a test checks each has one).
  Ignored: RUSTSEC-2026-0620 (`curve25519-dalek` 5.0.0, a wrong result in the AVX-512 backend,
  which Solite never selects; the box is Xtensa, the Mac ARM) and RUSTSEC-2026-0543 (`chrono`,
  unmaintained, a build dependency of `esp-idf-sys` that never reaches an image). An ignore no
  longer needed shows as `advisory-not-detected` in the audit's output.
- **In the CI.** The job `validate (audit)` of `ci.yml` runs on every pull request, push to `main`,
  night and manual run, with `contents: read` only and 10 minutes at most. It downloads cargo-deny
  (the version and the SHA-256 in `ci.yml`'s `DENY_VERSION` and `DENY_SHA256`) and refuses an
  archive whose SHA-256 differs. Its failure cancels no other job; a red audit blocks the merge
  like any other check, until an update or an ignore with its reason.
- **Updates.** Dependabot (`.github/dependabot.yml`) checks the two Rust trees, the three npm
  folders and the GitHub actions (the workflows and the composite action) every Monday. A version
  is proposed 14 days after its release; a security update has no such wait. For cargo and for
  npm, the minor and patch updates of all their folders come in one pull request, a major one
  alone; TypeScript's major versions are ignored (typescript-eslint refuses TypeScript 7). Every
  action update, majors included, comes in one pull request across the workflows and the composite
  action. Their commits read `chore(deps): ...` and `chore(ci): ...`.
  A test checks that every folder holding a `Cargo.lock` or a `package-lock.json` and every
  composite action is listed.
- **Pinned actions.** Every `uses:` of the workflows and of the composite action is a local action
  or `owner/repo@<commit hash> # vX.Y.Z`; a test refuses any other form, with the file and the
  line.
- **Reporting a flaw.** `SECURITY.md` names the supported version (the latest release, a fix being
  a new signed release), what is in scope, and the private channel: GitHub's private vulnerability
  reporting (the Security tab), never a public issue; an answer within 7 days and a fix or a plan
  within 30, as an indication.
- **The review.** The code-review agent checks, on every change, that outside input is bounded
  and validated, that no `unsafe` appears outside the firmware's adapters, that no secret reaches a
  log, that a new route is behind the authentication, and that a new dependency passes the audit.

### Flashes the box and brings it back

`sh scripts/box.sh <command> [--port <device>] [--baud <rate>]` works on the Dongle Max over USB,
with `esptool.py`, `espefuse.py` and `gen_esp32part.py` taken from the `PATH`, else from ESP-IDF's
Python environment in `firmware/.embuild/`. The port is `--port`, or the only USB bridge found
(none or several: exit 2 with the list); the baud rate is 921600 by default.

- `identify` (read-only) prints the chip and its revision, the MAC address, the flash size, secure
  boot and flash encryption. It stops (exit 3, `box: STOP, <reason>; nothing is written to this
  box`) on a box it cannot flash: secure boot on, flash encryption on, a chip revision below 3 or a
  flash that is not 16 MB. When the box does not answer (it is not in download mode), exit 4 and
  the manual way (hold the button while plugging the cable) is printed.
- `backup --out <folder>` reads the whole flash twice, keeps the file `dongle-max-<mac>-<date>.bin`
  outside the repository (mode 0600) and its `.sha256` only when the two reads are equal, 16 MB long
  and not one repeated byte, and prints the row for `docs/hardware.md`.
- `restore <file>` writes the backup back, after checking its size, its SHA-256 and that the MAC of
  its name is the connected box's.
- `flash --image box|sim|radio [--backup <file>]` takes the backup as an option (decision D35: the
  way back to the original firmware is Sonoff's own reflash, and the plan says so when no backup is
  given); a backup given is refused unless it is 16 MB, its name holds this box's MAC and its
  SHA-256 is in the backup table of `docs/hardware.md` with a restore date. It checks the built
  image is the one asked for
  and fits the `ota_0` slot, erases `nvs`, `otadata` and `storage` (unless `--keep-storage`, radio
  image only), writes the bootloader, the table
  of `firmware/partitions.csv` and the application, and resets the box. The bootloader it writes
  carries the app rollback (`CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE`, see "Updates itself from a
  signed file"): a box that has never been flashed with it never puts an update on probation, and an
  update over the air cannot bring it. The radio image is read
  from `firmware/target/radio`, a build without the marker `radio: uart ` is refused with the
  build command, a radio build without the embedded interface (its ELF lacks the marker
  `solite-ui `) is refused with the build command, and the box and sim images refuse a radio build; the box resets at the end and boots the new
  image, or, with `--no-reset` (`--after no_reset`), is left as it is: the first boot, and its pairing
  window, is then the one `log --image radio` captures. The write shows a progress bar for each part
  (bootloader, partition table, application) on a terminal, a line per 25 % otherwise; `restore` shows
  it too.
- `log --image box|sim|radio [--seconds <n>] [--replug] [--expect-kept]` resets the box, captures its
  serial output and checks it as `scripts/qemu.sh` checks QEMU's (banner, memory, `storage:`,
  `network:`, then `radio: none` or the `engine:` and `saves:` lines); it also fails on `psram none`,
  a panic or a boot loop, on `storage: cannot mount` (printing the way out of the kept partition, before
  the missing-line check), and with `--expect-kept` on `storage: formatted`. `--from-file <log>`
  checks a captured log, `--raw` captures without checks. With `--image radio` it captures 300
  seconds by default and shows the serial output as it comes; it checks the banner, `memory:`,
  `storage:` and `network:` lines, then `radio: uart`, `ezsp:`, a `network: formed|resumed` line,
  `pairing: open for` or `pairing: not opened`, and the `serial:` and `heap:` lines; it fails on
  `no answer at any baud rate`, `radio: stopped after`, `pairing: failed:` (named), `task_wdt`, a
  panic, a second banner (a reboot), `wifi: settings refused` (named) and a `heap:` internal minimum
  below 64 KB. Its `network:` line is `network: wifi (setting <s>...)` or `network: ethernet (setting
  <s>...)`, without `no link started`; after it, on Wi-Fi a `wifi:` line (none is required on an
  Ethernet boot, whose `ethernet:` lines come with the cable), and, once `wifi: connected` or
  `ethernet: address` shows, a `serving: http://` line; it prints the last `wifi:`, `ethernet:`,
  `clock:`, `serving:` and `memory-network:` lines. A box with no Wi-Fi settings passes (it opens its setup hotspot, whose
  `wifi-setup:` lines are not failures: every command that opens the serial port resets the box as a
  power-on). The box and sim images' checks
  still require `no link started`.
- `flash --image radio --keep-storage` erases `nvs` and `otadata` only and keeps
  `storage` (the home, the network's backup and the Wi-Fi settings); its plan says `keep storage
  (the home, the network's backup and the Wi-Fi settings)`, then `WARNING: keep it only over a radio
  image: a sim image's /data is a test home`, and the radio image's warning about the
  erase of `zigbee.json` is not printed. Without it, the plan is as above and the warning ends
  `(use --keep-storage to keep them)`. With `--image box` or `sim` it is refused (`--keep-storage is
  for the radio image: the sim image seeds /data`, exit 2). Before anything is erased it reads the
  box's partition table (0x8000, 0xC00 bytes) and compares it with the image's, the 0xFF padding
  ignored; when they differ, or the table cannot be read, it refuses and writes nothing
  (`--keep-storage needs the box's partition table; this image changes it: move the box with
  docs/release.md, "Moving a box to the 5 MB slots"`, exit 1): the kept data would sit at the wrong
  place on the new table. `--table-change-ok` (with `--keep-storage` only; alone it is exit 2) skips
  that check and says so on standard error: the recovery for a box whose table cannot be read. The box
  session's flash step uses `--keep-storage`, so a box still on the old table is refused there with
  that message. The radio image's plan also prints
  `the box drives this radio's network itself: never start a Mac host with this network's backup on
  another radio while the box runs`: one network, one coordinator at a time. The same holds for a
  full backup (see "Backs up and restores the whole box"): never restore one onto a second box
  while the first one still runs.
- A box can also be given its network from a phone, through its setup hotspot, within 10 minutes of
  a power-on (see "Joins Wi-Fi from a phone"), except an installed box on `auto` with no stored
  Wi-Fi, which opens none: `wifi` is its way from the cable to Wi-Fi.
- `wifi [--forget]` asks on the terminal (`/dev/tty`, never standard input; no terminal: `box: no
  terminal to ask for the Wi-Fi settings, nothing done`, exit 1) for the network's name (shown as
  typed) and its password (echo off, restored on any exit, Ctrl-C included, nothing sent then). It
  opens the serial port, which resets the box (the DTR and RTS lines of the USB-serial chip), waits
  for the console's `console: ready` line (12 s at most), sends one line, `wifi-set <JSON>`, to the
  firmware's serial console, and reads the answer: `wifi: settings saved` (the box then saves its files and restarts) then, within 60 s, `wifi: connected, address <IPv4>`
  (printed as `box: Wi-Fi connected, address <IPv4>, name <host name>; open http://<IPv4>/`, exit
  0, else the last `wifi:` line and exit 1); `wifi: settings refused (<reason>)` (printed, exit 1);
  no answer within 15 s: `box: no answer from Solite's console on <port>: is the radio image
  running?`, exit 4 (an image without the console, such as the box's original firmware, answers
  nothing and nothing changes on the box). The JSON is built from the two lines read on standard
  input: the password is never in a process list, a file, a log or the output; the name is not
  printed either. `wifi --forget` sends `wifi-forget` and reads `wifi: settings removed` (exit 0, or
  exit 4 with no answer).
- `pair` opens the serial port (which resets the box), waits for `console: ready` as `wifi` does,
  sends the line `pair` and reads the answer within 15 s: `pairing: open for 180 s` (printed as
  `box: pairing is open (open for 180 s): put the device in pairing mode now`, exit 0);
  `pairing: failed: <reason>` (printed, exit 1); the console's `pairing: asked from the console`
  with no window after it: `box: the console took the line but the engine opened no pairing window
  within 15 s: is the radio running?`, exit 1; no answer: the message of `wifi`, exit 4. It asks
  nothing and needs no backup: it writes nothing to the flash but the boot marker of the reset it
  causes.
- `saves [--budget <n>] [--no-flush] [-- <command> [<args>]]` runs one test on the box with its saves
  held, in one session of the serial port (opening the port resets the box, so a hold and its
  flush are never sent in two sessions): it opens the port, keeps every line read from then on in
  a log under `$TMPDIR/solite-box/` (path printed), waits for `console: ready`, sends `saves hold`
  and reads `saves: held` within 15 s (none: the message of `wifi`, exit 4), waits for
  `serving: http://<address>/` (60 s; none: `box: the box serves nothing within 60 s: the command is
  not run, the saves stay held until the next restart`, exit 1) and prints `box: saves held;
  serving at http://<address>/`. It then runs the command with `SOLITE_BOX_ADDRESS=<address>`, or,
  without one, asks on the terminal `box: saves held: run the test, then press Enter to flush`
  (neither a command nor a terminal: `box: saves needs a command after -- or a terminal`, exit 2,
  the port never opened). Then it sends `saves flush` and reads `saves: flushed, <k> files written`
  within 30 s (printed `box: saves flushed (<k> files written)`; only `saves: flush asked`: `box:
  the console took the line but the engine flushed nothing within 30 s: is the engine running, and
  the clock set?`, exit 1); with `--no-flush` it sends nothing and prints `box: saves still held:
  the changes stay in RAM and are lost at the next restart`. It prints the last `flash:` count of
  the session, `box: flash: <m> writes since boot` (0 when none), and with `--budget <n>` fails
  when `m > n` (`box: flash: <m> writes since boot, over the budget of <n>`, exit 1). A second
  `console: ready` after the hold (the box restarted) gives `box: the box restarted during the
  session: the hold was lost and the count is not the session's`, exit 1, no flush. A command that
  fails, or cannot start (`box: cannot run the command: <reason>`, exit 127), still gets the flush
  and the count, then `box: the command failed (exit <c>)`, exit 1; the command runs from the
  caller's folder. Ctrl-C at the terminal (or a SIGTERM to its Python helper), from the hold on,
  stops the command, sends the flush and exits 130; a SIGTERM to `box.sh` alone ends the script,
  and its helper still flushes once the command ends.
- `log --budget <n>` (any image, from the port or `--from-file`), after the log's checks, prints
  the last `flash:` line (`flash: 0 writes since boot` when there is none) and fails (exit 1, the
  message of `saves`) when its count is over `n`; a `--budget` that is not a whole number is a
  usage error (exit 2).
- `backup`, `restore` and `flash` print what they will do; `backup` and `restore` then ask, on the
  terminal (never on standard input), for the last 6 hex digits of the box's MAC address; anything
  else, or no terminal, writes nothing. `flash` asks nothing beyond the command itself (D35).
  `--dry-run` prints the plan only. No command writes an eFuse.
- Only `firmware/src/radio_uart.rs` names GPIO12 and GPIO15 (the radio's bootloader and reset
  lines, both strapping pins of the ESP32), GPIO13 and GPIO17 (the UART): a test checks it. The box
  and measuring images leave the radio untouched.

#### Runs a box session in one command

`sh scripts/box-session.sh [--yes-flash --backup <file>] [--factory-reset] [--with-gestures]
[--port <device>] [--address <address>[:<port>]]` runs, in one pass and with no prompt between the
steps, every check of the roadmap's "Tests to run with the box in hand" that needs no hand gesture,
through `box.sh` (decision D55). `--yes-flash` is the user's yes of decision D6 for that run: typed
by the user in their terminal (refused when `/dev/tty` cannot be opened: `box-session: --yes-flash
is typed by the user in a terminal`, exit 2), never added by an agent; it needs `--backup <file>`
(or `SOLITE_BOX_BACKUP`), passed to `box.sh flash`, which checks it (missing: exit 2, nothing run).
Without it nothing is flashed and nothing is written through the API: preflight, the image size,
`identify` and the boot log only, every other step `skipped (needs --yes-flash)`.

- **Steps** <!-- check-docs: allow -->, in a fixed order: P1 preflight (it warns when the working tree has changes under
  `crates/` or `firmware/`); P2 an update key made with `--update-keygen` in the run folder; P3 the
  radio image built with that key (and with the recipe key's public half when `release/recipe-key.pub` exists); P4 a next version (patch + 1) and a rollback image (patch + 2,
  panics at start) built in a copy of `HEAD` outside the repository, signed, and a copy with one
  signature byte flipped; P5 the radio image's size against the `ota_0` slot; B1 `identify`; B2
  `box.sh flash --image radio --keep-storage --backup <file>` (`storage` is never erased); B3
  `box.sh log --image radio --budget 1` with the internal RAM free and largest block, the PSRAM
  free, the internal minimum and the storage used, read from the serial log; B4 the
  authentication checks inside `box.sh saves --budget 3`; B5 the second boot (`network: resumed`,
  one banner, no token in the serial log); B6 `measure-api.sh` inside `saves --budget 5`; B7 the
  home checks inside `saves --budget 4`; B8 the update checks, outside `saves` (the box restarts);
  B9 `box.sh log --raw --seconds 300 --budget 1` and its `heap:` line; B10 the factory reset inside
  `saves --budget 7`, only with `--factory-reset` (it erases the home); B11 the script group: when `motion-light` is not installed it uploads the signed file given by
  `--recipe-file <file.srs>` (else the group is `skipped (not installed: --recipe-file)`, and so
  is its serial-lines check); it then takes the garage's own enabled `motion-light` instance
  (`skipped` without one) and checks it by a wave: the light on within 10 s, then off within the
  instance's timeout plus 30 s (an unreadable timeout, as "1h30m", skips the off check with a
  line); nothing of the home is copied, changed or deleted; at the group's end the recipe is kept
  while an instance of it exists on the box (the garage's own), and only an upload that no
  instance uses is uninstalled again. A step whose dependency failed is
  `skipped (after <id> <outcome>)`.
- **The checks**: authentication (status, setup or login, one login timed, at most 2 s, 401
  without a token, `/ws` closed 4001 without a token and live with it, the pairing route behind the
  token, the 429 of the 11th attempt in a minute); home (the full backup exported, and its restore with a wrong password refused (400, nothing
  changed), the
  location and time zone set from `SOLITE_HOME_LATITUDE`, `SOLITE_HOME_LONGITUDE` and
  `SOLITE_HOME_TIMEZONE` and read back, the sun times after the clock is set, `GET
  /api/v1/system/timezone`, the devices' dates and status, and on the box the 5th request `Busy`
  and a client that stops reading; then every list the interface's pages read, the dashboard's
  widgets first, each answered 200, and on the box the `http stack` of the next `heap:` line at
  least 2 KB unused, no stack overflow in the serial log); update (401 without a token, a flipped signature refused, the
  next version installed and running within 180 s with the settings kept, confirmed after 75 s, the
  rollback image installed and rolled back after a restart is proven); reset (204, setup required,
  setup again). Every group closes, as soon as it holds a token, the pairing window that each power-on boot
  opens, so no device joins during a counted step.
- **Stops**: `identify` refusing the box, a failed flash, a failed boot after it, a failed rollback
  (the report names the way back, a USB flash) or a `saves` over its budget stop the box steps:
  the later ones are `skipped (stopped after <id>)`. No step is repeated.
- **Secrets**: the password is `SOLITE_PASSWORD`, else the password file (`$SOLITE_PASSWORD_FILE`,
  by default `$HOME/.config/solite/box-password`, `<run folder>/password` with `--api-only`); a box with no account is set up with a password
  generated into that file (0600, never overwritten), named on the verdict line, never printed. The
  key is removed when the run ends, however it ends.
- **Output**: one line per step, `box-session: <id> <name>: OK|KO|skipped (<reason>)`, a group's
  checks on lines of their own, then `box-session: <k> OK, <m> KO, <s> skipped; log: <path>`;
  every command's output is in `session.log` of the run folder (`$TMPDIR/solite-box-session/<date>`,
  0700, refused inside the repository). Exit 0 with no KO, 1 with one, 2 for a usage error.
- **Gestures**: twelve checks that need a person (a power cut, a hand in front of the sensor, the
  access point off, the relay unplugged, the browser, an unplug during an update, a colour bulb,
  the setup hotspot joined from a phone)
  are `skipped (needs a person: <what>)`, or, with `--with-gestures`, asked one by one on the
  terminal after the automatic steps (`y` OK, `n` KO, `s` skipped).
- `--api-only <address>[:<port>]` runs the same groups and `measure-api.sh` against the Mac host's
  `--serve`, with no box and no firmware build (the host program makes the key and signs 16 bytes
  for the refused signature); the box-only checks are `skipped (box only)`. Only `127.0.0.1`,
  `localhost` and `::1` are accepted (`box-session: --api-only is for the Mac host (127.0.0.1,
  localhost, ::1): <address> refused`, exit 2).

`sh scripts/validate.sh` prints, after the firmware builds, each image's size and its share of the
5 MB `ota_0` slot (`<image>: <n> KB, <p> % of the 5120 KB ota_0 slot`), with `WARNING: above 75 %
of the slot` past three quarters, and fails when an image passes the ceiling of 90 % of the slot
(the line ends with `ERROR: above the 90 % ceiling of the slot`); `scripts/release.sh` prints a warning on standard error when the radio image passes 4,194,304 bytes (`boxes on the old 4 MB table refuse this release: move them first`); the box session's step P5 is KO
then, and `scripts/release.sh` refuses to sign such an image.

### Measures the coverage of Zigbee2MQTT's definitions

A tool on the Mac, `tools/z2m-coverage` (`npm run report` in its folder), loads the pinned version
of Zigbee2MQTT's device library (`zigbee-herdsman-converters`) and writes
`tools/z2m-coverage/report.md`. For each leading Zigbee brand (Philips Hue, IKEA, Aqara, Tuya and
its white labels, Sonoff, Schneider Electric, Legrand and others), the report gives:

- the share of definitions the box can reuse by export: **declarative** (data and calls to the
  library's shared code) and **Tuya tables** (datapoint tables read by the shared Tuya
  interpreter);
- the share that needs code: **brand code** (a manufacturer's library file) or **device code**
  (written in the device's own file), and among it the share whose code only binds the device and
  sets up its reporting;
- the share a generic reading of the standard Zigbee clusters handles (temperature, humidity,
  on/off, level, colour, occupancy, alarms, battery, covers, thermostat, metering), in full, or
  for its main function with only the manufacturer's extras missed;
- the number of shared functions of the library the box needs to cover the brand.

It also gives totals, the line of a few devices of interest (the Sonoff SNZB-02 among them), and
how the measure is made and what it cannot see. Nothing of the tool runs in the box.

### Stays within a memory budget

The engine stays under 300 KB on the Mac for a realistic home (50 devices, 10 zones, 50 equipments, 3
recipe instances with full logs, a live client with a full queue, the largest answer in flight).
In the emulated ESP32 it stays under 350 KB for the realistic home with the fixture scenario
playing on the simulated radio inside the image (no network, no HTTP client, logs as the scenario
fills them). The same image pulls a release from an in-memory fetch adapter on a thread of 20 KB
and must leave 8 KB of that stack unused, the room for the TLS handshake the box runs. Script
recipes have a ceiling of their own, 732 KB for the scripts (the runtime's `SHARED_MEMORY_LIMIT`, 8 recipes of at most 224 KB each, their instances' bookkeeping and the heap's block headers included), counted beside the
engine's in both the realistic home and the worst case. It stays
under 1056 KB (1 MiB and the 32 KB of Sowel's live seat, D129) with every bound of the core at its maximum (64 devices of 8 data, 5 energy meters
and `energy.json` at its largest, the history's 32 places and closed hour full, the saver's passes (a stop's write of the directory and two hours, a day's close) and the largest answers served, all with the clients alive (spec 116, about 3.6 KB in RAM, about 18 KB for a pass), 32 zones, 64
equipments of 8 bindings and 8192 bytes of Sowel's optional equipment fields, 16 recipe instances of 16 lights and 16 buttons, 4 page live clients with
full queues and Sowel's with its 32 KB queue full, the orders queues full). Both are checked by tests on the Mac, whose 64-bit figures
are upper estimates of the ESP32's; a test fails when a bound is added to the core without being
counted in the worst case. The tooling measures the engine's figures on the Dongle Max with the
measuring image; they are written in `docs/memory-budget.md`, "On the box". The recipe jobs
(a download and its checks, a write, a removal) run on the `recipe` thread of 20 KB of internal RAM,
made once at start, one job at a time, and an install is admitted only when the PSRAM and the largest internal block leave
the reserves of "Runs script recipes". The radio image logs
its own `heap:` line (the minimums since boot, the largest free block of each memory, the
fragmentation's indicator, the engine stack's and the workers' stack's high-water marks) and, once, `memory-network:` (a snapshot with the server idle, for information),
and `box.sh
log --image radio` fails when its internal RAM minimum is below the 64 KB reserve.
The setup hotspot adds 9 to 13 KB of internal RAM while it is open, and up to 10 KB more for a
moment at a scan, all returned when it closes: the lowest is estimated at 65 to 75 KB, and about 61 KB
during the 2 minutes after a join if the home's page loads then (estimates until the box measures
them; `docs/memory-budget.md`).
`docs/memory-budget.md` has a row for the internal RAM with Wi-Fi up (the `memory-network:`
snapshot measured on the box; the network's cost as a difference of two `heap:` minima and the
projection for the realistic home are not computed) and one for the 17 requests' time on the box,
not measured (it needs a relay paired). The firmware is built for size (link-time optimisation
across all its crates, Rust's standard library without its backtrace symbolizer, ESP-IDF's
assertions without their text), and every image must stay under 90 % of its 5 MB slot, so an update always fits;
`docs/memory-budget.md` keeps the radio image's size and what takes it. `docs/memory-budget.md` also has the time the engine holds the home lock for one batch of
measures, measured on the Mac. It shares the box's 2 MB
of PSRAM and its internal RAM item by item, and `docs/hardware.md` is the sheet of the Dongle Max's
wiring and its risks.

No recipe is built in (`motion-light` is a script recipe, installed from
the catalogue or a file); the host keeps the devices,
zones, equipments, recipe instances, the account and the network backup, makes and restores the full backup, serves Sowel's device, zone,
equipment and recipe API, its live events and the interface (above), executes equipment orders, runs the recipe instances,
and talks to the radio to identify it, start its network, pair devices and receive their
measures; the firmware's radio image does the same over the serial link and serves the API, the
live events and the interface over Wi-Fi, behind the home's password.

## History

| Spec | Change |
| ---- | ------ |
| 001 | Walking skeleton: the tool starts and shows its name |
| 002 | Measures the coverage of Zigbee2MQTT's definitions for the leading brands |
| 003 | The firmware shows its free memory and boots in QEMU on the Mac |
| 004 | The host identifies the Dongle Max's radio over TCP (ASH, EZSP) |
| 005 | The radio runs a Zigbee network; the host pairs a device and shows what it is |
| 006 | The host sets up reporting and shows the measures of the standard clusters (`--listen`) |
| 007 | A simulated radio and devices play scenario files (`--sim`) |
| 008 | Devices kept in Sowel's format and served by Sowel's device API (`--serve`) |
| 009 | Alarm sensors enrolled; their motion, contact, leak or smoke becomes device data |
| 010 | Zones, equipments and zone aggregation, with Sowel's routes |
| 011 | Equipment orders sent to the Zigbee devices (`POST .../orders/:alias`) |
| 012 | The `motion-light` recipe, with Sowel's recipe routes |
| 013 | Live events on Sowel's WebSocket (`/ws`) |
| 014 | The interface: the rooms and their equipments, live, served by the host |
| 015 | The Dongle Max's hardware sheet, the memory budget and its worst-case test, the partition table and memory placement, the network choice at boot |
| 016 | The engine's loop and saver in the core, run by the firmware on its data partition with the simulated radio under QEMU, memory measured |
| 017 | Pairing while serving, from the API and the interface's devices page: new devices appear live and named |
| 018 | Rooms and equipments made from the interface: the Topology and Equipments pages, Sowel's forms |
| 019 | The Administration section (Devices, Equipments, Topology, Discovery per integration); a device has no room; equipments made from a device's row, bound as Sowel's interface binds |
| 020 | `scripts/box.sh` identifies the Dongle Max, saves and restores its original firmware, flashes Solite's images with the user's typed confirmation and checks their boot log; the measuring image times the saves on the box |
| 021 | The firmware's radio image drives the radio over the serial link, runs the engine on the box, and pairs a device at boot |
| 022 | The rules for serving on the local network in the core, the interface packed for the flash, the scripts on an address, the 33 requests measured |
| 023 | The radio image joins Wi-Fi and serves Sowel's API, its live events and the interface from its flash |
| 024 | Recipes from a room's page (list, form from the slots, enable and disable, journal, settings, delete); a recipe settles when what it uses changes |
| 025 | Saves held and flushed from the serial console and `box.sh saves`, every flash write counted and checked against a budget, a burst of definition changes written once |
| 026 | The home's settings (location, time zone, sun offsets) and the sun times on the root zone, so "Inactive during day" works; a Settings page; export and import of the settings and zones |
| 027 | The Sowel contract checked (snapshot, subset and deviations); 31 of Sowel's equipment types and optional equipment fields; `light_color`; a paired device's type and bindings proposed in the core; `GET /api/v1/system/timezone` |
| 028 | Core fixes: the dates of a device taken before the clock is set move by its jump; a motion-light button without an `action` binding leaves the settings instead of disabling the recipe; a running motion-light follows its zone's motion sensors as they change |
| 029 | A password at commissioning, confirmed at the box: one account, Sowel's `/auth` routes and bearer token on every route and on `/ws`, the box's pairing route behind the token, a factory reset |
| 031 | The colour cluster: a colour bulb's colour temperature and colour read, its colour orders sent, proposed as `light_color`; a simulated colour bulb |
| 032 | Signed updates: a signed update file streamed into the inactive slot, a probation with automatic rollback, `--update-keygen` and `--update-sign`, a Firmware update card |
| 035 | The full backup: one password-protected file with the home, the Zigbee network and the Wi-Fi settings, streamed both ways, checked whole before a restore replaces the home at the next start; the radio forms the restored network; a Backup card |
| 036 | The supervised engine: the box restarts when its engine ends on an error, with the reason kept in RTC memory; a boot-loop guard and a safe mode that keeps the API and updates up; the engine on the task watchdog; `GET /api/v1/system/supervisor` |
| 038 | Release publication: `scripts/release.sh` and `.github/workflows/release.yml` make a signed release from a tag (the `.sup`, a full-flash image, `SHA256SUMS`, `manifest.json`); `solite-host --update-verify`; the key's custody in `docs/release.md` |
| 041 | Script recipes: recipes in JavaScript, in Sowel's script-recipe format, run by QuickJS on the host and the box, reaching only their slots; `motion-light-script`; `--recipe-script`; bounds, a failing script recipe stopped then restarted; the cost measured on the Mac, in QEMU and on the box |
| 042 | Script recipes installed, updated and removed without a new firmware: a signed `.srs` file (the recipe key), a catalogue, admission by memory, a Resources card and a Plugins page; the script leaves the radio image |
| 043 | A Restart button and route (`POST /api/v1/system/restart`, allowed in safe mode, refused during a probation, 501 on the host); the update's probation confirms an image only with its PSRAM and logs why it is not healthy; the OTA thread starts without PSRAM |
| 044 | Tighter bounds: 8 data a device, 8 data and 8 order bindings an equipment, 20 log lines a recipe instance; a home stored with the old bounds is cut at load, logged once |
| 046 | The native `motion-light` recipe removed: no recipe is built in, `motion-light` is Sowel's 1.1.2 as a script recipe (Sowel's id, info and validation texts, at most 4 instances since spec 053), the memory ceilings measure scripts, the Mac launchers pass `--recipe-script` |
| 067 | The last 24 hours of the numeric data: 8 series of half-hour means in RAM, Sowel's three `/history` read routes, a sparkline on the equipment page (replaced by 116) |
| 068 | Settings as Sowel's: two tabs (General, System), the version badge, the update pill and dot, the update overlay, the Resources as four bars, the Backup on its own page |
| 073 | The menu, Administration and Settings as Sowel's v1.92.0: Home and Modes on top, Administration in captioned groups (Property, Connections, System), the Settings page and its tabs replaced by the pages Property, Sowel, Version, Resources and Backup, the update dot on Version and the Administration title, old `#/settings` links redirected |
| 075 | The dashboard as Sowel's: the home page's grid of equipment and zone tiles with their controls, its edit mode, Sowel's `/dashboard/widgets` routes, the widgets in `dashboard-widgets.json` never held in RAM; the zone orders allowed while attached |
| 077 | Local users as Sowel's: up to 8 accounts (the first in `auth.json`, the others in `users.json`, never held in RAM), the admin and standard roles with Sowel's allow-list, the `/users` and `/me` routes, the Users page and My account, what a standard user sees |
| 078 | The language picker as Sowel's: My account's Preferences card (language, theme), the language kept in the account and applied at login in any browser, the theme kept in the browser, `theme` accepted and ignored by `PUT /me/preferences` |
| 100 | The link with Sowel, increment 110a: attached, the box's interface stays editable (no read-only rule, no banner), Sowel's token has a standard session's rights plus its own detach instead of an administrator's, and the card shows the page's address with the pairing code |
| 103 | The Sowel link card redone: the box's IPv4 address first (read on the request's socket) with its name under it and Copy buttons, a time-left bar, the attached card's Connexion line, a one-sentence detach confirmation; « Solite » for « boîtier » / « box » in the interface |
| 109 | Ethernet: the cable tested at boot (`auto`), Ethernet started for a cable or the choice `ethernet` with DHCP and the box's one name, a first install by cable with no Wi-Fi step, `solite.local` beside `solite-<6 hex>.local`, a lost cable restarting the box on Wi-Fi once per power-on, the active link in the Resources card |
| 112 | The box's health over time: 48 half hours of its memories, lock wait and link in RAM, 30 day summaries in `health.json` written once a day, `GET /system/health` and the "Health over time" card with its verdict and its table |
| 113 | One "Resources" card on the Resources page in place of the Resources and Health over time cards: the lines over time with the memories in % used, a worst figure under each, the Recipes and Storage bars, Daily details and Recipe details, one badge |
| 114 | The box still hears its devices: the radio's last message and messages per hour in `GET /system/resources` (`radio`), the Zigbee line and the silence in the Resources card's badge, the Devices list's "Last seen" column |
| 117 | The category alone decides what a room averages; the owner says what a sensor measures |
| 120 | The Sowel drift seen within a day (the `Sowel contract` workflow); the catalogue held to Sowel's category table; the Sowel types and fields left out |
