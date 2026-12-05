# Architecture: Spec 095

## Overview

```
firmware/Cargo.toml          [profile.release] lto, codegen-units; log's max level   ─┐
firmware/.cargo/config.toml  build-std-features = []                                 ├─► every firmware image
firmware/sdkconfig.defaults  CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y         ─┘   (box, QEMU, measuring, radio, release)

app.bin (esptool elf2image) ─► fw_size_line (75 % warning, 80 % ERROR) ─► validate.sh fails above 80 %
                                                                        └► box-session.sh P5 KO above 80 %
```

No code of the core, the host, the firmware's sources or the interface changes. The change is in
the build's settings and in the size check of the scripts.

## How it was measured (2026-12-01)

The tree: `main` at `1e9fe9a`, the interface built (`ui/dist`), the radio image built as
`validate.sh` builds it (`CARGO_TARGET_DIR=target/radio`,
`ESP_IDF_SDKCONFIG_DEFAULTS="sdkconfig.defaults;sdkconfig.radio.defaults"`,
`cargo build --release --features radio`), its application image made by `fw_elf2image` and sized
by `fw_size_line` (the same functions as `validate.sh`), one build at a time. The levers were
applied without editing the repository's files: Cargo's `CARGO_PROFILE_RELEASE_*` variables, `-Z
build-std-features=...` on the command line, `CARGO_TARGET_XTENSA_ESP32_ESPIDF_RUSTFLAGS`, and a
third `sdkconfig` defaults file in the scratchpad; R3 was a temporary edit of
`firmware/Cargo.toml`. The kept set was then applied in the three files, built, measured
(identical bytes to the variables' build) and reverted.

The breakdown by part comes from the linker map ESP-IDF writes for the final link
(`target/radio/.../esp-idf-sys-*/out/build/libespidf.map`; the `-Map` asked through `rustflags` is
overridden by it): the input sections of the loaded output sections (`.flash.text`,
`.flash.rodata`, `.iram0.*`, `.dram0.data`, `.flash.appdesc`), summed by archive (a crate, an
ESP-IDF component). The sums count each string before the linker merges identical ones, so they
add up to more than the image (3,589 against 3,430 KB). After fat LTO every Rust crate is in one
object, so the map no longer splits them.

Output sections before: `.flash.text` 2,689 KB, `.flash.rodata` 591 KB (768 before string
merging), `.iram0.text` 98 KB, `.dram0.data` 34 KB. Code is 79 % of the image.

| # | Build | app.bin (bytes) | KB | Slot | Saving |
| - | ----- | --------------- | -- | ---- | ------ |
| 0 | Before (`opt-level = "s"`, 16 codegen units, no LTO) | 3,512,336 | 3430 | 83 % | |
| 1 | 0 + `lto = "fat"`, `codegen-units = 1` | 3,333,216 | 3255 | 79 % | −179,120 vs 0 |
| 2 | 1 + `opt-level = "z"` | 3,191,856 | 3117 | 76 % | −141,360 vs 1 |
| 3 | 2 + `log` `release_max_level_info` | 3,183,520 | 3108 | 75 % | −8,336 vs 2 |
| 4 | 2 + `build-std-features` empty (no `backtrace`) | 3,059,920 | 2988 | 72 % | −131,936 vs 2 |
| 5 | 2 + `build-std-features = ["optimize_for_size"]` | 3,011,120 | 2940 | 71 % | −48,800 vs 4 |
| 6 | 5 + `log` + `rquickjs-sys` at `"s"` | 3,002,112 | 2931 | 71 % | QuickJS's C is the same at `"s"` and `"z"` |
| A | 1 + `log` + `optimize_for_size`, `opt-level = "s"` | 3,116,032 | 3043 | 74 % | −217,184 vs 1 |
| A1 | A + `CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y` | 3,067,984 | 2996 | 73 % | −48,048 vs A |
| A2 | A1 + `CONFIG_ESP_ERR_TO_NAME_LOOKUP=n` | 3,060,080 | 2988 | 72 % | −7,904 vs A1 (rejected) |
| A3 | A1 + `CONFIG_ESP_WIFI_ENTERPRISE_SUPPORT=n` | 3,067,456 | 2995 | 73 % | −528 vs A1 (rejected) |
| A4 | A1 + `-Zlocation-detail=none` | 3,032,992 | 2961 | 72 % | −34,992 vs A1 (rejected) |
| A5 | A1 + `-Zunstable-options -Cpanic=immediate-abort` | 3,015,456 | 2944 | 71 % | −52,528 vs A1 (rejected) |
| A6 | A1 + `CONFIG_LWIP_IPV6=n` | 3,043,936 | 2972 | 72 % | −24,048 vs A1 (rejected) |
| Kept | A1, from the three files | 3,067,984 | 2996 | 73 % | **−444,352 (−434 KB) vs 0** |

Build times on the Mac (radio image): 104 s from clean before, 128 s from clean with fat LTO;
a rebuild that changes only Rust settings takes 30 to 40 s, one that changes ESP-IDF settings
about 95 s.

## Data

No data. One constant: `SIZE_CEILING_PERCENT=80` in `scripts/lib/firmware.sh`, next to
`PEAK_LIMIT_KB` and `INTERNAL_MIN_KB`.

## Files changed

| File | Change |
| ---- | ------ |
| `firmware/Cargo.toml` | `[profile.release]`: `lto = "fat"`, `codegen-units = 1` beside `opt-level = "s"`; `log = { version = "0.4", features = ["release_max_level_info"] }`; comments citing spec 095 |
| `firmware/.cargo/config.toml` | `[unstable]`: `build-std-features = []`, with the comment (no `backtrace`: the box never prints one; no `optimize_for_size`: its sort's 4 KB stack buffer, found on the box) |
| `firmware/src/http_server.rs`, `firmware/src/job_thread.rs` | After the box run: `WORKER_STACK_BYTES` 12 KB; `#[inline(never)]` on `job_thread::run`, `run_on_recipe_thread`, `run_on_script_thread` and the new `order_reply` |
| `scripts/box-session.sh`, `scripts/lib/firmware.sh`, `crates/host/tests/box_session_script.rs` | After the box run: the home group's check 8 (the interface's lists, then a wait of `SOLITE_SESSION_HEAP_WAIT`, 250 s, on a box) and B7.9 (`http stack` of the last `heap:` line at least `HTTP_STACK_MIN_KB`, 2; no stack overflow in the log); tests for both |
| `firmware/sdkconfig.defaults` | `CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y`, with the comment (for every image) |
| `firmware/Cargo.lock` | Unchanged expected (`log`'s feature adds no crate); committed if Cargo rewrites it |
| `scripts/lib/firmware.sh` | `SIZE_CEILING_PERCENT=80`; `fw_size_line` appends `ERROR: above the 80 % ceiling of the slot` above it; a function `fw_size_above_ceiling <app.bin>` (exit 0 when above), used by the two callers so the rule is written once |
| `scripts/validate.sh` | `measure_image` writes each image above the ceiling (by `fw_size_above_ceiling`) to a file of `$sizes_dir` (it runs in the subshell); after `cat "$sizes_dir/lines"`, outside it, one R5.3 line per image in that file and exit 1; a check that the radio build's `sdkconfig` holds `CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y`, beside the existing `grep -aqs` checks (lines 298 to 323) |
| `scripts/box-session.sh` | `step_p5` (line 1475): KO when `fw_size_above_ceiling "$RUN/size.bin"` says above, OK otherwise, `${_line#radio: }` in both |
| `scripts/release.sh` | After `fw_elf2image` (line 587): refuse above the ceiling (R5.5) |
| `crates/host/tests/box_session_script.rs` | The size line tests (line 2028): the 80 % line of 3,355,444 bytes now carries the `ERROR`; 3,355,443 bytes warn only; `fw_size_above_ceiling` on both; P5 KO above the ceiling |
| `docs/living-spec/README.md` | The delta of spec.md |
| `docs/memory-budget.md` | The rows, the breakdown, the levers (R6.1); the sentences of "No longer true" |
| `docs/decisions.md` | The decision of R6.2 |
| `docs/architecture.md`, `docs/commands.md` | The sentences of "No longer true" |
| `docs/roadmap.html` | At the merge: the row done (spec 095), its figures; inbox lines: `opt-level = "z"` after a box timing; the core's size per module; keeping each release's radio ELF |

## Reused

- `fw_elf2image` and `fw_size_line` (spec 033 R7) for the measure and the check; the ceiling sits
  in the same function, so `validate.sh` and the box session read one rule.
- The `grep -aqs '^CONFIG_...=y' .../sdkconfig` pattern of `validate.sh` for R4's check.
- The interface's budget (`ui/scripts/check-bundle-budget.mjs`): a hard failure above a figure
  written in one place, the figure printed every run.
