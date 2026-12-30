#!/bin/sh
# The workspace's Rust tests, the test binaries three at a time (spec 074 R2, D102): `cargo test`
# runs them one after another, and most of their time is waiting (production delays, the host
# built for a test), so three side by side take about a third of it. Each binary runs from its
# package's folder, as cargo runs it; its output goes to a file; at the end, one summary line and
# the output of each binary that failed. The doc tests run apart. Not cargo-nextest: it runs one
# process per test, and serve.rs, ws.rs and update.rs share a preparation per file (D34).
#
#   sh scripts/lib/rust-tests.sh [--include-ignored] [--leave-out "<binary>..."] [--packages "<name>..."]
#
# --include-ignored runs the slow tests too (the ignored ones: D34). --leave-out names test
# binaries not to run (their file names without `.rs`). --packages tests these packages only (the
# development loop, `validate.sh --changed`), without the doc tests (the crates hold no example).
set -e
cd "$(dirname "$0")/../.."

include=""
leave_out=""
packages=""
while [ $# -gt 0 ]; do
  case "$1" in
    --include-ignored) include="--include-ignored"; shift ;;
    --leave-out) leave_out="$2"; shift 2 ;;
    --packages) packages="$2"; shift 2 ;;
    *) echo "rust-tests: unknown option $1" >&2; exit 2 ;;
  esac
done

# Three at a time: the CI's runner has four processors, and two of the binaries build the host
# while the others wait their delays; more made host tests time out under load (fix/flaky-host-tests).
JOBS=3
# The longest first, so the longest starts at once (CI run 46268993892, slow tests included):
# rotation 89 s, box_session_script 92 s, update 71 s, ws 68 s, serve 31 s, box_script 20 s,
# measure_script 16 s, lock_time 10 s, serve_start 10 s. A binary not named here runs after them.
FIRST="rotation box_session_script update ws serve box_script measure_script lock_time serve_start"
# Binaries that cannot run beside the others (a port or a folder they share), run alone at the
# end, each with its reason. None today.
ALONE=""

work=$(mktemp -d "${TMPDIR:-/tmp}/solite-rust-tests.XXXXXX")
trap 'rm -rf "$work"' EXIT

if [ -n "$packages" ]; then
  select=""
  for p in $packages; do
    case "$p" in
      --workspace) select="--workspace"; break ;;
      *) select="$select -p $p" ;;
    esac
  done
  # The core's test files of the script recipes (`required-features`) are skipped in silence
  # without their feature: the workspace gets it from the host, a lone core does not. Named only
  # with the core (cargo refuses the feature of a package that is not selected).
  case " $select " in
    *" -p solite-core "*) select="$select --features solite-core/script-recipes" ;;
  esac
else
  select="--workspace"
fi
# shellcheck disable=SC2086
cargo test $select --no-run --quiet --message-format=json >"$work/build.json"

# One line per test binary: name, executable, package folder; ordered, the left-out ones dropped.
python3 -I - "$work/build.json" "$FIRST" "$leave_out" "$ALONE" >"$work/list" <<'PY' || { echo "rust-tests: cargo's build messages could not be read" >&2; exit 1; }
import json, os, sys
path, first, leave, alone = sys.argv[1], sys.argv[2].split(), set(sys.argv[3].split()), sys.argv[4].split()
found, seen = [], set()
for line in open(path, encoding="utf-8"):
    line = line.strip()
    if not line.startswith("{"):
        continue
    msg = json.loads(line)
    if msg.get("reason") != "compiler-artifact" or not msg.get("profile", {}).get("test"):
        continue
    exe = msg.get("executable")
    if not exe or exe in seen:
        continue
    seen.add(exe)
    found.append((msg["target"]["name"], exe, os.path.dirname(msg["manifest_path"])))
rank = {name: i for i, name in enumerate(first)}
last = {name: i for i, name in enumerate(alone)}
found = [f for f in found if f[0] not in leave]
found.sort(key=lambda f: (f[0] in last, last.get(f[0], 0), rank.get(f[0], len(rank)), f[0]))
for name, exe, folder in found:
    print(f"{name}\t{exe}\t{folder}\t{'alone' if name in last else 'side'}")
PY
count=$(grep -c . "$work/list" || true)
[ "$count" -gt 0 ] || { echo "rust-tests: cargo built no test binary" >&2; exit 1; }

cargo_path=$(command -v cargo)
# Runs line $1 of the list: its output in out.$1, its exit code in status.$1.
cat >"$work/run.sh" <<'SH'
line=$(sed -n "$1p" "$WORK/list")
name=$(printf '%s' "$line" | cut -f1)
exe=$(printf '%s' "$line" | cut -f2)
folder=$(printf '%s' "$line" | cut -f3)
status=0
# The name of each binary as it starts and ends: a hung binary is named before the job's timeout.
printf 'rust-tests: start %s\n' "$name" >&2
(cd "$folder" && CARGO="$CARGO_PATH" CARGO_MANIFEST_DIR="$folder" "$exe" $INCLUDE) >"$WORK/out.$1" 2>&1 || status=$?
printf '%s %s\n' "$status" "$name" >"$WORK/status.$1"
printf 'rust-tests: done %s (exit %s)\n' "$name" "$status" >&2
SH

side=$(awk -F'\t' '$4 == "side" { print NR }' "$work/list")
alone=$(awk -F'\t' '$4 == "alone" { print NR }' "$work/list")
export WORK="$work" CARGO_PATH="$cargo_path" INCLUDE="$include"
if [ -n "$side" ]; then
  printf '%s\n' $side | xargs -n 1 -P "$JOBS" sh "$work/run.sh" || { echo "rust-tests: xargs failed (exit $?)" >&2; exit 1; }
fi
for n in $alone; do sh "$work/run.sh" "$n"; done

# The doc tests: the examples in the documentation, which `--no-run` does not build.
if [ -z "$packages" ]; then
  cargo test --workspace --doc --quiet >"$work/doc.log" 2>&1 || {
    echo "rust-tests: the doc tests failed:" >&2
    cat "$work/doc.log" >&2
    exit 1
  }
fi

failed=""
ran=$(ls "$work"/status.* 2>/dev/null | wc -l | tr -d ' ')
[ "$ran" -eq "$count" ] || { echo "rust-tests: $ran of $count test binaries reported a result" >&2; exit 1; }
for f in "$work"/status.*; do
  read -r code name <"$f"
  [ "$code" = 0 ] || failed="$failed ${f##*.}"
done
cat "$work"/out.* | awk '
  /^test result:/ {
    for (i = 1; i <= NF; i++) {
      if ($(i) ~ /^passed;?$/) passed += $(i - 1)
      if ($(i) ~ /^failed;?$/) failedn += $(i - 1)
      if ($(i) ~ /^ignored;?$/) ignored += $(i - 1)
    }
  }
  END { printf "rust-tests: %d tests passed, %d failed, %d ignored\n", passed, failedn, ignored }'
printf 'rust-tests: %s test binaries, %s at a time\n' "$count" "$JOBS"
if [ -n "$failed" ]; then
  for n in $failed; do
    read -r code name <"$work/status.$n"
    printf '\n--- %s (%s) failed (exit %s):\n' "$name" "$(sed -n "${n}p" "$work/list" | cut -f3)" "$code" >&2
    cat "$work/out.$n" >&2
  done
  exit 1
fi
