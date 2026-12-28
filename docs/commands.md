# Commands

Every command of Solite's development, for its maintainer and for Claude. `CLAUDE.md` keeps the
everyday ones; the README, the ones to install and run the tool.

## Set up

```
cd ui && npm ci && cd ../tools/z2m-coverage && npm ci   # once, after a clone (same in tools/e2e, the browser test)
git config core.hooksPath .githooks                     # once, after a clone (Claude's commit hook also sets it)
```

## Run

```
cargo run -p solite-host                     # the host program (Mac)
cargo run -p solite-host -- --radio tcp://<address>:6638 [--pair|--listen]   # identify the Dongle Max's radio | start the network and pair | show the measures
cargo run -p solite-host -- --sim scenarios/garage.json --pair 30|--serve --speed 10 [--recipe-script recipes/scripts/motion-light.js]   # no dongle | API, interface :8080 (+ a JavaScript script recipe)
cargo run -p solite-host -- --sim scenarios/garage.json --serve --force-safe-mode safe|safe-bare   # serves the home as if the box were in safe mode (the banner's demo)
cargo run -p solite-host -- --sim scenarios/garage.json --serve --wifi-setup   # serves every request as the box's setup hotspot would, with four simulated Wi-Fi networks (`Home-Test`, password `solite-test`): the Wi-Fi page's demo, needs `--serve`
cd ui && npm run dev                             # the interface in development, :5173 (host on :8080)
SOLITE_PASSWORD=<password> sh scripts/demo-garage.sh [port | address[:port]]    # the demo garage, through the API
SOLITE_PASSWORD=<password> sh scripts/measure-api.sh <address>[:port] [--keep]  # the 17 requests of an equipment with 8 + 8 bindings (Mac sim; box: once per milestone)
cd tools/z2m-coverage && npm run report          # the Zigbee2MQTT coverage report
SOLITE_DEMO_DATA=<data folder> SOLITE_DEMO_EQUIPMENT=<equipment id> [SOLITE_DEMO_ALIAS=temperature] cargo test -p solite-host --test history_demo -- --ignored --nocapture   # writes a `history.ring` with a year of a synthetic temperature into the host's data folder (spec 116: see the history panel full on the Mac; start the host with `--data <that folder>` and the same equipment id)
```

## Test and check

```
sh scripts/quiet.sh <command>                    # ALWAYS for long output: log file, one verdict line
cargo test --workspace [-- --include-ignored]     # Rust tests (core, host); the ignored ones are the slow ones
cargo test -p solite-core --test banner; cd ui && npx vitest run src/App.test.tsx   # one Rust, one UI test file
sh scripts/validate.sh --changed | --pre-merge   # while developing: the touched groups' quick tests | before the merge: scaled to the change (QEMU when it can move the engine's memory, slow tests at critical: D102)
sh scripts/validate.sh [--fast] [--skip-slow] [--only rust|ui|firmware|qemu|e2e|audit]  # the verdict; --fast: pre-commit hook; --only: one group (CI jobs), e2e opt-in, audit: the dependencies, online, cargo-deny needed (D107); --skip-slow: no slow test, no QEMU (main; nightly: full)
sh scripts/qemu.sh                               # the engine run in the firmware, in Espressif's QEMU
sh scripts/qemu.sh --box --storage blank|good|damaged|wl-damaged  # a demo, not in validate (about 75 s a run): the box's image over a blank / good / damaged FAT / damaged wear-levelling partition: formatted / mounted / kept (the two `storage:` lines, no `network:`) / mounted (ESP-IDF rebuilds the wear-levelling's state; the files are kept on a fresh image only: on a used box the rebuilt state reads the sectors shifted, the mount fails and the partition is kept, its old wear-levelling position lost)
sh scripts/qemu.sh --power-cut <n>                 # a demo, not in validate (about a minute a run, n from 1 to 50): the box's image with the power-cut probe over the good partition, killed (SIGKILL) at a random instant of its writes, n times; each next boot must read a probe sequence at least the last written, the same `probe: files` line and no format: `qemu: power cut <n> runs: all intact` (spec 089; the order of the writes and that a cut leaves the previous save readable, not that no metadata is written, nor a torn sector)
```

`sh scripts/validate.sh` is the verdict: docs, format, lint, types, the Sowel contract, tests, UI
size budget, the four ESP32 firmware images and their size ceiling, and the engine's run in QEMU; the dependency audit is
its own group (`--only audit`).

```
SOWEL_REPO=<export of Sowel's main> SOWEL_STRICT=1 cargo test -p solite-core --features script-recipes --test sowel_contract         # the nightly `Sowel contract` workflow: any difference from the snapshot fails, named
SOWEL_REPO=<export of Sowel's main> SOWEL_SNAPSHOT=write cargo test -p solite-core --features script-recipes --test sowel_contract    # refresh the snapshot, once Solite is aligned or docs/sowel-subset.md lists the difference
```

## Firmware and the box

**A box that logs `storage: cannot mount /data ... kept, not formatted`** (spec 087, D114) holds
data it cannot mount and starts nothing else. The way out is over USB: `sh scripts/box.sh backup
--out <folder>` (the backup keeps the bytes), then `sh scripts/box.sh flash --image <image>` (which
erases the partition); without the repository, `esptool erase_flash` then `write_flash` of the
release (`docs/release.md`). `box.sh log` fails on that line and prints this way out.

```
. "$HOME/export-esp.sh" && cd firmware && cargo build --release [--features sim]   # ESP32 firmware (radio image: README)
sh scripts/box.sh identify|log                   # the Dongle Max over USB, read-only (backup, restore, flash, wifi: the user runs them, or says yes; `flash --image radio --hooks` is the radio image built with `radio,watch-hooks`, for the thread watch's proof, USB only; `wifi --from-file ~/.config/solite/wifi.env` puts the Wi-Fi back with no terminal)
sh scripts/box.sh saves --budget <n> -- <command>  # one test on the box, saves held then flushed once (D39: no loop on the box)
sh scripts/box.sh pair                           # opens Zigbee pairing 180 s, resets the box: the user runs it
sh scripts/box-session.sh --yes-flash --backup <file> | --api-only <port>  # the box session in one pass (the user types it, D55) | its API checks on the Mac
```

Flashing the Dongle Max needs the user's explicit yes (D6, D55): see `CLAUDE.md`.

## Release

```
sh scripts/release.sh <x.y.z> --key-file <file>   # a signed release, locally (the CI's release.yml does it on a tag; needs release/recipe-key.pub; script recipes: `solite-host --recipe-sign|--recipe-verify`)
```

The steps of a release: `docs/release.md`.
