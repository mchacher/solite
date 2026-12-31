#!/bin/sh
# Refuses a release from a commit whose checks did not pass (release.yml, the jobs `firmware` and
# `sign`; docs/release.md). Of the CI's runs (ci.yml) on this commit, the newest one that gave a
# verdict must be a success: a push to main, the night's run, or a run by hand. A pull request's
# run is scaled to its files and counts for nothing; a run cancelled or still going gives none.
# What a push to main alone does not cover: the slow Rust tests and the QEMU run, which the night
# runs on main (and Run workflow by hand).
#
#   sh scripts/release-verdict.sh <commit>      (needs `gh`, with a token that reads the runs)
set -e
sha="${1:?usage: release-verdict.sh <commit>}"

runs=$(gh run list ${GITHUB_REPOSITORY:+--repo "$GITHUB_REPOSITORY"} --workflow ci.yml \
  --commit "$sha" --limit 50 --json event,status,conclusion) || {
  echo "::error::the CI's runs of $sha cannot be read: nothing is released (see docs/release.md)"
  exit 1
}

# `gh` lists the newest run first.
printf '%s' "$runs" | python3 -I -c '
import json, sys
sha = sys.argv[1]
def refuse(why):
    print(f"::error::{why}: nothing is released (see docs/release.md)")
    sys.exit(1)
try:
    runs = [(r["event"], r["status"], r["conclusion"]) for r in json.load(sys.stdin)]
except (ValueError, KeyError, TypeError):
    refuse(f"the CI runs of {sha} cannot be read")
for event, status, conclusion in runs:
    if event not in ("push", "schedule", "workflow_dispatch"):
        continue
    if status != "completed" or conclusion in ("cancelled", "skipped", "neutral"):
        continue
    if conclusion != "success":
        refuse(f"the last CI run of {sha} with a verdict ({event}) ended in {conclusion}")
    print(f"CI verdict of {sha}: success ({event})")
    sys.exit(0)
refuse(f"no CI run of {sha} has succeeded (push to main, night or by hand)")
' "$sha"
