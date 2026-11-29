# Architecture: Spec 074

## Overview

Nothing in the tool changes. Three files of the checks change, and one test is added:

```
scope.sh ──► groups, level, images, tools ──► validate.sh ──► the steps of each group
                                                   ▲
ci.yml: rust | ui | firmware | qemu jobs ──────────┘ (--only <group>, --pre-merge on pull requests)
```

## Files

| File | Change |
| --- | --- |
| `scripts/scope.sh` | The rules of R3: four outputs (`groups`, `level`, `images`, `tools`); the `qemu` group; a file loop that keeps the largest `images`; the release bump and unreadable base as today |
| `scripts/validate.sh` | `--only qemu`; `qemu` in `want`; reads `images` and `tools` in `--pre-merge` and `--changed` (full and `--skip-slow` runs: `images: all`, `tools: yes`); the firmware step builds the images `images` names (`all`: the five and clippy, as today; `code`: `box`, `flash-saves`, `radio` without clippy; `radio`: `radio` only); the QEMU step moves to the `qemu` group; the Rust tests step calls `scripts/lib/rust-tests.sh` |
| `scripts/lib/rust-tests.sh` (new) | R2: `cargo test --workspace --no-run --message-format=json`, the executables and their package folders read with `python3 -I` (on the runner and the Mac), ordered longest first, run with `xargs -P 3`, each output in a temporary folder, a summary line, the failed outputs, the doc tests; arguments: `--include-ignored` and the binaries to leave out |
| `.github/workflows/ci.yml` | The qemu job (R1.3); a scope step in the firmware and qemu jobs (R1.5); `save-if` on the Rust caches, a restore/save split of the ESP-IDF cache (R4); the cancel step (R5); the header |
| `crates/host/tests/scope_script.rs` (new) | `scope.sh` run in a temporary git repository: a base commit, then the files of each scenario, the four outputs compared |
| `docs/decisions.md` | D102, amending D87 (and D34's "the CI runs QEMU in the firmware job") |
| `CLAUDE.md`, `docs/architecture.md` | The `qemu` group and job |

## Reused

- `crates/host/tests/box_script.rs`: scripts run from a test with `Command`, `REPO` from
  `CARGO_MANIFEST_DIR`, a temporary folder per test with an `AtomicUsize` counter.
- `.github/actions/firmware-toolchain/action.yml`: the steps of the ESP32 toolchain and its caches,
  for the qemu job (copied in `ci.yml`, not used as is: it installs Node and restores the root Rust
  cache, which the qemu job does not need).
- The `measure_image` function and the radio checks of `validate.sh`, unchanged, called for the
  images `images` names.

## Data

No data of the tool. The runner's temporary folder holds the outputs of the test binaries.
