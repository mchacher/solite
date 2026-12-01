#!/bin/sh
# Boots the ESP32 firmware in Espressif's QEMU and checks the engine's memory.
#
#   sh scripts/qemu.sh          the image QEMU runs (feature `sim`): the engine on the simulated
#                               radio with the realistic home of firmware/fixtures/
#   sh scripts/qemu.sh --box    the image of the box (no `sim`): storage, network, `radio: none`
#   sh scripts/qemu.sh --box --storage blank|good|damaged|wl-damaged
#                               the box's image over one data partition (spec 087; a demo, not in
#                               validate.sh, about 75 s a kept run): blank (the default: formatted),
#                               good (a FAT made by wl_fatfsgen.py: mounted), damaged (its first
#                               16 KB overwritten: kept, not formatted, nothing else started; the
#                               two `storage:` lines are expected, no `network:`) and wl-damaged
#                               (the two copies of the wear-levelling's state overwritten: ESP-IDF
#                               writes a fresh state and the FAT of this fresh image mounts with its files: mounted;
#                               on a used box the fresh state is off by the moved spare sector:
#                               kept, the old position lost)
#
# Builds the firmware (release), assembles a 16 MB flash image (bootloader, partition table,
# application, and for the sim image a data partition already holding the realistic home, made on
# the host, D103; the box's stays blank unless `--storage` says otherwise, so its run formats it), starts QEMU (machine
# esp32, 2 MB of PSRAM, chip revision 3), and waits for the banner, the memory line, the `storage:`
# and `network:` lines and, for the sim image, the `engine:` line, which it prints. Exit 0 when they
# show and the engine's heap peak is at most 350 KB (decision D27, which replaced D20's 300 KB) and its internal RAM minimum
# free at least 64 KB (spec 015's reserve), every device of the home got a measure into the engine
# (`N devices (N reported)`), and the radio dropped no callback once the scenario started (`scenario:
# started`, logged when its clock starts after the first loop turn); exit 1 and the last 40 lines of the serial output when
# a limit is crossed, the firmware panics, reboots, or a line is missing within the time allowed.
# The sim image also runs an update's whole installation on the thread the radio image runs it on
# (D60): its three statuses must be right and at least 2 KB of that thread's stack stay unused; and
# one pull of a release from an in-memory fetcher on an `update-pull` thread of 20 KB (spec 039
# R10), its first answer cut after 40 KB and resumed with a `Range` request (spec 040 R6.8): status
# 200 and at least 1024 bytes of that stack unused, the resume touching an 8 KB stand-in for the
# TLS handshake (which QEMU cannot run) at its deepest point.
# The sim image is built with the scripts (`--features sim,scripts`, spec 041): after the `engine:`
# line it loads the `motion-light` script, starts the realistic home's three kept `motion-light` instances and runs the scenario again, then a script recursing as deep
# as its stack allows on the engine thread and on a `script` thread, and logs `recipes: script
# motion-light <KB> KB source; psram ...` (R6.2); the run fails when that line is missing, the
# three instances' peak passes 75 % of the script memory limit, the four instances' peak passes the limit, the internal RAM minimum is under
# 64 KB, or either stack keeps less than 2 KB unused. The box's image is checked to carry no QuickJS.
# QEMU is always stopped, also on Ctrl-C.
# Installs QEMU into firmware/.embuild/ at the first run (a download, like ESP-IDF's).
set -e
cd "$(dirname "$0")/.."
ROOT=$(pwd)

[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if [ -f "$HOME/export-esp.sh" ]; then
  . "$HOME/export-esp.sh"
else
  echo "qemu: the ESP32 toolchain is not set up (espup install, see README.md)." >&2
  exit 1
fi

fail() { echo "qemu: $1" >&2; exit 1; }
fw_fail() { fail "$1"; }
# The tools, the table, the image and the log checks shared with scripts/box.sh.
. "$ROOT/scripts/lib/firmware.sh"

VERSION=$(fw_version)
[ -n "$VERSION" ] || fail "cannot read the workspace version from Cargo.toml."

TARGET_DIR=firmware/target/xtensa-esp32-espidf/release

MODE=sim
STORAGE_KIND=blank
USAGE="usage: sh scripts/qemu.sh [--box [--storage blank|good|damaged|wl-damaged]]"
case "$1" in
  "") ;;
  --box)
    MODE=box
    shift
    case "$1" in
      "") ;;
      --storage)
        STORAGE_KIND=$2
        case "$STORAGE_KIND" in blank|good|damaged|wl-damaged) ;; *) fail "$USAGE" ;; esac
        [ $# -eq 2 ] || fail "$USAGE"
        ;;
      *) fail "$USAGE" ;;
    esac
    ;;
  *) fail "$USAGE" ;;
esac
KEPT=false
case "$STORAGE_KIND" in damaged) KEPT=true ;; esac
# Time allowed: 12 s of scenario time on a slow emulator (the box's image formats its blank
# partition first). The script phase plays the scenario three times more: 3 instances; 4 instances
# of motion-light with a script of 32 KB with 4; the eight scripts. The CI's runs took 350 to 524 s
# before the prefilled partition (spec 076).
if [ "$MODE" = sim ]; then TIMEOUT=600; elif $KEPT; then TIMEOUT=75; else TIMEOUT=60; fi

# QEMU's system libraries on macOS (Homebrew).
if [ "$(uname -s)" = "Darwin" ]; then
  LIBS="libgcrypt glib pixman sdl2 libslirp"
  # shellcheck disable=SC2086
  if ! command -v brew >/dev/null 2>&1 || ! brew list --formula $LIBS >/dev/null 2>&1; then
    echo "qemu: QEMU needs libraries from Homebrew. Run: brew install $LIBS" >&2
    exit 1
  fi
fi

echo "== Firmware build ($MODE image)"
if [ "$MODE" = sim ]; then
  (cd firmware && cargo build --release --features sim,scripts --quiet)
else
  (cd firmware && cargo build --release --quiet)
fi

# ESP-IDF's tools: the Python environment and ESP-IDF itself, downloaded by the firmware build.
fw_find_idf

find_qemu() { ls "$ESPRESSIF"/tools/qemu-xtensa/*/qemu/bin/qemu-system-xtensa 2>/dev/null | tail -n 1; }
QEMU=$(find_qemu)
if [ -z "$QEMU" ]; then
  echo "== Installing QEMU into firmware/.embuild (download)"
  IDF_TOOLS_PATH=$ESPRESSIF IDF_PATH=$IDF_PATH "$PY" "$IDF_PATH/tools/idf_tools.py" install qemu-xtensa
  QEMU=$(find_qemu)
  [ -n "$QEMU" ] || fail "QEMU is still missing after its installation."
fi

fw_find_bootloader "$TARGET_DIR"

# QuickJS is in the sim image (its script build) and not in the box's.
if [ "$MODE" = sim ]; then WANT_QJS=with; else WANT_QJS=without; fi
REASON=$(fw_check_quickjs "$TARGET_DIR/solite-firmware" "$MODE" "$WANT_QJS") || fail "$REASON"

WORK=firmware/target/qemu
mkdir -p "$WORK"
LOG=$WORK/serial.log
: > "$LOG"

# The partition table: firmware/partitions.csv (the one the box is flashed with), built here; the
# application goes at the offset of `ota_0` in the built table, read from it, not written here.
fw_find_tools
PARTITIONS=$WORK/partition-table.bin
fw_build_table firmware/partitions.csv "$PARTITIONS"

# The sim image's data partition, made on the host with the realistic home in it (spec 076, D103):
# the firmware mounts it as it is, neither formats it nor seeds it, which took 100 to 150 s of the
# emulator's slow flash before any measure. The files are the firmware's SEED (simulated.rs), each
# checked there. The box's image keeps a blank partition: it checks the first boot, which formats.
STORAGE=
if [ "$MODE" = sim ] || [ "$STORAGE_KIND" != blank ]; then
  STORAGE_OFFSET=$(fw_part "$PARTITIONS" storage 4)
  STORAGE_SIZE=$(fw_part "$PARTITIONS" storage 5)
  [ -n "$STORAGE_OFFSET" ] && [ -n "$STORAGE_SIZE" ] || fail "no storage partition in firmware/partitions.csv."
  rm -rf "$WORK/storage"
  mkdir -p "$WORK/storage"
  if [ "$MODE" = box ]; then
    # The box's partition: one small file, the network setting (the box's own default).
    printf '{"link":"auto"}\n' > "$WORK/storage/network.json"
  else
    SEED_FILES=$(sed -n '/^const SEED: /,/^];/s/^ *(\{0,1\}"\([a-z-]*\.json\)",.*/\1/p' firmware/src/simulated.rs)
    [ "$(printf '%s\n' "$SEED_FILES" | grep -c .)" -eq 5 ] || fail "cannot read the five SEED files of firmware/src/simulated.rs: $SEED_FILES"
    for f in $SEED_FILES; do
      # Each name is written from the fixture of the same name (`include_str!("../fixtures/<name>")`).
      grep -qF "include_str!(\"../fixtures/$f\")" firmware/src/simulated.rs \
        || fail "firmware/src/simulated.rs's SEED entry $f is not read from firmware/fixtures/$f."
      cp "firmware/fixtures/$f" "$WORK/storage/$f" || fail "firmware/fixtures/$f is missing."
    done
  fi
  "$PY" "$IDF_PATH/components/fatfs/wl_fatfsgen.py" --output_file "$WORK/storage.bin" \
    --partition_size "$(fw_bytes "$STORAGE_SIZE")" --sector_size 4096 --long_name_support \
    "$WORK/storage" >/dev/null || fail "the data partition's image could not be made (wl_fatfsgen.py)."
  # The damage (spec 087): the good image with bytes overwritten by zeros. `damaged`: the first
  # 16 KB (the FAT's boot sector and tables). `wl-damaged`: the two copies of the wear-levelling's
  # state, at the end of the partition (2 x 32 KB before the 4 KB config sector, as
  # solite_core::storage_mount::trailer_size computes them for this partition).
  PART_BYTES=$(fw_bytes "$STORAGE_SIZE")
  case "$STORAGE_KIND" in
    damaged)
      dd if=/dev/zero of="$WORK/storage.bin" bs=1024 count=16 conv=notrunc 2>/dev/null \
        || fail "cannot damage the data partition's image."
      ;;
    wl-damaged)
      dd if=/dev/zero of="$WORK/storage.bin" bs=1024 seek=$(((PART_BYTES - 0x11000) / 1024)) count=64 conv=notrunc 2>/dev/null \
        || fail "cannot damage the data partition's image."
      ;;
  esac
  STORAGE="$STORAGE_OFFSET $WORK/storage.bin"
fi

echo "== Flash image (16 MB)"
fw_elf2image "$TARGET_DIR/solite-firmware" "$WORK/app.bin"
# shellcheck disable=SC2086
$ESPTOOL --chip esp32 merge_bin --fill-flash-size 16MB -o "$WORK/flash.bin" \
  0x1000 "$BOOTLOADER" 0x8000 "$PARTITIONS" "$APP_OFFSET" "$WORK/app.bin" $STORAGE >/dev/null

# eFuses of a chip revision 3 (the values ESP-IDF's own `idf.py qemu` uses), so that the
# bootloader accepts CONFIG_ESP32_REV_MIN_3.
"$PY" -c "import binascii,sys; sys.stdout.buffer.write(binascii.unhexlify('00000000000000000000000000800000000000000000100000000000000000000000000000000000' + '0' * 168))" > "$WORK/efuse.bin"

QPID=
cleanup() {
  if [ -n "$QPID" ]; then
    kill "$QPID" 2>/dev/null || true
    wait "$QPID" 2>/dev/null || true
  fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

echo "== QEMU"
"$QEMU" -nographic -monitor none -machine esp32 -m 2M \
  -drive "file=$WORK/flash.bin,if=mtd,format=raw" \
  -drive "file=$WORK/efuse.bin,if=none,format=raw,id=efuse" \
  -global driver=nvram.esp32.efuse,property=drive,value=efuse \
  -global driver=timer.esp32.timg,property=wdt_disable,value=true \
  -serial "file:$LOG" </dev/null >/dev/null 2>"$WORK/qemu.err" &
QPID=$!

broken() { fw_broken "$LOG" qemu; }
ok() { fw_lines_ok "$LOG" "$MODE"; }
show_failure() {
  echo "qemu: $1" >&2
  echo "qemu: last 40 lines of the serial output:" >&2
  tail -n 40 "$LOG" >&2
  [ -s "$WORK/qemu.err" ] && { echo "qemu: QEMU said:" >&2; cat "$WORK/qemu.err" >&2; }
  exit 1
}

elapsed=0
while [ "$elapsed" -lt "$TIMEOUT" ]; do
  broken && show_failure "the firmware panicked or rebooted."
  kill -0 "$QPID" 2>/dev/null || show_failure "QEMU stopped by itself."
  # The prefilled partition is used as it is: no format, no seed (else the gain is lost unseen);
  # both show in the first seconds.
  if [ "$MODE" = sim ]; then
    grep -aq 'storage: formatted' "$LOG" && show_failure "the prefilled data partition did not mount: the firmware formatted it."
    grep -aq 'seed: realistic home written' "$LOG" && show_failure "the firmware seeded the realistic home: the prefilled data partition lacks it."
  fi
  # A script phase that ended in an error never logs its last line: say so now, not at the timeout.
  [ "$MODE" = sim ] && grep -aqE '^E \([0-9]+\) .*script phase' "$LOG" \
    && show_failure "the script phase failed: $(grep -aE '^E \([0-9]+\) .*script phase' "$LOG" | tail -n 1)"
  # The kept state (spec 087): the cannot-mount line, then the way out at 60 s, and no network.
  if $KEPT; then
    grep -aq 'storage: formatted' "$LOG" && show_failure "the firmware formatted a partition that holds data."
    grep -aq 'network: ' "$LOG" && show_failure "the firmware started its network on a partition it keeps."
    if grep -aq 'storage: cannot mount /data (.*), the partition holds data (at 0x[0-9a-f]*): kept, not formatted' "$LOG" \
      && grep -aq 'storage: kept unreadable; to recover: sh scripts/box.sh backup --out <folder>' "$LOG"; then
      sleep 3
      broken && show_failure "the firmware panicked or rebooted."
      grep -aF "solite $VERSION" "$LOG"
      grep -a 'memory: internal' "$LOG"
      grep -a 'storage: ' "$LOG"
      exit 0
    fi
    sleep 1
    elapsed=$((elapsed + 1))
    continue
  fi
  if [ "$MODE" = box ] && [ "$STORAGE_KIND" = blank ] && grep -aq 'storage: cannot mount' "$LOG"; then
    show_failure "the firmware kept a blank partition."
  fi
  if ok && { [ "$MODE" != sim ] || grep -aq 'script phase: owner of a block' "$LOG"; }; then
    # A short grace period: a reboot right after the banner must not pass.
    sleep 3
    broken && show_failure "the firmware panicked or rebooted."
    grep -aF "solite $VERSION" "$LOG"
    grep -a 'memory: internal' "$LOG"
    grep -a 'storage: ' "$LOG"
    grep -a 'network: ' "$LOG"
    if [ "$MODE" = box ]; then
      if [ "$STORAGE_KIND" = blank ]; then
        grep -aq 'storage: formatted (blank partition)' "$LOG" || show_failure "a blank partition was not formatted as 'blank partition'."
      else
        grep -aq 'storage: formatted' "$LOG" && show_failure "the good partition did not mount: the firmware formatted it."
      fi
      grep -a 'radio: none' "$LOG"
      exit 0
    fi
    echo "$(grep -a 'engine: ' "$LOG" | tail -n 1)"
    REASON=$(fw_check_engine "$LOG") || show_failure "$REASON"
    grep -a 'update check: ' "$LOG" | tail -n 1
    grep -a 'update: thread stack ' "$LOG" | tail -n 1
    grep -a 'update pull check: ' "$LOG" | tail -n 1
    grep -a 'update-pull: thread stack ' "$LOG" | tail -n 1
    REASON=$(fw_check_update_stack "$LOG") || show_failure "$REASON"
    grep -a 'recipes: script ' "$LOG" | tail -n 3
    grep -a 'script phase: ' "$LOG" | tail -n 2
    grep -a 'script sizes: ' "$LOG" | tail -n 2
    grep -a 'script phase: 8 scripts\|script phase: owner of a block' "$LOG" | tail -n 3
    REASON=$(fw_check_script_phase "$LOG") || show_failure "$REASON"
    grep -a 'script phase: install ' "$LOG" | tail -n 3
    grep -a 'recipe: thread stack ' "$LOG" | tail -n 1
    REASON=$(fw_check_recipe_install "$LOG") || show_failure "$REASON"
    exit 0
  fi
  sleep 1
  elapsed=$((elapsed + 1))
done
show_failure "the lines of the $MODE image did not all show within $TIMEOUT seconds."
