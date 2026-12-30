# Shared by scripts/qemu.sh and scripts/box.sh (source it, do not run it): the ESP32 tools, the
# partition table, the application image and the checks of a boot log.
#
# The caller sets ROOT (the repository's folder) and defines `fw_fail "<message>"`, which prints
# the message its own way and exits. Variables set here: ESPRESSIF, IDF_PATH, PY (ESP-IDF's
# Python), ESPTOOL, ESPEFUSE, GEN (commands, without `--chip`), APP_OFFSET, SLOT_BYTES.
#
# Tests point SOLITE_ESPRESSIF at a fake ESP-IDF tree instead of firmware/.embuild/espressif.

# The engine's limits, in KB (spec 016 R4.4): heap peak (D27) and internal RAM minimum free.
PEAK_LIMIT_KB=350
INTERNAL_MIN_KB=64
# The HTTP workers' stack kept unused after a pass through the interface's pages, in KB (spec 095:
# the box session's B7.9, read from the `heap:` line's `http stack`).
HTTP_STACK_MIN_KB=2
# The ceiling of an image's size, in percent of the ota_0 slot (spec 095): above it validate.sh
# fails, the box session's P5 is KO and release.sh refuses to sign. Raised by a decision, never by
# a silent edit.
SIZE_CEILING_PERCENT=90

# The version is the workspace's, not written anywhere else.
fw_version() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml"
}

# ESP-IDF's Python environment and ESP-IDF itself, downloaded by the firmware build.
fw_find_idf() {
  ESPRESSIF=${SOLITE_ESPRESSIF:-$ROOT/firmware/.embuild/espressif}
  IDF_PATH=$(ls -d "$ESPRESSIF"/esp-idf/*/ 2>/dev/null | tail -n 1)
  IDF_PATH=${IDF_PATH%/}
  PY=$(ls "$ESPRESSIF"/python_env/*/bin/python 2>/dev/null | tail -n 1)
  [ -n "$IDF_PATH" ] && [ -n "$PY" ] || fw_fail "ESP-IDF was not found in firmware/.embuild (build the firmware first)."
}

# The tools: esptool.py, espefuse.py and gen_esp32part.py from the PATH when there, else ESP-IDF's.
fw_find_tools() {
  if command -v esptool.py >/dev/null 2>&1 && command -v espefuse.py >/dev/null 2>&1 \
    && command -v gen_esp32part.py >/dev/null 2>&1; then
    ESPTOOL=esptool.py
    ESPEFUSE=espefuse.py
    GEN=gen_esp32part.py
    return 0
  fi
  fw_find_idf
  ESPTOOL="$PY -m esptool"
  ESPEFUSE="$PY -m espefuse"
  GEN="$PY $IDF_PATH/components/partition_table/gen_esp32part.py"
}

# The bytes of a size as the partition table prints it: 4M, 64K or 0x400000.
fw_bytes() {
  case "$1" in
    *M) echo $((${1%M} * 1048576)) ;;
    *K) echo $((${1%K} * 1024)) ;;
    *) echo $(($1)) ;;
  esac
}

# Builds the partition table from a CSV: $1 the CSV, $2 the binary. Sets APP_OFFSET and SLOT_BYTES
# (the offset and the size of `ota_0`, read from the built table, not written anywhere).
fw_build_table() {
  $GEN "$1" "$2" >/dev/null 2>&1 || fw_fail "firmware/partitions.csv does not build."
  APP_OFFSET=$(fw_part "$2" ota_0 4)
  [ -n "$APP_OFFSET" ] || fw_fail "no ota_0 slot in firmware/partitions.csv."
  SLOT_SIZE=$(fw_part "$2" ota_0 5)
  [ -n "$SLOT_SIZE" ] || fw_fail "no size for the ota_0 slot in firmware/partitions.csv."
  SLOT_BYTES=$(fw_bytes "$SLOT_SIZE")
}

# A field of a partition of a built table: $1 the table, $2 the partition, $3 the column (4 offset,
# 5 size).
fw_part() {
  $GEN "$1" 2>/dev/null | awk -F, -v n="$2" -v c="$3" '$1 == n { gsub(/ /, "", $c); print $c }'
}

# The bootloader: from the esp-idf-sys build folder whose bootloader was built last (a folder
# rebuilt in place keeps its own date, so the folder's date would mislead). $1 the target folder.
fw_find_bootloader() {
  BOOTLOADER=$(ls -t "$1"/build/esp-idf-sys-*/out/build/bootloader/bootloader.bin 2>/dev/null | head -n 1)
  [ -f "$BOOTLOADER" ] || fw_fail "bootloader not found in $1/build."
}

# The application image: $1 the ELF, $2 the .bin; refused when larger than the `ota_0` slot.
fw_elf2image() {
  $ESPTOOL --chip esp32 elf2image --flash_mode dio --flash_size 16MB -o "$2" "$1" >/dev/null \
    || fw_fail "esptool could not make the application image of $1."
  APP_SIZE=$(wc -c < "$2" | tr -d ' ')
  [ "$APP_SIZE" -le "$SLOT_BYTES" ] || fw_fail "app.bin ($APP_SIZE bytes) is larger than the ota_0 slot ($SLOT_BYTES bytes)."
}

# Whether an image is above the size ceiling (spec 095 R5.1): $1 its application image; needs
# SLOT_BYTES (fw_build_table). Exit 0 above, 1 not above, 2 when the file is missing. The rule is
# written here only.
fw_size_above_ceiling() {
  if [ ! -f "$1" ]; then echo "fw_size_above_ceiling: $1 not found" >&2; return 2; fi
  _size=$(wc -c < "$1" | tr -d ' ')
  [ $((_size * 100)) -gt $((SLOT_BYTES * SIZE_CEILING_PERCENT)) ]
}

# One line of the image sizes (spec 033 R7): $1 the image's name, $2 its application image; needs
# SLOT_BYTES (fw_build_table). `<name>: <n> KB, <p> % of the <s> KB ota_0 slot`, with a warning
# above 75 % of the slot and an error above the ceiling (spec 095).
fw_size_line() {
  size=$(wc -c < "$2" | tr -d ' ')
  line="$1: $((size / 1024)) KB, $((size * 100 / SLOT_BYTES)) % of the $((SLOT_BYTES / 1024)) KB ota_0 slot"
  [ $((size * 100)) -gt $((SLOT_BYTES * 75)) ] && line="$line WARNING: above 75 % of the slot"
  if fw_size_above_ceiling "$2"; then line="$line ERROR: above the $SIZE_CEILING_PERCENT % ceiling of the slot"; fi
  echo "$line"
}

# The verdict of the box session's P5 on an image (spec 095 R5.4): `OK <text>` or, above the size
# ceiling, `KO <text>`, the text being the size line without the image's name. $1 the name, $2 the
# application image.
fw_size_verdict() {
  _vline=$(fw_size_line "$1" "$2")
  if fw_size_above_ceiling "$2"; then echo "KO ${_vline#"$1": }"; else echo "OK ${_vline#"$1": }"; fi
}

# A broken boot. $1 the log, $2 the way to count resets: `qemu` (the ROM's reset line, "rst:", seen
# a second time) or `box` (one after the first banner `solite <version>`: the resets before it,
# from the port opening or the script's own reset, are not counted).
fw_broken() {
  grep -aqE 'Guru Meditation Error|abort\(\) was called|panicked at|stack overflow in task' "$1" && return 0
  if [ "$2" = box ]; then
    banner=$(grep -anF -m 1 "solite $(fw_version)" "$1" | cut -d: -f1)
    [ -n "$banner" ] || return 1
    [ "$(tail -n +"$((banner + 1))" "$1" | grep -ac 'rst:')" -ge 1 ]
  else
    [ "$(grep -ac 'rst:' "$1")" -ge 2 ]
  fi
}

# The count of the last `flash: <n> writes since boot` line of a log (spec 025 R2), 0 when there is
# none. $1 the log.
fw_flash_writes() {
  n=$(grep -aoE 'flash: [0-9]+ writes since boot' "$1" | tail -n 1 | sed -E 's/flash: ([0-9]+) .*/\1/')
  echo "${n:-0}"
}

# The lines that must show: the banner, the memory, the storage and the network; then the engine's
# (sim image) or `radio: none` (box image). $1 the log, $2 the mode, `sim` or `box`.
fw_lines_ok() {
  grep -aqF "solite $(fw_version)" "$1" && grep -aq 'memory: internal' "$1" \
    && grep -aq 'storage: /data, ' "$1" && grep -aq 'network: .* no link started' "$1" || return 1
  if [ "$2" = sim ]; then grep -aq 'engine: ' "$1"; else grep -aq 'radio: none' "$1"; fi
}

# The first of those lines that is missing, named ($1 the log, $2 the mode); empty when all show.
fw_missing_line() {
  grep -aqF "solite $(fw_version)" "$1" || { echo "the banner (solite $(fw_version))"; return; }
  grep -aq 'memory: internal' "$1" || { echo "the memory line (memory: internal ...)"; return; }
  grep -aq 'storage: /data, ' "$1" || { echo "the storage line (storage: /data, ...)"; return; }
  # The radio image starts its Wi-Fi link (spec 023 R1.2): its line has no `no link started`.
  if [ "$2" = radio ]; then
    grep -aqE 'network: (wifi|ethernet) \(setting ' "$1" || { echo "the network line (network: ...)"; return; }
  else
    grep -aq 'network: .* no link started' "$1" || { echo "the network line (network: ...)"; return; }
  fi
  case "$2" in
    sim) grep -aq 'engine: ' "$1" || echo "the engine line (engine: ...)" ;;
    radio) fw_missing_radio_line "$1" ;;
    *) grep -aq 'radio: none' "$1" || echo "the radio line (radio: none)" ;;
  esac
}

# The first line of the radio image that is missing, named ($1 the log); empty when all show.
# The link's lines first (spec 023 R8.1, spec 109): a `wifi:` line, unless the boot is on
# Ethernet (`network: ethernet (setting ...`, whose `ethernet:` lines come with the cable); after
# the first `wifi: connected` or `ethernet: address` line, a `serving: http://` line.
fw_missing_radio_line() {
  if ! grep -aq 'network: ethernet (setting ' "$1"; then
    grep -aq 'wifi: ' "$1" || { echo "the Wi-Fi line (wifi: ...)"; return; }
  fi
  connected=$(grep -anE -m 1 'wifi: connected|ethernet: address' "$1" | cut -d: -f1)
  if [ -n "$connected" ]; then
    tail -n +"$((connected + 1))" "$1" | grep -aq 'serving: http://' \
      || { echo "the serving line (serving: http://...)"; return; }
  fi
  grep -aq 'radio: uart [0-9]* baud' "$1" || { echo "the radio line (radio: uart <baud> baud)"; return; }
  grep -aq 'ezsp: ' "$1" || { echo "the ezsp line (ezsp: ...)"; return; }
  grep -aqE 'network: (formed|resumed)' "$1" || { echo "the network line (network: formed or resumed)"; return; }
  grep -aqE 'pairing: (open for|not opened)' "$1" || { echo "the pairing line (pairing: open for ... or pairing: not opened ...)"; return; }
  grep -aq 'serial: [0-9]* baud' "$1" || { echo "the serial line (serial: ... baud, due 240 s after the radio starts: run again with a larger --seconds)"; return; }
  grep -aq 'heap: internal' "$1" || echo "the heap line (heap: internal ..., due with the serial line: run again with a larger --seconds)"
}

# The radio image's log against its checks ($1 the log). Prints the reason and returns 1 when one
# fails; returns 0 when all hold. The banner counts a reboot even when the ROM's `rst:` lines are
# silenced (GPIO15 held low at reset).
fw_check_radio() {
  grep -aq 'no answer at any baud rate' "$1" && { echo "the radio answers at no speed (115200, 460800, 921600): see the failure ladder of spec 021 R8.3."; return 1; }
  grep -aq 'radio: stopped after' "$1" && { echo "the radio was restarted too often: $(grep -a 'radio: stopped after' "$1" | tail -n 1)"; return 1; }
  failed=$(grep -a 'pairing: failed:' "$1" | tail -n 1)
  [ -z "$failed" ] || { echo "the radio refused to open joining: $failed"; return 1; }
  grep -aq 'task_wdt' "$1" && { echo "a task watchdog fired (task_wdt)."; return 1; }
  refused=$(grep -a 'wifi: settings refused' "$1" | tail -n 1)
  [ -z "$refused" ] || { echo "the Wi-Fi settings were refused: $refused"; return 1; }
  [ "$(grep -acF "solite $(fw_version)" "$1")" -le 1 ] || { echo "the box rebooted (the banner shows more than once)."; return 1; }
  heap=$(grep -a 'heap: internal' "$1" | tail -n 1)
  [ -n "$heap" ] || return 0
  min=$(echo "$heap" | sed -n 's/.*heap: internal [0-9]* KB free (min \([0-9]*\) KB).*/\1/p')
  [ -n "$min" ] || { echo "cannot read the internal minimum from the heap line: $heap"; return 1; }
  [ "$min" -ge "$INTERNAL_MIN_KB" ] || { echo "the internal RAM minimum free is $min KB, below the $INTERNAL_MIN_KB KB reserve of decision D23."; return 1; }
  return 0
}

# The update's stack check of the sim image (D60, `firmware/src/update_check.rs`), $1 the log: the
# `update check:` line shows the three installations' statuses (200, 400, 400), and the `update`
# thread left at least UPDATE_STACK_MARGIN bytes of its stack unused, for the frames the box adds
# (the request's body reader and answer); and the pull's (see below). Prints the reason and returns 1 otherwise.
UPDATE_STACK_MARGIN=2048
PULL_STACK_MARGIN=1024
fw_check_update_stack() {
  check=$(grep -a 'update check: ' "$1" | tail -n 1)
  [ -n "$check" ] || { echo "the update check's line (update check: ...) is missing."; return 1; }
  echo "$check" | grep -qF 'valid 200, image changed 400, signature changed 400' \
    || { echo "the update check went wrong: ${check#*update check: }"; return 1; }
  unused=$(grep -aoE 'update: thread stack [0-9]+ of [0-9]+ bytes never used' "$1" | tail -n 1 \
    | sed -E 's/update: thread stack ([0-9]+) .*/\1/')
  [ -n "$unused" ] || { echo "the update thread's stack line (update: thread stack ...) is missing."; return 1; }
  [ "$unused" -ge "$UPDATE_STACK_MARGIN" ] || { echo "the update thread left $unused bytes of its stack unused, below the $UPDATE_STACK_MARGIN bytes kept for the box's request frames (D60)."; return 1; }
  # The pull of a release (spec 039 R10, spec 040 R6.8): one pull from an in-memory fetcher on an
  # `update-pull` thread, its first answer cut after 40 KB and resumed with a `Range` request,
  # status 200, and at least PULL_STACK_MARGIN of its 20480 bytes unused. The resume touches an
  # 8 KB stand-in for the TLS handshake (which QEMU cannot run) at its deepest point, so this one
  # rule replaces the 8192 bytes unused of the pull without a resume (D68).
  pull=$(grep -a 'update pull check: ' "$1" | tail -n 1)
  [ -n "$pull" ] || { echo "the pull check's line (update pull check: ...) is missing."; return 1; }
  echo "$pull" | grep -qF 'status 200' \
    || { echo "the pull check went wrong: ${pull#*update pull check: }"; return 1; }
  echo "$pull" | grep -qF 'resumes 1' \
    || { echo "the pull check did not resume its cut download once: ${pull#*update pull check: }"; return 1; }
  pull_unused=$(grep -aoE 'update-pull: thread stack [0-9]+ of [0-9]+ bytes never used' "$1" | tail -n 1 \
    | sed -E 's/update-pull: thread stack ([0-9]+) .*/\1/')
  [ -n "$pull_unused" ] || { echo "the update-pull thread's stack line (update-pull: thread stack ...) is missing."; return 1; }
  [ "$pull_unused" -ge "$PULL_STACK_MARGIN" ] || { echo "the update-pull thread left $pull_unused of its 20480 bytes unused, below the $PULL_STACK_MARGIN bytes kept after the resume's 8 KB handshake stand-in (spec 040 R6.8, D68)."; return 1; }
  return 0
}

# The impacts' storage check of the sim image (D128, `firmware/src/impacts_check.rs`), $1 the log:
# the `impacts check:` line is there and the calls lost at most IMPACTS_LOST_LIMIT bytes of the
# internal RAM. A thread started and joined per call lost 160 to 176 bytes each for good (about 34 KB
# for the 200 calls); the permanent `impacts` thread loses none. Prints the reason and returns 1
# otherwise.
IMPACTS_LOST_LIMIT=512
fw_check_impacts_leak() {
  line=$(grep -a 'impacts check: ' "$1" | tail -n 1)
  [ -n "$line" ] || { echo "the impacts check's line (impacts check: ...) is missing."; return 1; }
  lost=$(echo "$line" | sed -nE 's/.*bytes free, ([0-9]+) lost.*/\1/p')
  [ -n "$lost" ] || { echo "the impacts check went wrong: ${line#*impacts check: }"; return 1; }
  [ "$lost" -le "$IMPACTS_LOST_LIMIT" ] || { echo "the impacts' storage lost $lost bytes of internal RAM over its calls, above the $IMPACTS_LOST_LIMIT bytes allowed: a thread started per call leaks (D128)."; return 1; }
  return 0
}

# The NVS flags' check of the sim image (`firmware/src/flags_check.rs`), $1 the log: the
# `flags check: ok` line is there. Prints the reason and returns 1 otherwise.
fw_check_flags() {
  line=$(grep -a 'flags check: ' "$1" | tail -n 1)
  [ -n "$line" ] || { echo "the flags check's line (flags check: ...) is missing."; return 1; }
  case "$line" in
    *'flags check: ok'*) return 0 ;;
    *) echo "the flags check went wrong: ${line#*flags check: }"; return 1 ;;
  esac
}

# QuickJS in an image (spec 041): true when the ELF $1 holds it (`JS_NewRuntime`, which the linker
# keeps only when something calls it). The symbol table first (ESP-IDF's own `nm`, found beside its
# compiler); the bytes of the file when no `nm` is there.
fw_has_quickjs() {
  ESPRESSIF=${ESPRESSIF:-${SOLITE_ESPRESSIF:-$ROOT/firmware/.embuild/espressif}}
  nm=$(ls "$ESPRESSIF"/tools/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-nm 2>/dev/null | tail -n 1)
  if [ -n "$nm" ]; then
    "$nm" "$1" 2>/dev/null | grep -q ' JS_NewRuntime'
  else
    grep -aq 'JS_NewRuntime' "$1"
  fi
}

# No function of the ELF $1 both realigns its stack and reads an argument passed on the stack
# (D130, spec 101's box test): the Xtensa compiler realigns a frame that holds a local aligned
# over 16 bytes (a channel's `CachePadded` counters, 64) by moving `a1` up after `entry`, then
# reads an incoming stack argument from the moved `a1`, 0 to 63 bytes off its slot: the argument
# is garbage. A realigning function is `entry a1, N` with `and aX, a1, aY` and `add a1, a1, aZ`
# among its next six instructions. A stack argument is reached at an offset of N or more from
# `a1`: a load (`l32i aX, a1, M`), an address (`addi`/`addmi aX, a1, M`), or, past a load's
# 1020-byte range, `movi aY, M` then `add aX, a1, aY`. Fails closed: an ELF objdump cannot read,
# no function at all, or a function that masks `a1` in its first six instructions without the
# `add a1, a1, aZ` this check knows, or that moves `a1` there by `movsp`, `sub` or a positive `addi`
# (a realignment in another form, which it could not follow), fails. With fat LTO (spec 095) no function of the radio image realigns at all.
# Prints the reason and returns 1; ESP-IDF's own `objdump`, found beside its compiler, is needed.
fw_check_stack_args() {
  ESPRESSIF=${ESPRESSIF:-${SOLITE_ESPRESSIF:-$ROOT/firmware/.embuild/espressif}}
  objdump=$(ls "$ESPRESSIF"/tools/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-objdump 2>/dev/null | tail -n 1)
  [ -n "$objdump" ] || { echo "no xtensa-esp32-elf-objdump under $ESPRESSIF: cannot check the stack arguments."; return 1; }
  [ -f "$1" ] || { echo "the stack-argument check found no ELF at $1."; return 1; }
  _asm=$(mktemp "${TMPDIR:-/tmp}/solite-asm.XXXXXX")
  "$objdump" -d --no-show-raw-insn "$1" >"$_asm" 2>/dev/null || { rm -f "$_asm"; echo "objdump could not read $1."; return 1; }
  _found=$(python3 -I - "$_asm" <<'EOF'
import re, sys
asm = sys.argv[1]
NUM = r"(0x[0-9a-f]+|-?\d+)"
name = frame = None
body = []
functions = 0
realigning = []
unknown = []
found = []
def close():
    global functions
    if name is None or frame is None:
        return
    functions += 1
    head = " ".join(body[:6])
    masks = re.search(r"\band\s+a\d+, (a1, a\d+|a\d+, a1)\b", head)
    known = re.search(r"\badd(\.n)?\s+a1, (a1, a\d+|a\d+, a1)\b", head)
    other = re.search(r"\b(movsp\s+a1,|sub\s+a1,|addi(\.n)?\s+a1, a1, [1-9])", head)
    if (masks and not known) or other:
        unknown.append(name)
    if not (masks and known):
        return
    realigning.append(name)
    after = next(i for i, l in enumerate(body[:6]) if re.search(r"\badd(\.n)?\s+a1, (a1, a\d+|a\d+, a1)\b", l)) + 1
    movi = {}
    for line in body[after:]:
        m = re.match(r"movi(\.n)?\s+(a\d+), " + NUM + r"$", line)
        if m:
            movi[m.group(2)] = int(m.group(3), 0)
            continue
        m = re.match(r"l(32|16[su]|8u)i(\.n)?\s+a\d+, a1, " + NUM, line) or re.match(r"addmi?\s+a\d+, a1, " + NUM, line) \
            or re.match(r"addi(\.n)?\s+a\d+, a1, " + NUM, line)
        if m and int(m.groups()[-1], 0) >= frame:
            found.append(name); return
        m = re.match(r"add(\.n)?\s+(a\d+), a1, (a\d+)$", line) or re.match(r"add(\.n)?\s+(a\d+), (a\d+), a1$", line)
        if m and m.group(2) != "a1" and movi.get(m.group(3), -1) >= frame:
            found.append(name); return
        m = re.match(r"\S+\s+(a\d+)", line)
        if m:
            movi.pop(m.group(1), None)
for line in open(asm):
    m = re.match(r"^[0-9a-f]+ <(.+)>:", line)
    if m:
        close()
        name, frame, body = m.group(1), None, []
        continue
    m = re.match(r"^\s*[0-9a-f]+:\s+(.*)", line)
    if not m or name is None:
        continue
    text = m.group(1).strip()
    e = re.match(r"entry\s+a1, " + NUM, text)
    if e and frame is None:
        frame = int(e.group(1), 0)
    elif frame is not None:
        body.append(text)
close()
if functions == 0:
    print("NOFUNC"); sys.exit(0)
if unknown:
    print("UNKNOWN " + " ".join(unknown)); sys.exit(0)
print("\n".join(found))
EOF
) || { rm -f "$_asm"; echo "the stack-argument check could not read $1."; return 1; }
  rm -f "$_asm"
  case $_found in
    NOFUNC) echo "the stack-argument check found no function in $1's disassembly."; return 1 ;;
    UNKNOWN*) echo "a function masks its stack pointer in a form the stack-argument check does not follow (${_found#UNKNOWN }): extend the check before trusting it (D130)."; return 1 ;;
  esac
  [ -z "$_found" ] || { echo "a function realigns its stack and reads an argument passed on the stack (the argument is read off its slot, D130): $_found. Move the over-aligned local into a function of its own (#[inline(never)]), or pass fewer arguments."; return 1; }
  return 0
}

# The measuring and the box's images carry no QuickJS, the radio image and the QEMU image's script
# build do: $1 the ELF, $2 the image's name, $3 `with` or `without`. Prints the reason and returns 1
# when it is not so (a search that finds nothing anywhere would pass for the wrong reason).
fw_check_quickjs() {
  if fw_has_quickjs "$1"; then found=with; else found=without; fi
  [ "$found" = "$3" ] || { echo "the $2 image is $found QuickJS (JS_NewRuntime in its symbols), it must be $3."; return 1; }
  return 0
}

# No image but the QEMU script build carries a script (spec 042 R3.10): $1 the ELF, $2 the image's
# name, $3 `with` or `without` the id `id: "motion-light"` of the script's source. The QEMU
# image reads that source for its own phase, so it is the positive control of the search (a search
# that finds nothing anywhere would pass for the wrong reason). Prints the reason and returns 1
# when it is not so.
fw_check_script_source() {
  if grep -aqF 'id: "motion-light"' "$1"; then found=with; else found=without; fi
  [ "$found" = "$3" ] || { echo "the $2 image is $found the source of motion-light (id: \"motion-light\" in its ELF), it must be $3: no script is built into an image."; return 1; }
  return 0
}

# The install step of the QEMU image's script phase (spec 042, `firmware/src/script_phase.rs`), $1
# the log: `script phase: install 200, boot load ok, uninstall 200` is there, and every `recipe:
# thread stack <n> of 20480 bytes never used` line (one per job) keeps at least RECIPE_STACK_MARGIN
# bytes unused, and `script phase: install schedule-on-off: internal RAM dip <n> KB` is at most
# RECIPE_LOAD_DIP_KB. Prints the reason and returns 1 otherwise.
RECIPE_STACK_MARGIN=2048
# The most the internal RAM falls while schedule-on-off (20 slots, texts in two languages) installs:
# 42 KB in QEMU (motion-light: 45 KB, the catalogue and the download), over 94 KB at its load alone before spec 056's
# fix of the definition's trees.
RECIPE_LOAD_DIP_KB=60
fw_check_recipe_install() {
  step=$(grep -a 'script phase: install ' "$1" | tail -n 1)
  [ -n "$step" ] || { echo "the install step's line (script phase: install ...) is missing."; return 1; }
  echo "$step" | grep -qF 'install 200, boot load ok, uninstall 200' \
    || { echo "the install step went wrong: ${step#*script phase: }"; return 1; }
  dip=$(grep -a 'script phase: install schedule-on-off: internal RAM dip ' "$1" | tail -n 1 | sed -E 's/.*dip ([0-9]+) KB.*/\1/')
  [ -n "$dip" ] || { echo "the install step's line for schedule-on-off (internal RAM dip) is missing."; return 1; }
  [ "$dip" -le "$RECIPE_LOAD_DIP_KB" ] || { echo "installing schedule-on-off took $dip KB of the internal RAM at its lowest, above the $RECIPE_LOAD_DIP_KB KB kept (the definition's trees, spec 056)."; return 1; }
  lines=$(grep -aoE 'recipe: thread stack [0-9]+ of 20480 bytes never used' "$1")
  [ -n "$lines" ] || { echo "the recipe thread's stack line (recipe: thread stack ...) is missing."; return 1; }
  least=$(echo "$lines" | sed -E 's/recipe: thread stack ([0-9]+) .*/\1/' | sort -n | head -n 1)
  [ "$least" -ge "$RECIPE_STACK_MARGIN" ] || { echo "the recipe thread left $least of its 20480 bytes unused, below the $RECIPE_STACK_MARGIN bytes kept."; return 1; }
  return 0
}

# The script phase of the QEMU image (spec 041 R6.2, `firmware/src/script_phase.rs`), $1 the log:
# the `recipes: script motion-light ...` line is there, the internal RAM's minimum is at
# least INTERNAL_MIN_KB, the engine thread keeps at least ENGINE_STACK_MARGIN bytes of its 16 KB
# unused (it runs no script since spec 099), the `api` thread API_STACK_MARGIN of its 16 KB, the
# `script` thread (the recipes' task) SCRIPT_STACK_MARGIN of its 32 KB, the home's heap with the realistic home's three instances running
# (`heap peak <n> KB` of the line: free before the engine started minus the lowest free of the phase)
# is at most SCRIPT_PHASE_HEAP_LIMIT_KB, the 32 KB script's instances (`script sizes: big-recipe`, spec 053) peak under the limit, the depth script called the engine at its deepest on both (and the
# create on the script thread answered 201), the three instances' peak (`script sizes:` line, in bytes) is at
# most 75 % of the script memory limit (SCRIPT_MEMORY_LIMIT in the core), and the four instances' peak
# (same line, spec 076) at most that limit. Prints the reason and
# returns 1 otherwise.
# D27's 350 KB for the engine plus the 224 KB share of one recipe (spec 046 R8, D81) plus what the
# engine's one runtime adds (spec 058, D88), measured in QEMU: the empty context kept first, 26,308
# bytes (`script phase: runtime anchor`), and the heap's header of the blocks of a share (the owner
# of each block is in QuickJS's own header since spec 098, the 4-byte prefix of 9,413 blocks,
# 37,652 bytes, is gone: the heap's real use only fell), so about 11 KB for a share of 224 KB:
# 574 + 26 + 11 = 611, 612 rounded up (596 KB read).
SCRIPT_PHASE_HEAP_LIMIT_KB=612
SCRIPT_STACK_MARGIN=2048
# The engine's 16 KB and the `api` thread's 16 KB (spec 099, D124): 4 KB unused at the most that
# the realistic home's scenario and the deepest write (a body nested at the router's depth guard) leave.
ENGINE_STACK_MARGIN=4096
API_STACK_MARGIN=4096
# What the runtime may hold beyond the empty context kept first once the eight scripts are unloaded
# (spec 098): 7,688 bytes measured, 12 KB kept.
RUNTIME_LEFT_AFTER_UNLOAD=12288
fw_check_script_phase() {
  line=$(grep -a 'recipes: script motion-light .* KB source; psram' "$1" | tail -n 1)
  [ -n "$line" ] || { echo "the script phase's line (recipes: script motion-light ... KB source; psram ...) is missing."; return 1; }
  min=$(echo "$line" | sed -n 's/.*internal +[0-9]* KB (min \([0-9]*\) KB free).*/\1/p')
  [ -n "$min" ] || { echo "cannot read the internal minimum from the script line: $line"; return 1; }
  [ "$min" -ge "$INTERNAL_MIN_KB" ] || { echo "the internal RAM minimum free is $min KB during the script phase, below the $INTERNAL_MIN_KB KB kept for the network."; return 1; }
  engine=$(echo "$line" | sed -n 's/.*engine stack \([0-9]*\) of [0-9]* unused.*/\1/p')
  script=$(echo "$line" | sed -n 's/.*script thread stack \([0-9]*\) of [0-9]* unused.*/\1/p')
  api=$(echo "$line" | sed -n 's/.*api thread stack \([0-9]*\) of [0-9]* unused.*/\1/p')
  [ -n "$engine" ] && [ -n "$script" ] && [ -n "$api" ] || { echo "cannot read the stacks from the script line: $line"; return 1; }
  heap=$(echo "$line" | sed -n 's/.*; heap peak \([0-9]*\) KB.*/\1/p')
  [ -n "$heap" ] || { echo "cannot read the heap peak from the script line: $line"; return 1; }
  [ "$heap" -le "$SCRIPT_PHASE_HEAP_LIMIT_KB" ] || { echo "the heap peaks at $heap KB with the home's instances running, above the $SCRIPT_PHASE_HEAP_LIMIT_KB KB of the script phase (spec 046)."; return 1; }
  [ "$engine" -ge "$ENGINE_STACK_MARGIN" ] || { echo "the engine thread keeps $engine bytes of its 16 KB stack unused, below $ENGINE_STACK_MARGIN."; return 1; }
  [ "$script" -ge "$SCRIPT_STACK_MARGIN" ] || { echo "the script thread keeps $script bytes of its stack unused, below $SCRIPT_STACK_MARGIN."; return 1; }
  [ "$api" -ge "$API_STACK_MARGIN" ] || { echo "the api thread keeps $api bytes of its stack unused with the deepest write (a body nested at the depth guard's limit), below $API_STACK_MARGIN."; return 1; }
  # The recursion reached the engine at its deepest on the `script` thread (the router's create on
  # the `api` thread, the start on the recipes' task) and the create answered 201: a stack that is
  # only "unused" because the script never got there would pass the margin for the wrong reason.
  depth_line=$(grep -a "script phase: script thread, " "$1" | tail -n 1)
  called=$(echo "$depth_line" | sed -n 's/.*engine called at \([0-9]*\).*/\1/p')
  [ -n "$called" ] || { echo "cannot read where the depth script called the engine on the script thread: $depth_line"; return 1; }
  [ "$called" -gt 0 ] || { echo "the depth script never called the engine at its deepest on the script thread (engine called at 0)."; return 1; }
  post=$(grep -a 'script phase: script thread, POST status' "$1" | tail -n 1 | sed -n 's/.*POST status \([0-9]*\),.*/\1/p')
  [ "$post" = 201 ] || { echo "the create of the depth script through the api thread and the script thread answered ${post:-nothing}, not 201."; return 1; }
  api_line=$(grep -a 'script phase: api thread, POST status' "$1" | tail -n 1)
  [ -n "$api_line" ] || { echo "the api thread's line (script phase: api thread, POST status ...) is missing."; return 1; }
  limit=$(sed -n 's/^pub const SCRIPT_MEMORY_LIMIT: usize = \([0-9]*\) \* 1024;/\1/p' "$ROOT/crates/core/src/recipes/script/limits.rs")
  [ -n "$limit" ] || { echo "cannot read SCRIPT_MEMORY_LIMIT from the core."; return 1; }
  sizes=$(grep -a 'script sizes: motion-light' "$1" | tail -n 1)
  peak3=$(echo "$sizes" | sed -n 's/.*3 instances [0-9]* B (peak \([0-9]*\) B).*/\1/p')
  [ -n "$peak3" ] || { echo "cannot read the three instances' peak from the sizes line: $sizes"; return 1; }
  # Four instances, the most one script holds: its worst case, held under the share (spec 076, D103).
  peak4=$(echo "$sizes" | sed -n 's/.*4 instances [0-9]* B (peak \([0-9]*\) B).*/\1/p')
  [ -n "$peak4" ] || { echo "cannot read the four instances' peak from the sizes line: $sizes"; return 1; }
  [ "$peak4" -le $((limit * 1024)) ] || { echo "four motion-light instances peak at $peak4 bytes, above the $limit KB script memory limit."; return 1; }
  big=$(grep -a 'script sizes: big-recipe' "$1" | tail -n 1)
  peak_big=$(echo "$big" | sed -n 's/.*instances [0-9]* B (peak \([0-9]*\) B).*/\1/p')
  [ -n "$peak_big" ] || { echo "cannot read the peak of the 32 KB script's instances from its sizes line (script sizes: big-recipe): $big"; return 1; }
  [ "$peak_big" -le $((limit * 1024)) ] || { echo "the 32 KB script with its instances peaks at $peak_big bytes, above the $limit KB script memory limit (spec 053)."; return 1; }
  # Eight scripts in the engine's one runtime (spec 058): all loaded, the runtime under its limit,
  # the internal RAM over its floor while they load and run.
  eight=$(grep -a 'script phase: 8 scripts [0-9]* loaded' "$1" | tail -n 1)
  [ -n "$eight" ] || { echo "the eight scripts' line (script phase: 8 scripts ... loaded) is missing."; return 1; }
  [ "$(echo "$eight" | sed -n 's/.*8 scripts \([0-9]*\) loaded.*/\1/p')" = 8 ] || { echo "not all eight scripts are loaded: $eight"; return 1; }
  shared=$(sed -n 's/^pub const SHARED_MEMORY_LIMIT: usize = \([0-9]*\) \* 1024;/\1/p' "$ROOT/crates/core/src/recipes/mod.rs")
  [ -n "$shared" ] || { echo "cannot read SHARED_MEMORY_LIMIT from the core."; return 1; }
  runtime_total=$(echo "$eight" | sed -n 's/.*runtime \([0-9]*\) B of.*/\1/p')
  [ -n "$runtime_total" ] && [ "$runtime_total" -le $((shared * 1024)) ] || { echo "the eight scripts' runtime holds ${runtime_total:-?} bytes, above the $shared KB limit: $eight"; return 1; }
  # The install rule's criterion (spec 088, R9): the runtime less the smallest share is at most the
  # limit less the admission room (160 KB), or the last of the eight would not have been admitted.
  admission=$(grep -a 'script phase: admission ' "$1" | tail -n 1)
  [ -n "$admission" ] || { echo "the admission line (script phase: admission ...) is missing."; return 1; }
  adm_before=$(echo "$admission" | sed -n 's/.*smallest share \([0-9]*\) B, limit.*/\1/p')
  adm_room=$(echo "$admission" | sed -n 's/.*limit - 160 KB \([0-9]*\) B.*/\1/p')
  [ -n "$adm_before" ] && [ -n "$adm_room" ] || { echo "cannot read the admission line: $admission"; return 1; }
  [ "$adm_before" -le "$adm_room" ] || { echo "the last of the eight scripts would not have been admitted: the runtime less the smallest share holds $adm_before bytes, above the $adm_room of the limit less 160 KB."; return 1; }
  # The books of 16 instances at every bound (spec 088): the internal RAM keeps its floor with them.
  books_min=$(grep -a 'script phase: books of 16 instances at every bound internal RAM' "$1" | tail -n 1 | sed -n 's/.*RAM \([0-9]*\) KB free at the lowest.*/\1/p')
  [ -n "$books_min" ] || { echo "the books' line (script phase: books of 16 instances at every bound internal RAM ...) is missing."; return 1; }
  [ "$books_min" -ge "$INTERNAL_MIN_KB" ] || { echo "the internal RAM falls to $books_min KB with the books of 16 instances at every bound, below the $INTERNAL_MIN_KB KB kept for the network."; return 1; }
  eight_min=$(grep -a 'script phase: 8 scripts internal RAM' "$1" | tail -n 1 | sed -n 's/.*RAM \([0-9]*\) KB free at the lowest.*/\1/p')
  [ -n "$eight_min" ] && [ "$eight_min" -ge "$INTERNAL_MIN_KB" ] || { echo "the internal RAM falls to ${eight_min:-?} KB with eight scripts, below the $INTERNAL_MIN_KB KB kept for the network."; return 1; }
  [ $((peak3 * 100)) -le $((limit * 1024 * 75)) ] || { echo "three motion-light instances peak at $peak3 bytes, above 75 % of the $limit KB script memory limit."; return 1; }
  # Spec 098: the room above the eight scripts never shrinks (heap headers counted in both), the
  # runtime returns to at most the empty context's bytes plus 12 KB when they are unloaded, no block is freed under an
  # owner nobody was given, the heap's drop for a next context is counted, the patch's header
  # test and the shim's compile under 12 KB pass on this build.
  room=$(grep -a 'script phase: room above the 8 scripts ' "$1" | tail -n 1)
  [ -n "$room" ] || { echo "the room line (script phase: room above the 8 scripts ...) is missing."; return 1; }
  room_after=$(echo "$room" | sed -n 's/.*8 scripts \([0-9]*\) B, honest before.*/\1/p')
  room_before=$(echo "$room" | sed -n 's/.*honest before \([0-9]*\) B.*/\1/p')
  [ -n "$room_after" ] && [ -n "$room_before" ] || { echo "cannot read the room line: $room"; return 1; }
  [ "$room_after" -ge "$room_before" ] || { echo "the room above the eight scripts is $room_after bytes, below the $room_before it was before spec 098 (heap headers counted in both)."; return 1; }
  unload=$(grep -a 'script phase: after unload runtime ' "$1" | tail -n 1)
  [ -n "$unload" ] || { echo "the line after the unload (script phase: after unload runtime ...) is missing."; return 1; }
  un_runtime=$(echo "$unload" | sed -n 's/.*after unload runtime \([0-9]*\) B,.*/\1/p')
  un_anchor=$(echo "$unload" | sed -n 's/.*anchor \([0-9]*\) B,.*/\1/p')
  un_books=$(echo "$unload" | sed -n 's/.*books \([0-9]*\) B,.*/\1/p')
  un_foreign=$(echo "$unload" | sed -n 's/.*foreign owners \([0-9]*\).*/\1/p')
  [ -n "$un_runtime" ] && [ -n "$un_anchor" ] && [ -n "$un_books" ] && [ -n "$un_foreign" ] || { echo "cannot read the line after the unload: $unload"; return 1; }
  # The runtime keeps a little of its own after eight contexts came and went (the atoms and the
  # tables they grew, which QuickJS never shrinks): 7,688 bytes in QEMU (33,964 against the
  # anchor's 26,276); a recipe's share left charged would be 50 KB or more.
  [ "$un_runtime" -le $((un_anchor + RUNTIME_LEFT_AFTER_UNLOAD)) ] || { echo "the runtime holds $un_runtime bytes after the eight scripts are unloaded, more than the $un_anchor of the empty context kept first and the $RUNTIME_LEFT_AFTER_UNLOAD it keeps of its own: something stayed charged."; return 1; }
  [ "$un_books" = 0 ] || { echo "$un_books bytes of books are still charged after the eight scripts are unloaded."; return 1; }
  [ "$un_foreign" = 0 ] || { echo "$un_foreign blocks were freed under an owner nobody was given (a corrupt block header)."; return 1; }
  study=$(grep -a 'engine study: next context heap drop ' "$1" | tail -n 1)
  [ -n "$study" ] || { echo "the engine study's heap drop line (engine study: next context heap drop ...) is missing."; return 1; }
  study_drop=$(echo "$study" | sed -n 's/.*heap drop \([0-9]*\) B,.*/\1/p')
  study_counted=$(echo "$study" | sed -n 's/.*counted \([0-9]*\) B.*/\1/p')
  [ -n "$study_drop" ] && [ -n "$study_counted" ] || { echo "cannot read the engine study's heap drop line: $study"; return 1; }
  [ "$study_counted" -ge "$study_drop" ] || { echo "the allocator counted $study_counted bytes for a next context where the heap lost $study_drop: HEAP_BLOCK_OVERHEAD is too small."; return 1; }
  grep -aq 'engine study: header self-test ok' "$1" || { echo "the vendored QuickJS's header self-test did not pass (engine study: header self-test ok is missing)."; return 1; }
  grep -aq 'engine study: shim compiles under 12288 B: ok' "$1" || { echo "the shim does not compile under 12288 B of stack (engine study: shim compiles under 12288 B: ok is missing)."; return 1; }
  return 0
}

# The engine's line against its limits ($1 the log). Prints the reason and returns 1 when a limit
# is crossed; returns 0 and sets ENGINE when all hold.
fw_check_engine() {
  ENGINE=$(grep -a 'engine: ' "$1" | tail -n 1)
  PEAK=$(echo "$ENGINE" | sed -n 's/.*(peak \([0-9]*\) KB).*/\1/p')
  INTERNAL_MIN=$(echo "$ENGINE" | sed -n 's/.*internal [0-9]* KB free (min \([0-9]*\) KB).*/\1/p')
  [ -n "$PEAK" ] && [ -n "$INTERNAL_MIN" ] || { echo "cannot read the peak and the internal minimum from the engine line."; return 1; }
  [ "$PEAK" -le "$PEAK_LIMIT_KB" ] || { echo "the engine's heap peak is $PEAK KB, above the $PEAK_LIMIT_KB KB of decision D27."; return 1; }
  DEVICES=$(echo "$ENGINE" | sed -n 's/^.*engine: \([0-9]*\) devices (\([0-9]*\) reported).*/\1/p')
  REPORTED=$(echo "$ENGINE" | sed -n 's/^.*engine: \([0-9]*\) devices (\([0-9]*\) reported).*/\2/p')
  [ -n "$DEVICES" ] && [ -n "$REPORTED" ] || { echo "cannot read the reported devices from the engine line."; return 1; }
  [ "$REPORTED" -eq "$DEVICES" ] || { echo "only $REPORTED of the $DEVICES devices got a measure into the engine."; return 1; }
  grep -aq 'scenario: started' "$1" || { echo "the scenario never started."; return 1; }
  DROPPED=$(sed -n '/scenario: started/,$p' "$1" | grep -ac 'callback queue full' || true)
  [ "$DROPPED" -eq 0 ] || { echo "the radio dropped $DROPPED callbacks while the scenario played."; return 1; }
  [ "$INTERNAL_MIN" -ge "$INTERNAL_MIN_KB" ] || { echo "the internal RAM minimum free is $INTERNAL_MIN KB, below the $INTERNAL_MIN_KB KB kept for the network."; return 1; }
  return 0
}
