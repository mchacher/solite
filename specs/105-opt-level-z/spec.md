# Spec 105: opt-level-z

## Context

The radio image's code run from flash is 2,719,872 bytes in 0.13.0, 81 % of the ESP32's window
for it (`iram0_2_seg`, 3,342,336 bytes, ESP-IDF v5.5.5), and the image is 81 % of its 4 MB slot
(90 % ceiling, D131). The footprint analysis of 2026-12-06 (the user asked for it, then delegated
the size work in autonomy) measured `opt-level = "z"` at 178,028 bytes less flash code and 169,920
bytes less image on `main` at `c7af1c9`. D126 rejected `"z"` only "before a box timing" of the
login, the engine's load and JSON; this spec is that timing.

## Goals

1. The firmware's release profile is built with `opt-level = "z"`: about 170 KB less image.
2. The box shows no user-visible slowdown and every stack keeps its margin.

## Out of scope

- The other levers of the analysis (hardware SHA, one shared sort, slots of 5 MB): specs of their
  own, in the roadmap inbox.
- The host and the core's tests: they keep their own profiles (the Mac is not size-bound).

## Requirements

### R1: The build

`firmware/Cargo.toml`'s `[profile.release]` has `opt-level = "z"` (was `"s"`); `lto = "fat"` and
`codegen-units = 1` stay. Every firmware image (radio, box, sim for QEMU) is built with it.

### R2: Speed on the box, against 0.13.0 on the same box and home

Ten samples each, reads only, from the Mac on the home network, the median compared: the login
(`POST /auth/login`, PBKDF2 in the core's Rust, the path most exposed to `"z"`), `GET
/api/v1/devices` and `GET /api/v1/equipments`. The 0.13.0 baseline (`"s"`) is measured the same way
just before the flash (figures in the results). Limit: each median at most 25 % above its
baseline, and the login under 1.5 s. Recipe calls: `GET /system/resources`' `maxUs` under D74's
200 ms (hard cap) and `averageUs` at most 25 % above the 0.13.0 figure read after the same boot
and first automatic check (the counters are cumulative since boot, so both are read at the same
point: 10 to 15 minutes after a boot). The `load:` line is recorded, without a limit (its figures
depend on the radio's traffic).

### R3: Stacks and memory on the box

Every stack figure of the box keeps at least 2 KB unused: the `heap:` line's `engine stack` (of 24
KB), `http stack`, `script stack` and `api stack`, read after a pass through the interface's pages
(the box-session's B7.9 flow, reads only), and the `recipe: thread stack` line (of 20 KB) after an
automatic check, whose manifest and catalogue reads run the same TLS fetch code as a pull on a
stack of the same size (the `update-pull` thread, 20 KB, is not exercised: a pull needs a newer
release). The internal RAM's lowest after the boot, the first automatic check and that pass stays
within 10 KB of 0.13.0's on the same flow (89,900 bytes read on 2026-12-06 after 0.13.0's first
check) and above the 64 KB floor (D23).

### R4: The merge waits for the box pass

As spec 095 did (D126): `"z"` is merged only after R2 and R3 pass on the box. The user granted
the flash, the box tests and the merge for the size work in autonomy (2026-12-06); the box is
flashed over USB with the radio image and `--keep-storage`, and only read (a test instance beside
the user's production Sowel).

## Living spec delta

None: the tool does the same things, with the same answers, log lines, API and partition table;
only the image is smaller. `Living-Spec: none — a build setting; behaviour, API and logs unchanged`.

### No longer true

- `docs/architecture.md:83`: "built for size (`opt-level = "s"`, ...)" → `opt-level = "z"`.
- `docs/memory-budget.md:210`: "`opt-level = "z"` (another 112 KB, slower ... until a box timing)"
  among the rejected levers → moved to the kept levers with its measured saving and the box timing.
- `docs/decisions.md` D126's "Rejected: `opt-level = "z"`": not edited; D134 replaces that part.
- `docs/memory-budget.md:176`: QuickJS's share "built for size (`opt-level = "s"`)": the Rust side
  (`rquickjs`, the shim) is now `"z"`; the C side keeps its flags: a note added.
- `docs/memory-budget.md`'s size table: a new row; its "above 75 %" sentence checked.
- `docs/architecture.md:83` is the only edit there (its next lines stay true).
- `docs/decisions.md` D131's "levers left ... `opt-level = "z"`": not edited; D134 says it is used.
- `docs/roadmap.html`: the inbox row "`opt-level = "z"` for the firmware" → removed (built).

## Acceptance criteria

- [x] The radio image is at least 150,000 bytes smaller than the same tree built with `"s"` (the
      analysis measured 169,920 on `c7af1c9`), written in `docs/memory-budget.md`.
- [x] QEMU's run is green (the script phase's stack lines included).
- [x] On the box: R2's timings and R3's stack and RAM figures measured and within their limits.

## Edge cases

- A stack under 2 KB unused on the box: `"z"` is not merged (the inlining changed a frame); the
  frame is found and fixed in this spec, or the spec stops with `"s"` kept.
- A timing beyond R2's limit: the same, `"s"` kept, the figures recorded in D134.

- A script at QuickJS's stack limit (D126 saw a silent heap corruption): QEMU's deep-recursion
  script phase and its stack line run in `validate.sh --pre-merge`'s QEMU group.
- QuickJS's C build (`rquickjs-sys`) is not moved to `-Oz`: not tried here, said in D134.

## Sowel contract

None: nothing exposed changes.

## How the user will check it

The box pass (autonomy, one flash with `--keep-storage`, reads only: the box is a test instance
beside the user's production Sowel): the image size before and after, the same timings as R2,
the `heap:`, `load:` and `recipe: thread stack` lines.

**Results (2026-12-06, the debug Dongle Max, flashed once with `--keep-storage`).**

- Size: the radio image's code run from flash 2,541,524 bytes (0.13.0: 2,719,872; 76 % of the
  window instead of 81 %); `validate.sh`'s size line: radio 3138 KB, 76 % of the slot (0.13.0's
  image 3,379,600 bytes, 81 %), about 166 KB less with the keys.
- Speed, medians of ten (0.13.0 `"s"` → `"z"`): login 0.84 → 0.91 s (+8 %); `GET /devices` 0.10 →
  0.05 s; `GET /equipments` 0.07 → 0.05 s (the GETs within the network's noise); recipe calls 12
  minutes after the boot, two calls each: `averageUs` 14,643 → 17,537 (+20 %), `maxUs` 24,955 →
  30,134 (under D74's 200 ms). `load:` with `"z"`: lock wait 35.8 ms, lock held 56.6 ms, away from
  the radio 56.9 ms, save 21.0 ms, recipe call 60.1 ms (no 0.13.0 line on the same flow to compare).
- Stacks, after the interface's 14 pages (read only) and an automatic check: engine 8 KB unused of
  24, http 4 of 12, script 19 of 32, api 12 of 16, `recipe` 12,992 of 20,480 bytes, `impacts` 7,036
  of 10,240. Internal RAM: lowest 85 KB (87,048 bytes; 0.13.0's 89,900 after its first check, 89,580 after the baseline's ten logins), `flash: 2
  writes since boot` at 10 minutes. Every R2 and R3 limit holds.
