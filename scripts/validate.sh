#!/bin/sh
# The verdict, one command: docs, format, lint, types, the Sowel contract, tests, UI budget, the four ESP32 firmware
# images (the box's, the one QEMU runs, the measuring one, the radio one) and the engine's run in QEMU.
# The dependency audit, which reads online databases, is a group of its own (`--only audit`).
# QuickJS (script recipes, spec 041) is in the radio image and the QEMU image's script build only: a
# symbol search of each ELF proves the box's, the plain sim and the measuring images carry none.
#
#   sh scripts/validate.sh          everything (before a commit, in the nightly CI)
#   sh scripts/validate.sh --fast   the quick checks only (the pre-commit hook): docs, format, lint
#   sh scripts/validate.sh --only rust|ui|firmware|qemu
#                                   one group of the verdict, for the CI's parallel jobs: the four
#                                   together are exactly the full run (qemu: the engine's run in QEMU)
#   sh scripts/validate.sh --only audit
#                                   the dependency audit (spec 079, D107), alone, whatever the change
#                                   and the other options: cargo-deny on both Rust trees (deny.toml),
#                                   npm audit (high and above) in the three npm folders; the CI's
#                                   fifth job, on every run; no other run includes it
#   sh scripts/validate.sh --only e2e
#                                   opt-in, in no other run and not in the CI (it needs a browser):
#                                   the simulated path driven in headless Chromium
#   sh scripts/validate.sh --changed [--base <ref>]
#                                   the development loop: the quick checks and the tests of the
#                                   groups the change touches (`scripts/scope.sh`), no firmware build,
#                                   no slow test, no QEMU; the UI's tests related to the changed files
#   sh scripts/validate.sh --pre-merge [--base <ref>] [--only rust|ui|firmware|qemu]
#                                   the pull request's verdict, scaled to the change (spec 074,
#                                   D102): docs only, the quick checks; the groups the change
#                                   touches, the firmware images it can change, QEMU when it can move
#                                   the engine's memory, the slow Rust tests at the critical level
#                                   (a path where a fault reaches the box), the tests of the box's
#                                   shell scripts when they change. main and the nightly run everything
#   sh scripts/validate.sh --skip-slow [--only rust|ui|firmware|qemu]
#                                   the same without the slow checks: the Rust tests marked
#                                   `#[ignore = "slow: ..."]` and the engine's run in QEMU (the
#                                   pull-request CI); the full run (the Mac, the nightly CI) has them
#
# Green only when every step is. Never weaken a step to get green: fix the cause.
set -e
cd "$(dirname "$0")/.."

# Tools installed in the user's folder (rustup, espup) are not always on the PATH of a hook.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

fast=false
slow=true
only=""
mode=""
base="origin/main"
while [ $# -gt 0 ]; do
  case "$1" in
    --fast) fast=true; shift ;;
    --skip-slow) slow=false; shift ;;
    --changed) mode=changed; slow=false; shift ;;
    --pre-merge) mode=pre-merge; shift ;;
    --base) base="$2"; shift 2 ;;
    --only)
      only="$2"
      case "$only" in rust | ui | firmware | qemu | e2e | audit) ;; *) echo "validate: --only takes rust, ui, firmware, qemu, e2e or audit" >&2; exit 2 ;; esac
      shift 2
      ;;
    *) echo "validate: unknown option $1 (--fast, --skip-slow, --changed, --pre-merge, --base <ref>, --only <group>)" >&2; exit 2 ;;
  esac
done

# The audit group (spec 079, D107): it reads RustSec's database and npm's registry, so an advisory
# published today turns it red with no change here. It runs before the scope, whatever the files
# changed and the other options, and stops at the first check that fails, with its exit status.
# cargo-deny runs `cargo metadata` from each manifest's folder, where rustup would take
# firmware/rust-toolchain.toml's `esp` channel (not installed by the CI's audit job, and not
# needed to read a lockfile): RUSTUP_TOOLCHAIN holds the root's channel for both trees.
if [ "$only" = audit ]; then
  deny_version=$(sed -n 's/^ *DENY_VERSION: *//p' .github/workflows/ci.yml 2>/dev/null | head -n 1)
  if ! command -v cargo-deny >/dev/null 2>&1; then
    echo "validate: cargo-deny is missing. Install it: cargo install cargo-deny --locked --version ${deny_version:-<DENY_VERSION of .github/workflows/ci.yml>}" >&2
    exit 1
  fi
  toolchain=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml 2>/dev/null | head -n 1)
  if [ -z "$toolchain" ]; then
    echo "validate: rust-toolchain.toml names no channel: the audit needs the root's toolchain" >&2
    exit 1
  fi
  for manifest in Cargo.toml firmware/Cargo.toml; do
    printf '\n== Audit: the Rust dependencies of %s (toolchain %s)\n' "$manifest" "$toolchain"
    RUSTUP_TOOLCHAIN="$toolchain" cargo-deny --manifest-path "$manifest" --config deny.toml --locked check
  done
  for dir in ui tools/z2m-coverage tools/e2e; do
    printf '\n== Audit: the npm packages of %s\n' "$dir"
    (cd "$dir" && npm audit --audit-level=high)
  done
  printf '\nvalidate --only audit: OK\n'
  exit 0
fi

# --changed and --pre-merge: the groups, the level, the images and the box's script tests from the
# change's files (scripts/scope.sh). Every other run takes everything.
touched="rust ui firmware qemu"
images=all
tools=yes
docs_only=false
if [ -n "$mode" ]; then
  scope=$(sh scripts/scope.sh "$base")
  touched=$(printf '%s\n' "$scope" | sed -n 's/^groups: *//p')
  level=$(printf '%s\n' "$scope" | sed -n 's/^level: *//p')
  images=$(printf '%s\n' "$scope" | sed -n 's/^images: *//p')
  tools=$(printf '%s\n' "$scope" | sed -n 's/^tools: *//p')
  printf 'validate --%s: groups [%s], level %s, images %s, tools %s (from the files since %s)\n' "$mode" "$touched" "$level" "$images" "$tools" "$base"
  if [ "$mode" = pre-merge ]; then
    case "$level" in
      docs) docs_only=true ;;
      normal) slow=false ;;
      critical) slow=true ;;
    esac
  fi
  if [ -n "$only" ] && ! printf ' %s ' "$touched" | grep -q " $only "; then
    # The rust third still checks the docs: every change has some.
    if [ "$only" = rust ]; then
      touched="rust"
      docs_only=true
    else
      printf 'validate: the %s group is not touched by this change: skipped\n' "$only"
      exit 0
    fi
  fi
fi
$docs_only && fast=true
# True when the group is part of this run: named by --only (or every group), and touched.
want() {
  { [ -z "$only" ] || [ "$only" = "$1" ]; } && printf ' %s ' "$touched" | grep -q " $1 "
}
# QEMU: in --pre-merge whenever its group is touched, whatever the level (the level decides the slow
# Rust tests); never in --changed (D87); otherwise with the slow checks.
run_qemu=$slow
[ "$mode" = pre-merge ] && run_qemu=true
[ "$mode" = changed ] && run_qemu=false
# The tests of the box's shell scripts (scope.sh's `tools`), left out when their scripts did not change.
leave_out=""
[ "$tools" = yes ] || leave_out="box_script box_session_script demo_script measure_script"

step() { printf '\n== %s\n' "$1"; }

# The radio image embeds the built interface (spec 023 R7.4): the firmware group builds ui/dist too.
if { want ui || want firmware; } && [ ! -d ui/node_modules ]; then
  echo "validate: ui/node_modules is missing. Run: cd ui && npm ci" >&2
  exit 1
fi

if want ui && [ ! -d tools/z2m-coverage/node_modules ]; then
  echo "validate: tools/z2m-coverage/node_modules is missing. Run: cd tools/z2m-coverage && npm ci" >&2
  exit 1
fi

if want rust || { [ -z "$only" ] && [ -n "$mode" ]; }; then
  step "Docs"
  sh scripts/check-docs.sh
fi

if want rust; then
  # The firmware is outside the workspace, yet its ESP application descriptor must carry the
  # version the core reports (spec 032 R7): the two `version` lines are the same.
  step "Versions: firmware/Cargo.toml and the workspace"
  workspace_version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
  firmware_version=$(sed -n '/^\[package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' firmware/Cargo.toml | head -n 1)
  [ -n "$workspace_version" ] && [ "$workspace_version" = "$firmware_version" ] \
    || { echo "validate: firmware/Cargo.toml version is '$firmware_version', the workspace's Cargo.toml version is '$workspace_version': they must be equal" >&2; exit 1; }

  step "Rust: format"
  cargo fmt --all --check
  rustfmt --check --edition 2024 firmware/build.rs firmware/src/*.rs

  step "Rust: lint (core, host)"
  cargo clippy --workspace --all-targets --quiet -- -D warnings
fi

if want ui; then
  step "UI and tools: format, lint"
  (cd ui && npm run -s format:check && npm run -s lint)
  (cd tools/z2m-coverage && npm run -s format:check)
fi

if $fast; then
  printf '\nvalidate --fast: OK\n'
  exit 0
fi

if want rust; then
  # Spec 027: Solite's names against Sowel's (the snapshot, and ../sowel when present).
  step "Sowel contract"
  cargo test -p solite-core --features script-recipes --quiet --test sowel_contract -- --nocapture solite_is_a_subset_of_sowel

  # Spec 081: the thread watch's test hooks, a feature no other run enables (required-features).
  step "Rust: the watch's test hooks (feature watch-hooks)"
  cargo test -p solite-core --features watch-hooks --quiet --test watch_hooks

  # The test binaries three at a time (scripts/lib/rust-tests.sh, spec 074 R2).
  if [ "$mode" = changed ] && ! printf ' %s ' "$touched" | grep -q ' firmware '; then
    # The changed crates' own tests (a change that reaches no firmware image: no other crate depends on them).
    crates=$(sh scripts/scope.sh --crates "$base")
    step "Rust: tests of the changed crates ($crates), without the slow ones${leave_out:+, nor $leave_out}"
    [ -z "$crates" ] || sh scripts/lib/rust-tests.sh --packages "$crates" --leave-out "$leave_out"
  elif $slow; then
    # The slow tests are the ignored ones: a test ignored for another reason is named, with why it
    # is safe here, in crates/host/tests/ignored_tests.rs, which refuses any other.
    step "Rust: tests (core, host), the slow ones included${leave_out:+, not $leave_out}"
    sh scripts/lib/rust-tests.sh --include-ignored --leave-out "$leave_out"
  else
    step "Rust: tests (core, host), without the slow ones${leave_out:+, nor $leave_out}"
    sh scripts/lib/rust-tests.sh --leave-out "$leave_out"
  fi
fi

if want ui && [ "$mode" = changed ]; then
  step "UI: types, the tests related to the changed files"
  merge=$(git merge-base "$base" HEAD 2>/dev/null || echo HEAD)
  (cd ui && npm run -s typecheck && npx vitest run --changed "$merge" --passWithNoTests --silent)
elif want ui; then
  step "UI: types, tests, build, budget"
  (cd ui && npm run -s typecheck && npm test --silent && npm run -s build >/dev/null && npm run -s check:bundle)

  step "Tools: types, tests"
  (cd tools/z2m-coverage && npm run -s typecheck && npm test --silent)
fi

if want firmware && [ "$mode" = changed ]; then
  step "Firmware: not built in the development loop (--pre-merge and the CI build it)"
elif want firmware; then
  step "Firmware: the interface built for the radio image (ui/dist, always rebuilt: an old one would be embedded)"
  (cd ui && npm run -s build >/dev/null)
  script=$(grep -o 'assets/index-[A-Za-z0-9_-]*\.js' ui/dist/index.html | head -n 1)
  [ -n "$script" ] || { echo "validate: ui/dist/index.html names no assets/index-*.js script" >&2; exit 1; }

  case "$images" in
    all) step "Firmware: ESP32 builds and lint (the box's image, the QEMU image with feature sim (and sim,scripts), the measuring image with feature flash-saves, the radio image with feature radio)" ;;
    code) step "Firmware: ESP32 builds (the box's image, the measuring image, the radio image; no lint: the firmware's own code did not change)" ;;
    *) step "Firmware: the radio image's build (it embeds the interface; no lint: the firmware's own code did not change)" ;;
  esac
  if [ -f "$HOME/export-esp.sh" ]; then
    . "$HOME/export-esp.sh"
  else
    echo "validate: the ESP32 toolchain is not set up (espup install, see README.md)." >&2
    exit 1
  fi
  # The size of each image (spec 033 R7): its application image is made right after its build (the
  # three images that are not the radio's share one ELF path), into a temporary folder.
  ROOT=$(pwd -P)
  fw_fail() { echo "validate: $1" >&2; exit 1; }
  . scripts/lib/firmware.sh
  sizes_dir=$(mktemp -d "${TMPDIR:-/tmp}/solite-sizes.XXXXXX")
  trap 'rm -rf "$sizes_dir"' EXIT
  : >"$sizes_dir/lines"
  # $1 the image's name, $2 its ELF, $3 `with` or `without` QuickJS (spec 041: a symbol search; the
  # ELF is read before the next build overwrites it). The tools exist once the first build has
  # downloaded ESP-IDF.
  # $4 `with` or `without` the source of `motion-light` (spec 042 R3.10): only the QEMU
  # image's script build reads it, for its own phase.
  measure_image() {
    _why=$(fw_check_quickjs "$2" "$1" "$3") || { echo "validate: $_why" >&2; exit 1; }
    _why=$(fw_check_script_source "$2" "$1" "$4") || { echo "validate: $_why" >&2; exit 1; }
    _why=$(fw_check_stack_args "$2") || { echo "validate: the $1 image: $_why" >&2; exit 1; }
    if [ ! -f "$sizes_dir/table.bin" ]; then
      fw_find_tools
      fw_build_table partitions.csv "$sizes_dir/table.bin"
    fi
    fw_elf2image "$2" "$sizes_dir/app.bin"
    fw_size_line "$1" "$sizes_dir/app.bin" >>"$sizes_dir/lines"
    # Spec 095 R5.3: this runs in a subshell, so the images above the ceiling go through a file.
    if fw_size_above_ceiling "$sizes_dir/app.bin"; then
      printf '%s %s %s\n' "$1" "$(wc -c < "$sizes_dir/app.bin" | tr -d ' ')" "$SLOT_BYTES" >>"$sizes_dir/above"
    fi
  }
  # A build is never `build && lint`: `set -e` does not stop on a failure left of `&&`.
  # Which images (scope.sh's `images`, spec 074 R3): all, the five with the firmware's clippy;
  # code, the box's, the measuring and the radio images (the plain sim image only gives a size line
  # and a QuickJS absence that only firmware/ can change); radio, the radio image alone.
  (
    cd firmware
    lint() {
      [ "$images" = all ] || return 0
      cargo clippy --release --quiet "$@" -- -D warnings
    }
    # ESP-IDF and its headers first, alone, in each target folder: on a cold cache QuickJS's bindings
    # are made in parallel with ESP-IDF's download and miss its headers (as release.sh and qemu.sh).
    if [ "$images" != radio ]; then
      cargo build --release -p esp-idf-sys --quiet || exit 1
      cargo build --release --quiet || exit 1
      lint || exit 1
      measure_image box target/xtensa-esp32-espidf/release/solite-firmware without without
      if [ "$images" = all ]; then
        cargo build --release --features sim --quiet || exit 1
        lint --features sim || exit 1
        measure_image sim target/xtensa-esp32-espidf/release/solite-firmware without without
        # The image QEMU runs: the sim image with the scripts (spec 041); the difference with `sim`
        # is what QuickJS and the scripts cost in flash.
        cargo build --release --features sim,scripts --quiet || exit 1
        lint --features sim,scripts || exit 1
        measure_image sim+scripts target/xtensa-esp32-espidf/release/solite-firmware with with
      fi
      cargo build --release --features flash-saves --quiet || exit 1
      lint --features flash-saves || exit 1
      measure_image flash-saves target/xtensa-esp32-espidf/release/solite-firmware without without
    fi
    # The radio image has its own target folder and its own ESP-IDF settings (spec 021 R1.1): the
    # other images keep theirs.
    export CARGO_TARGET_DIR=target/radio ESP_IDF_SDKCONFIG_DEFAULTS="sdkconfig.defaults;sdkconfig.radio.defaults"
    cargo build --release -p esp-idf-sys --quiet || exit 1
    cargo build --release --features radio --quiet || exit 1
    lint --features radio || exit 1
    measure_image radio target/radio/xtensa-esp32-espidf/release/solite-firmware with without
    # The settings file was read: the UART interrupt is in internal RAM in the radio build, and
    # in none of the others.
    grep -aqs '^CONFIG_UART_ISR_IN_IRAM=y' target/radio/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the radio build lacks CONFIG_UART_ISR_IN_IRAM=y (sdkconfig.radio.defaults was not read)" >&2; exit 1; }
    [ "$images" = radio ] || ! grep -aqs '^CONFIG_UART_ISR_IN_IRAM=y' target/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the other images' build holds CONFIG_UART_ISR_IN_IRAM=y: they must keep their settings" >&2; exit 1; }
    # The WebSocket of `/ws` is on in the radio build only (spec 023 R7.4).
    grep -aqs '^CONFIG_HTTPD_WS_SUPPORT=y' target/radio/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the radio build lacks CONFIG_HTTPD_WS_SUPPORT=y (sdkconfig.radio.defaults was not read)" >&2; exit 1; }
    [ "$images" = radio ] || ! grep -aqs '^CONFIG_HTTPD_WS_SUPPORT=y' target/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the other images' build holds CONFIG_HTTPD_WS_SUPPORT=y: they must keep their settings" >&2; exit 1; }
    # `/ws` checks a client and sends its welcome in ESP-IDF's post-handshake callback (D37): without
    # it the handshake succeeds and the client gets nothing.
    grep -aqs '^CONFIG_HTTPD_WS_POST_HANDSHAKE_CB_SUPPORT=y' target/radio/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the radio build lacks CONFIG_HTTPD_WS_POST_HANDSHAKE_CB_SUPPORT=y (sdkconfig.radio.defaults was not read)" >&2; exit 1; }
    # The engine's task watchdog (spec 036 R8): 20 s, and a timeout panics (the supervisor reads
    # it at the next boot) in the radio build; the other images keep the default (a log line).
    grep -aqs '^CONFIG_ESP_TASK_WDT_TIMEOUT_S=20' target/radio/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the radio build lacks CONFIG_ESP_TASK_WDT_TIMEOUT_S=20 (sdkconfig.radio.defaults was not read)" >&2; exit 1; }
    grep -aqs '^CONFIG_ESP_TASK_WDT_PANIC=y' target/radio/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the radio build lacks CONFIG_ESP_TASK_WDT_PANIC=y (sdkconfig.radio.defaults was not read)" >&2; exit 1; }
    [ "$images" = radio ] || ! grep -aqs '^CONFIG_ESP_TASK_WDT_PANIC=y' target/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the other images' build holds CONFIG_ESP_TASK_WDT_PANIC=y: they must keep their settings" >&2; exit 1; }
    # ESP-IDF's assertions without their text (spec 095 R4).
    grep -aqs '^CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y' target/radio/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the radio build lacks CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y (sdkconfig.defaults was not read)" >&2; exit 1; }
    # The certificate bundle the box's https check and pull verify with (spec 039 R8): the common list.
    grep -aqs '^CONFIG_MBEDTLS_CERTIFICATE_BUNDLE_DEFAULT_CMN=y' target/radio/xtensa-esp32-espidf/release/build/esp-idf-sys-*/out/sdkconfig \
      || { echo "validate: the radio build lacks CONFIG_MBEDTLS_CERTIFICATE_BUNDLE_DEFAULT_CMN=y (sdkconfig.radio.defaults was not read)" >&2; exit 1; }
    # The interface embedded is the one just built: the marker and the name of its hashed script.
    elf=target/radio/xtensa-esp32-espidf/release/solite-firmware
    grep -aqF 'solite-ui ' "$elf" || { echo "validate: the radio image holds no embedded interface (no solite-ui marker)" >&2; exit 1; }
    grep -aqF "$script" "$elf" || { echo "validate: the radio image does not embed the current ui/dist ($script missing): rebuild it" >&2; exit 1; }
  )

  step "Firmware: image sizes"
  cat "$sizes_dir/lines"
  # Spec 095 R5.3: an image above the ceiling fails the run, after every size line is printed.
  above_failed=0
  if [ -f "$sizes_dir/above" ]; then
    while read -r _name _bytes _slot; do
      echo "validate: $_name is above the $SIZE_CEILING_PERCENT % ceiling of the $((_slot / 1024)) KB ota_0 slot ($((_bytes / 1024)) KB): make room (docs/memory-budget.md lists the levers) or raise the ceiling by a decision" >&2
      above_failed=1
    done <"$sizes_dir/above"
  fi
  rm -rf "$sizes_dir"
  trap - EXIT
  [ "$above_failed" = 0 ] || exit 1
fi

# The qemu group (spec 074 R1): the engine's run in QEMU, in its own CI job; qemu.sh builds the
# sim,scripts image itself (already built by the firmware group in a full run: cargo reuses it).
if want qemu && $run_qemu; then
  step "QEMU: the engine runs in QEMU (heap peak and internal RAM checked)"
  sh scripts/qemu.sh
elif want qemu; then
  step "QEMU: the engine's run is skipped ($([ "$mode" = changed ] && echo 'the development loop' || echo '--skip-slow'))"
fi

if [ "$only" = "e2e" ]; then
  step "End to end: the simulated path in headless Chromium"
  [ -d tools/e2e/node_modules ] || { echo "validate: tools/e2e/node_modules is missing. Run: cd tools/e2e && npm ci" >&2; exit 1; }
  (cd tools/e2e && npm run -s format:check)
  sh scripts/e2e-sim.sh
fi

if [ -n "$mode" ]; then
  printf '\nvalidate --%s: OK (groups [%s], images %s%s%s)\n' "$mode" "$touched" "$images" "$($slow && echo ', slow Rust tests' || echo ', no slow Rust test')" "$($run_qemu && want qemu && echo ', QEMU' || echo ', no QEMU')"
elif $slow; then
  printf '\nvalidate: OK\n'
else
  printf '\nvalidate --skip-slow: OK (the slow tests and QEMU did not run)\n'
fi
