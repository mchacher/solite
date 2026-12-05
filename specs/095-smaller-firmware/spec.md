# Spec 095: A smaller firmware

## Context

Roadmap row "A smaller firmware" (Next, first in line by the user's choice of 2026-12-01). The
box's program, the radio image (the one `scripts/box.sh flash` writes, `scripts/release.sh`
signs and an update installs), fills **83 % of its 4 MB `ota_0` slot** on `main` at `1e9fe9a`
(3,512,336 bytes, 3430 KB; the roadmap's 82 % was read a few features earlier), and each feature
adds to it. An image larger than its slot cannot be installed over the air, and a larger slot means
a new partition table, which only a USB flash of every box can write (D25). So the program must
get smaller, and stay small, before more features come.

This spec measured the image first (what takes the space), then tried each lever the roadmap names
and a few more, one build at a time, on the radio image of the same tree. The measures are in
`architecture.md`; the figures below come from them.

**What takes the space** (the radio image's linker map, before; KB of the loaded sections,
before identical strings are merged, so the shares are approximate and add up to more than the
image):

| Part | KB | Share |
| ---- | -- | ----- |
| The core (`solite-core`, Rust) | about 1,125 | 31 % |
| The firmware's own Rust code (`firmware/src`) | about 480 | 13 % |
| QuickJS and `rquickjs` (script recipes) | about 393 | 11 % |
| Wi-Fi (Espressif's prebuilt libraries: `net80211`, `pp`, `wpa_supplicant`, `phy`) | about 329 | 9 % |
| Rust's `std`, `core`, `alloc`, the panic backtrace's symbolizer, `compiler_builtins` | about 288 | 8 % |
| Other ESP-IDF parts (FreeRTOS, the HTTP server, FAT, flash, UART, heap, system) | about 257 | 7 % |
| Other Rust crates (`sha2`, `serde_json`, `esp-idf-svc`, `curve25519-dalek`, `crc32fast`...) | about 195 | 5 % |
| The embedded interface (gzip) | about 169 | 5 % |
| TLS (mbedTLS, the certificate bundle, `esp-tls`, the HTTP client) | about 159 | 4 % |
| lwIP and the network interface | about 106 | 3 % |
| The C library (newlib, libm) | about 88 | 2 % |

Two of the roadmap's levers are **already in place**: ESP-IDF is compiled for size
(`CONFIG_COMPILER_OPTIMIZATION_SIZE=y` is in the built `sdkconfig`: `esp-idf-sys` sets it for a
release build, so it is absent from `sdkconfig.defaults` but not unset), and ESP-IDF's debug and
verbose log strings are already left out (`CONFIG_LOG_MAXIMUM_LEVEL=3`, info). The gain is in the
Rust build: link-time optimisation, one codegen unit, and a `std` without its backtrace symbolizer.

## Goals

1. The radio image is about 434 KB smaller (83 % → 73 % of the slot) with no change the user
   or the scripts can see (366 KB, 85 % → 76 %, on the tree of 2026-12-02 once `optimize_for_size`
   was dropped after the box run: see "Found on the box"): same log lines, same API, same partition table, same speed class
   (`opt-level` stays `"s"`).
2. The image stays small: `scripts/validate.sh` fails when any firmware image passes a ceiling
   of **80 % of the slot** (3,276 KB), as the interface's first load fails above its 170 KB budget.
3. The figures are written where the image's size is already tracked (`docs/memory-budget.md`).

## Out of scope

- **`opt-level = "z"`**: measured, another 112 KB (2931 KB with the kept levers, 71 %), but it
  trades speed for size (no loop unrolling, less inlining) on paths the box already finds slow: a
  login takes 1.1 to 1.4 s of PBKDF2 (D47), the engine's `load:` maxima, the API's JSON. Not taken
  without a timing on the box; an open question for the user, and a roadmap inbox line.
- **A larger slot or a new partition table** (the roadmap's last resort, D25): not needed.
- **Shrinking the core's own code** (1.1 MB, the largest part: generics, `serde` derives):
  a measure of its own, per module, a roadmap inbox line.
- **Removing a feature to gain room** (Wi-Fi's access point, IPv6, WPA3, the certificate
  bundle): every one changes what the box does.
- The bootloader (it is not updated over the air; its size does not count against the slot).
- The rejected levers below, each with its measure and reason.

## Requirements

### R1: The Rust release build optimised across crates (`firmware/Cargo.toml`)

`[profile.release]` keeps `opt-level = "s"` and adds `lto = "fat"` and `codegen-units = 1`.
Every firmware image is built with it (the box's, the QEMU images, the measuring image, the radio
image, the release). Measured on the radio image: **−179,120 bytes (−175 KB)** alone.

### R2: Rust's standard library without its backtrace symbolizer (`firmware/.cargo/config.toml`)

`[unstable]` keeps `build-std = ["std", "panic_abort"]` and adds `build-std-features = []`.
Listing the features replaces Cargo's default ones, so `std` is built without its `backtrace`
feature: the symbolizer of a panic's backtrace (`gimli`, `addr2line`, `miniz_oxide`,
`rustc-demangle`) goes, which the box never runs (no `RUST_BACKTRACE`, no unwinder). Not
`optimize_for_size` (the smaller algorithms of `core` and `alloc`): it was in the list until the box
run of 2026-12-02, and its stable sort keeps a 4 KB buffer on the stack at every call ("Found on
the box"). A panic still prints
`panicked at <file>:<line>:<column>:` and its message (the scripts' `fw_broken` reads it).
Measured with R3, on top of R1: **−217,184 bytes (−212 KB)** with `optimize_for_size`, of which
75,104 bytes were `optimize_for_size`'s (measured on the tree of 2026-12-02).

### R3: The `log` crate's debug and trace calls compiled out (`firmware/Cargo.toml`)

The firmware's `log` dependency takes the feature `release_max_level_info`. The box's logger
already prints info and above only (`EspLogger::initialize_default` takes ESP-IDF's default
level, info), so no printed line changes; the `log::debug!` and `log::trace!` calls of the core and
of the dependencies are no longer in the image. The cost: no debug output can be turned on in a
release image (nothing in `firmware/src` raises the level at run time today, and no box procedure
asks for it). Measured alone (on R1 with `opt-level = "z"`):
**−8,336 bytes (−8 KB)**.

### R4: ESP-IDF's assertions without their text (`firmware/sdkconfig.defaults`)

`CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y`, for every image. An ESP-IDF assertion that
fails still stops the chip (it prints `assert failed: 0x<PC>`, without the file, line and expression
text, then the backtrace and the restart the supervisor counts); `fw_broken`'s pattern has no
`assert failed`, so such a stop is seen through the reset count only, before this change as after
it. The PC and the backtrace point to the place with the image's ELF. QuickJS's C code is compiled with its own flags
and keeps its assertions; Rust's are unchanged. Measured on top of R1 to R3:
**−48,048 bytes (−47 KB)**. `scripts/validate.sh` checks the setting is in the radio build's
`sdkconfig`, as it checks the others.

### R5: A size ceiling (`scripts/lib/firmware.sh`, `scripts/validate.sh`, `scripts/box-session.sh`)

R5.1. `scripts/lib/firmware.sh` holds the ceiling next to the engine's limits:
`SIZE_CEILING_PERCENT=80`. An image is above it when `size × 100 > slot × SIZE_CEILING_PERCENT`
(3,355,443 bytes pass, 3,355,444 do not, for the 4 MB slot; the 3,276 KB of the goals follow from
it). Every text below writes the figure from the constant, not a literal 80. A function
`fw_size_above_ceiling <app.bin>` holds the rule (exit 0 above, 1 not above, 2 when the file is
missing); every caller uses it, so the rule is written once.

R5.2. The size line (`fw_size_line`) is unchanged below the ceiling, the 75 % warning included.
Above it, the line ends with `ERROR: above the <ceiling> % ceiling of the slot` (after the warning).

R5.3. `scripts/validate.sh`'s firmware group prints every image's line as today, then fails
(exit 1) when one or more is above the ceiling, with one line per image above it:
`validate: <image> is above the <ceiling> % ceiling of the <slot> KB ota_0 slot (<n> KB): make room (docs/memory-budget.md lists the levers) or raise the ceiling by a decision`.
`measure_image` runs inside the firmware group's subshell (`validate.sh` lines 268 to 328), so
the images above the ceiling are written to a file of `$sizes_dir`, read after the size lines are
printed (line 331), outside the subshell. Every image it builds is checked (all, code or radio
alone, as `scope.sh` chooses).

R5.4. `scripts/box-session.sh`'s step P5 ("image size") calls `fw_size_above_ceiling` on the image
it made and reports KO when it is above, OK otherwise, the text being `${_line#radio: }` in both
cases (its present `case` pattern matches the `ERROR` line too, so the choice cannot rest on it).

R5.5. `scripts/release.sh` refuses to sign a radio image above the ceiling (after its
`fw_elf2image`, line 587): `release: the radio image is above the <ceiling> % ceiling of the slot (<n> KB)`.
The release ships the radio image; a tag on a tree that passed `validate.sh` would not reach it,
but a release made on a computer can skip the validation.

### R6: The figures written down

R6.1. `docs/memory-budget.md`, "Flash: the radio image's size": a row before this spec (3,512,336
bytes, 83 %) and a row with it (the figure the build gives, about 3,068,000 bytes, 73 %); the
breakdown table of the Context, as measured on the linker map; the levers kept and rejected with
their measured saving; the ceiling.

R6.2. A decision in `docs/decisions.md` (the next free number): the firmware built for size (R1
to R4), the 80 % ceiling, and the levers rejected with their reasons.

### R7: Nothing else changes

The partition table, the log lines and their order, the API, the interface, the memory placement
and the update format are unchanged. An update over the air carries the whole change (it is in
the application; R4's setting reaches the box's bootloader only at a USB flash, where it changes
nothing that matters: the bootloader's assertions lose their text too).

## Found while building

R1 (`lto = "fat"`) made the QEMU engine run fail, deterministically: in the script phase, after
`script depth-host` loads, `assert failed: xQueueSemaphoreTake queue.c:1713 (pxQueue->uxItemSize == 0)`,
then a reset. Not R2, R3 or R4 (they pass with R1 off).

- **Cause**: a stack overflow of the engine thread (32 KB, internal RAM). Fat LTO inlined cold
  helpers with big locals into frames that stay live while a script runs: `script_phase::run` was
  6896 B with LTO (under 500 B without), and on the radio image `radio_engine::drive` was 6352 B
  and the spawn closure 2880 B, about 9.2 KB above every script call. The depth script then used
  QuickJS's whole 16 KB limit below them and overran the stack bottom into the heap block under it;
  a `Mutex::lock` found its semaphore overwritten. FreeRTOS checks the stack canary at a context
  switch only, and the assert came first.
- **Evidence**: with the engine stack at 48 KB the run passes and reports `engine stack 15016 of
  49152 unused`, 34,136 B used, 1.4 KB past the real 32 KB. Without LTO the margin on record was
  3292 B; fat LTO took about 4.6 KB of it.
- **Fix** (no RAM cost, R1 to R4 unchanged): `#[inline(never)]` on `apply_batch` (the lock-held
  batch work split out of `run_metered`, `crates/core/src/engine/mod.rs`; 4544 B off the script
  path, `drive` 6352 -> 2304 B) and on `install_step` (`firmware/src/script_phase.rs`; `run`
  6896 -> 528 B). With them QEMU passes with fat LTO: `engine stack 4984 of 32768 unused`.
- **Rule** (D126): code that runs a script's host calls sits on a thread whose frames above the
  scripts are kept small; a big cold helper above them is `#[inline(never)]`, and the engine
  stack's unused bytes in the QEMU run are the check.
- Not done: a check of the radio image's frame sizes above `run_recipes`, and a depth script run
  on the radio image (an inbox line); the QEMU depth test runs on the sim harness's frames.

## Found on the box

The box session of 2026-12-02, radio image built with the release keys: every page of the
interface passed but the home page. `GET /api/v1/dashboard/widgets` stopped the chip with
`***ERROR*** A stack overflow in task http-worker has been detected.` and a restart; the `heap:`
line before it read `http stack 0 KB unused of 10 KB`. `main`'s image on the same box (no LTO,
same features): the dashboard 200, `http stack 5 KB unused of 10 KB`, engine stack 16 KB unused of
32, internal RAM minimum 85 KB, PSRAM minimum 1644 KB.

- **Cause** (the frames, `entry a1, <n>` in the radio ELFs, `objdump -d`): two things fat LTO did
  to the worker's path. R2's `optimize_for_size` gives `std`'s stable sort (`sort`, `sort_by_key`,
  and the `BTreeMap` `serde_json` collects for an object) a 4 KB buffer on the stack at every
  call, even for two items (without it the buffer is in `driftsort_main`, `#[inline(never)]`,
  taken past 20 items only); fat LTO merged that buffer into about fifteen callers, so
  `Home::list_widgets` was 4176 B (96 B on `main`) and stayed live under the file's read and parse
  (`read_file_widgets` 960 B, the storage's channel, `serde_json`); `api::failure` 4272 B,
  `Home::list_users` 4240 B, `ListCursor::devices` 4160 B, `engine::apply_batch` 4784 B likewise.
  And the worker's loop took `answer` with every job thread, the recipe thread's channel and the
  order's wait: 3136 B against 1936 B on `main`. By the frames' sum the dashboard's `GET` needed
  about 10.6 KB of the 10 KB.
- **Fix**: `build-std-features = []` (R2 above; the image 75,104 bytes larger); `#[inline(never)]` on
  `job_thread::run`, `run_on_recipe_thread`, `run_on_script_thread` and a new `order_reply`
  (`firmware/src/http_server.rs`, `job_thread.rs`), the worker's loop 1488 B; and each worker's
  stack 12 KB instead of 10 (`WORKER_STACK_BYTES`, PSRAM, 4 × 2 KB more): a list of more than 20
  items still takes `driftsort_main`'s 4 KB, about 7.3 KB by the sum, which would leave 2.9 KB of 10.
- **Expected** (frames' sum, an upper bound): the dashboard about 4.8 KB used (about 7.2 KB unused
  of 12), the users, the failure answer and the lists of at most 20 items under 6 KB, a list of
  more than 20 items about 7.3 KB (about 4.9 KB unused). The 4 KB merged frames are gone from the
  engine thread too (`apply_batch` 800 B).
- **Check**: the box session's B7.8 reads every list the interface's pages read (the dashboard's
  widgets first) and B7.9 needs the next `heap:` line's `http stack` at least `HTTP_STACK_MIN_KB`
  (2, `scripts/lib/firmware.sh`) unused, with no stack overflow in B7's serial log; the merge gate
  below reads it.

## Levers measured and rejected

| Lever | Saving (bytes) | Why rejected |
| ----- | -------------- | ------------ |
| `opt-level = "z"` (with R1, before R2 to R4) | −141,360 (−112 KB with R1 to R4 on: 3,116,032 → 3,002,112 with QuickJS kept at `"s"`) | Slower code on paths already slow on the box (login, `load:`, JSON); no box timing tonight. Out of scope, open question |
| ESP-IDF's default log level at warning | not built | `EspLogger` takes ESP-IDF's default level: the Rust `info!` lines the scripts parse (`storage:`, `network:`, `heap:`, `load:`, `saves:`, `serving:`) would vanish |
| ESP-IDF compiled for size (`CONFIG_COMPILER_OPTIMIZATION_SIZE`) | 0 | Already on in the built `sdkconfig` (`esp-idf-sys` sets it for release) |
| `CONFIG_ESP_ERR_TO_NAME_LOOKUP=n` | −7,904 | The firmware's messages name ESP-IDF errors (`radio_uart.rs` calls `esp_err_to_name`, `EspError` prints the name): 8 KB is not worth unreadable error lines |
| `CONFIG_ESP_WIFI_ENTERPRISE_SUPPORT=n` | −528 | Nothing to gain: the linker already drops it |
| `-Zlocation-detail=none` (Rust) | −34,992 | A panic would no longer say where it happened, the first clue of a crash in the field |
| `-Cpanic=immediate-abort` (Rust) | −52,528 | No panic message at all, nor the `panicked at` line `fw_broken` reads |
| `CONFIG_LWIP_IPV6=n` | −24,048 | Changes what the box does on the network |
| `build-std-features = ["optimize_for_size"]` (kept until the box run) | −75,104 (3,216,176 → 3,141,072 on the tree of 2026-12-02) | Its stable sort keeps 4 KB of stack at every call, which fat LTO merges into its callers: an HTTP worker overflowed on the box ("Found on the box") |

## Living spec delta

### docs/living-spec/README.md

- Changed ("Runs a box session in one command", the paragraph on image sizes): "with `WARNING:
  above 75 % of the slot` past three quarters." → "with `WARNING: above 75 % of the slot` past
  three quarters, and fails when an image passes the ceiling of 80 % of the slot (the line ends
  with `ERROR: above the 80 % ceiling of the slot`); the box session's step P5 is KO then."
- New ("Stays within a memory budget", line 2888 on `1e9fe9a`, after the sentence ending "one
  for the 17 requests' time on the box, not measured (it needs a relay paired)."):
  "The firmware is built for size (link-time optimisation across all its crates, Rust's standard
  library without its backtrace symbolizer, ESP-IDF's assertions without their text), and every image must stay
  under 80 % of its 4 MB slot, so an update always fits; `docs/memory-budget.md` keeps the radio
  image's size and what takes it."

- Changed ("Runs a box session in one command", the home group's checks, after "a client that
  stops reading"): "; then every list the interface's pages read, the dashboard's widgets first,
  each answered 200, and on the box the `http stack` of the next `heap:` line at least 2 KB unused,
  no stack overflow in the serial log" (found on the box, B7.8 and B7.9).
- Changed (the update's installation): "more than a worker's 10 KB holds" → "12 KB".

### docs/memory-budget.md

- New: R6.1's rows, breakdown and levers.

### No longer true

Found by searching `75 %`, `75 percent`, `82 %`, `opt-level`, `build-std`, `ota_0 slot` in
`docs/`, `README.md`, `CLAUDE.md`, `.github/`:

- `docs/memory-budget.md:157`: "The image stays under the 75 percent the size line warns about, and
  the update's slot fits it twice over." → "With spec 095 the image is under the 75 % the size line
  warns about and under the 80 % ceiling `validate.sh` enforces; the update's slot fits it." (it is
  83 % before this spec, and no longer fits twice).
- `docs/memory-budget.md:165`: "with them it is 69 % of the 4 MB slot, under the 75 % the size line
  warns about." → kept as the historical figure of spec 041, written in the past ("was 69 % ... on
  that tree"), since the table above it is dated.
- `docs/decisions.md:1510` (D74, "the radio image takes 69 % of it"): a dated decision, unchanged.
- `docs/architecture.md:75-92` (the firmware's build): add the release profile (`lto`, one codegen
  unit), `build-std-features`, and the assertions setting to the list of `sdkconfig.defaults`'
  settings.
- `docs/commands.md`: "`sh scripts/validate.sh` is the verdict: ... the four ESP32 firmware images"
  → "... the four ESP32 firmware images and their size ceiling".
- `firmware/Cargo.toml`'s and `firmware/.cargo/config.toml`'s comments: say why each new line is
  there (spec 095).
- The roadmap row "A smaller firmware" (its 82 % and its "ESP-IDF compiled for size, unset"): done
  at the merge with the measured figures, in `docs/roadmap.html`, not the living spec.

## Acceptance criteria

- [x] `sh scripts/validate.sh --pre-merge` builds the four images (five builds) and is green; its
      size lines show the radio image at least 350 KB below the same tree without R1 to R4 (the
      criterion: 400 KB before `optimize_for_size` was dropped; 366 KB measured, 3140 KB, 76 %, on
      the tree of 2026-12-02).
- [x] `release.sh` refuses an image above the ceiling (test).
- [x] The engine's run in QEMU passes (`--only qemu`): heap peak, internal RAM minimum, the script
      phase, the stacks, as before; the figures are noted before and after.
- [x] An image above 80 % of the slot makes `validate.sh` fail with R5.3's message, shown once on
      purpose (the ceiling lowered by hand, then restored).
- [x] The box session's P5 is KO above the ceiling (test).
- [x] No log line the scripts parse changes (the QEMU runs, `qemu.sh --box --storage good` and the
      tests of `box_session_script.rs` pass unchanged).
- [x] `docs/memory-budget.md` and the decision hold the figures.
- [x] **The merge gate**: this spec does not merge before a box session on the fat-LTO radio image.
      Boot, `load:` and `heap:` lines comparable to the last session's, a login under 2 s, a script
      recipe installed and running, and: the `engine stack` unused bytes of the `heap:` line at
      least 2 KB with a depth script recipe running (QEMU's figure is the sim path's only: it does
      not pass through `run_metered`), and the `http stack` unused of the `heap:` line at least
      2 KB after a login and a pass through the interface's pages (fat LTO changed every thread's
      frames; QEMU has no HTTP server): the session's B7.8 and B7.9. Met on 2026-12-05 but for the
      depth script, which the user lifted from the gate that day (an inbox line): the `http stack`
      7 KB unused of 12 after the pages, the `engine stack` 17 KB of 32 with `motion-light`.

## Edge cases

- **An image exactly at the ceiling**: 3,355,443 bytes pass, 3,355,444 fail (R5.1).
- **A feature pushes an image above 80 %**: `validate.sh` fails on the pull request, naming the
  image and its size; the way out is a lever from `docs/memory-budget.md`, or a decision that
  raises the ceiling, never a silent edit of the constant.
- **The radio image alone was built** (`scope.sh` chose `radio`): its line is checked; the others
  were not built and are not checked.
- **The CI's ESP-IDF cache**: its fallback key is `firmware/.cargo/config.toml` (D84); R2 changes
  that file, so the first CI run after the merge downloads ESP-IDF once.
- **Build time**: fat LTO links longer (the radio image from clean: 104 s → 128 s on the Mac);
  the CI's firmware job time is noted before and after.
- **An ESP-IDF assertion fails on a box**: `assert failed: 0x<PC>` without the expression;
  decoded with the ELF of that build (adding `assert failed` to `fw_broken` is a separate fix).

## Sowel contract

None: the change exposes nothing.

## How the user will check it

The demo: the size lines of `sh scripts/validate.sh --pre-merge` before and after (on `1e9fe9a`:
radio image 3430 KB, 83 % → 2996 KB, 73 %; the branch's own figures at the demo), the QEMU run green, and `validate.sh` failing on purpose with
the ceiling lowered. On the box: at the user's next box session (the box is not flashed tonight),
`sh scripts/box-session.sh --yes-flash ...` typed by the user, its P5 line, the boot and the
`load:` and `heap:` lines against the previous session, a login and a script recipe.

## Decided in autonomy

- **The radio image is the one measured and the ceiling's reference.** It is the image the box
  runs and the release ships; the other images share R1 to R4 and are smaller (none carries the
  embedded interface, and only the QEMU script build carries QuickJS).
- **`opt-level` stays `"s"`.** `"z"` gives 112 KB more but changes speed on paths already slow on
  the box; with R1 to R4 the image is at 73 %, enough room. The user decides after a box timing
  (open question).
- **R2 and R3 are kept although their parts were measured on the `"z"` build.** Together, on the
  `"s"` build, they save 217 KB (measured); their split on `"s"` was not measured (not needed to
  decide).
- **The ceiling is 80 %, a failure; the 75 % warning stays.** 80 % leaves about 280 KB of
  features before the check fails, and 20 % of the slot as a margin no update should eat; the
  interface's budget is a failure too.
- **The ceiling covers every image `validate.sh` builds**, not only the radio image: one rule, and
  the others are far below.
- **ESP-IDF's assertions lose their text (R4)**: 47 KB, against the text of an assertion inside
  ESP-IDF, which the PC and the ELF recover; QuickJS and Rust assertions are untouched.
- **`-Zlocation-detail=none`, `-Cpanic=immediate-abort`, `ESP_ERR_TO_NAME_LOOKUP=n`, no IPv6, no
  enterprise Wi-Fi: rejected** (table above), each for diagnostics or behaviour, or no gain.
- **The config files are left as they were on the branch**: the implementer applies R1 to R4 with
  their comments; the measures were made with environment variables and a scratch `sdkconfig`
  file, then with the four edits applied, built, measured (3,067,984 bytes) and reverted.

## Open questions

- Take `opt-level = "z"` for another 112 KB, once a box session has timed a login and the `load:`
  maxima with it? (Recommended: not now; the room is enough.)
- ESP-IDF's assertions lose their text (R4) while no release keeps its radio ELF: a field crash's
  PC then needs the ELF rebuilt from the tag. Do the inbox line "keep each release's radio ELF"
  before or with this spec? (Recommended: an inbox line; R4 kept, its 47 KB are the second
  largest gain after the Rust levers.)
- Is 80 % the right ceiling? (Recommended: yes; 75 % would fail the moment this spec is merged
  plus one feature.)
- Keep each release's radio ELF (a CI artifact) so a crash's PC can be decoded later? A roadmap
  inbox line, not this spec.
