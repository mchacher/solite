# Architecture: Spec 105

## Overview

One build setting: `firmware/Cargo.toml` `[profile.release] opt-level = "s"` → `"z"`. The compiler
then favours size over speed in every Rust crate of the firmware (ours, `std` built by
`build-std`, the dependencies); the C code of ESP-IDF and QuickJS keeps its own flags.

## Data

None. Figures: flash code and image sizes (build), timings and stack lines (box).

## Files changed

| File | Change |
| ---- | ------ |
| `firmware/Cargo.toml` | `opt-level = "z"` in `[profile.release]`, its comment with the measure |
| `docs/architecture.md` | the release profile's sentence |
| `docs/memory-budget.md` | the size table's new row; `"z"` moved from rejected to kept |
| `docs/decisions.md` | D134 (replaces D126's rejection of `"z"`) |
| `docs/roadmap.html` | the inbox line closed |

## Reused

The footprint analysis's build and figures (session scratchpad `footprint-report.md`); D126's
stack rule and the box's stack lines; `validate.sh`'s size line and QEMU's script phase.
