#!/bin/sh
# What a change touches, from its files: the checks of the verdict it needs, chosen by what each
# check protects (spec 074, D102). Read by `validate.sh --changed` (the development loop) and
# `--pre-merge` (the pull request's CI), and by ci.yml's firmware and qemu jobs.
#
#   sh scripts/scope.sh --crates [<base>]
#                                   the packages of crates/ the change touches (their Cargo names)
#   sh scripts/scope.sh [<base>]    prints four lines:
#     groups: rust ui firmware qemu the groups to run (may be empty); qemu is the engine's run in
#                                   QEMU, for a change that can move the engine's memory on the box
#     level: docs|normal|critical   docs: only docs and specs, or a release's version bump;
#                                   critical: a path where a fault reaches the box or the release
#                                   (firmware, memory, update, radio, storage, recipe installs and
#                                   scripts, dependencies, CI, release): the slow Rust tests run
#     images: all|code|radio|none   the firmware images to build: all, the five with the firmware's
#                                   clippy; code, box, flash-saves and radio; radio, the radio image
#                                   alone (it embeds the interface); firmware is in groups unless none
#     tools: yes|no                 the tests of the box's shell scripts run
#
# Each file takes the values of the first rule that matches it (the table of spec 074 R3); the
# change takes the union of the groups, the largest images, critical if one file is, tools if one
# file asks. The files are the commits since <base> (default: origin/main) and the uncommitted
# ones. An unreadable base counts every group, critical: when in doubt, everything runs.
set -e
cd "$(dirname "$0")/.."

everything() {
  echo "groups: rust ui firmware qemu"
  echo "level: critical"
  echo "images: all"
  echo "tools: yes"
}

crates_only=false
[ "${1:-}" = --crates ] && { crates_only=true; shift; }
base="${1:-origin/main}"
if ! merge=$(git merge-base "$base" HEAD 2>/dev/null); then
  if $crates_only; then
    echo "--workspace"
  else
    everything
  fi
  exit 0
fi
# One path per line: a name with a space stays one file.
files=$({
  git diff --name-only "$merge" HEAD
  git diff --name-only HEAD
  git ls-files --others --exclude-standard
} | sort -u)

if $crates_only; then
  printf '%s\n' "$files" | sed -n 's|^crates/\([^/]*\)/.*|\1|p' | sort -u | while IFS= read -r dir; do
    [ -f "crates/$dir/Cargo.toml" ] && sed -n 's/^name *= *"\(.*\)"/\1/p' "crates/$dir/Cargo.toml" | head -n 1
  done | tr '\n' ' '
  echo
  exit 0
fi

# A release's version bump (only `version` lines of the manifests and lockfiles, and the release
# notes) reaches no code: the docs level, the rust group's quick checks (the versions agree). Its
# image is built and checked by the release workflow from the tag.
bump=true
while IFS= read -r f; do
  [ -n "$f" ] || continue
  case "$f" in
    docs/release-notes.md) ;;
    Cargo.toml | Cargo.lock | firmware/Cargo.toml | firmware/Cargo.lock | ui/package.json | ui/package-lock.json)
      if { git diff "$merge" HEAD -- "$f"; git diff HEAD -- "$f"; } | grep -E '^[-+][^-+]' | grep -vqE '^[-+] *"?version"? *[=:]'; then
        bump=false
      fi
      ;;
    *) bump=false ;;
  esac
done <<EOF
$files
EOF
if $bump && [ -n "$files" ]; then
  echo "groups: rust"
  echo "level: docs"
  echo "images: none"
  echo "tools: no"
  exit 0
fi

rust=false
ui=false
firmware=false
qemu=false
critical=false
code=false
tools=false
images=0 # 0 none, 1 radio, 2 code, 3 all

# rule <groups> <images> <level> <tools>: the values of one file.
rule() {
  for g in $1; do
    case "$g" in
      rust) rust=true ;;
      ui) ui=true ;;
      firmware) firmware=true ;;
      qemu) qemu=true ;;
    esac
  done
  case "$2" in
    all) n=3 ;;
    code) n=2 ;;
    radio) n=1 ;;
    *) n=0 ;;
  esac
  [ "$n" -gt "$images" ] && images=$n
  case "$3" in
    critical) critical=true; code=true ;;
    normal) code=true ;;
  esac
  [ "$4" = yes ] && tools=true
  return 0
}

while IFS= read -r f; do
  [ -n "$f" ] || continue
  case "$f" in
    # Both read by the core's sowel_contract.rs.
    docs/sowel-subset.md | docs/decisions.md) rule "rust" none normal no ;;
    docs/living-spec/*) rule "rust" none docs no ;;
    # Read by repo_security.rs (spec 079): the security policy and the review's security list.
    SECURITY.md | .claude/agents/code-reviewer.md) rule "rust" none normal no ;;
    docs/* | specs/* | inputs/* | *.md) rule "" none docs no ;;
    # tools: box_script.rs checks that only radio_uart.rs names the radio's pins in firmware/src.
    firmware/* | vendor/* | Cargo.lock | rust-toolchain.toml) rule "rust firmware qemu" all critical yes ;;
    # The script phase of the QEMU image embeds these (firmware/src/script_phase.rs, include_str!).
    crates/core/tests/fixtures/scripts/*) rule "rust firmware qemu" code critical no ;;
    crates/core/tests/*memory* | crates/sim/tests/*memory*) rule "rust firmware qemu" code critical no ;;
    # Read by the interface's binding-plans.test.ts too (spec 123).
    crates/core/tests/fixtures/binding-plans.json) rule "rust ui" none normal no ;;
    crates/core/tests/* | crates/sim/tests/*) rule "rust" none normal no ;;
    crates/core/src/update/* | crates/core/src/backup/* | crates/core/src/radio/* \
      | crates/core/src/recipes/script/* | crates/core/src/recipes/install/* \
      | crates/core/src/engine/* | crates/core/src/history/* | crates/core/src/storage_mount.rs)
      rule "rust firmware qemu" code critical no ;;
    crates/core/* | crates/sim/* | crates/recipe-sdk/* | Cargo.toml) rule "rust firmware qemu" code normal no ;;
    recipes/scripts/*) rule "rust firmware qemu" code critical no ;;
    recipes/*) rule "rust firmware" code normal no ;;
    crates/ui-embed/*) rule "rust firmware" radio normal no ;;
    crates/host/tests/box_script.rs | crates/host/tests/box_session_script.rs \
      | crates/host/tests/demo_script.rs | crates/host/tests/measure_script.rs)
      rule "rust" none normal yes ;;
    crates/*) rule "rust" none normal no ;;
    ui/*.test.ts | ui/*.test.tsx | ui/src/test-setup.ts | ui/src/test-utils.ts | ui/vitest.config.* | ui/eslint.config.*) rule "ui" none normal no ;;
    # Written by the core's binding_plans.rs, which holds it to its table (spec 127).
    ui/src/lib/equipment-contracts.json) rule "rust ui firmware" radio normal no ;;
    ui/*) rule "ui firmware" radio normal no ;;
    tools/*) rule "ui" none normal no ;;
    scripts/box.sh | scripts/box-session.sh | scripts/demo-garage.sh | scripts/measure-api.sh) rule "rust" none normal yes ;;
    scripts/release.sh | scripts/release-verdict.sh | release/* | .github/workflows/release.yml) rule "rust" none critical no ;;
    scripts/* | .github/workflows/ci.yml | .github/actions/*) rule "rust ui firmware qemu" all critical yes ;;
    # The audit's policy (spec 079): the audit job runs on every pull request whatever its files.
    deny.toml) rule "rust" none normal no ;;
    .githooks/* | .github/*) rule "rust" none normal no ;;
    *) rule "rust ui firmware" all normal no ;;
  esac
done <<EOF
$files
EOF

# The firmware group is the images' (a rule that names it names images too).
[ "$images" -gt 0 ] && firmware=true

groups=""
$rust && groups="$groups rust"
$ui && groups="$groups ui"
$firmware && groups="$groups firmware"
$qemu && groups="$groups qemu"
echo "groups:$groups"
if $critical; then
  echo "level: critical"
elif $code; then
  echo "level: normal"
else
  echo "level: docs"
fi
case "$images" in
  3) echo "images: all" ;;
  2) echo "images: code" ;;
  1) echo "images: radio" ;;
  *) echo "images: none" ;;
esac
$tools && echo "tools: yes" || echo "tools: no"
