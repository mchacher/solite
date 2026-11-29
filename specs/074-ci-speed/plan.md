# Plan: Spec 074

## Steps

- [x] 1. Baseline: the durations of the last CI runs by kind (`gh run list`, `gh run view --json jobs`), and the full run on the Mac timed on `main`
- [x] 2. Living spec: not applicable (no behaviour of the tool); D102
- [x] 3. `scope.sh` (R3) and its test `scope_script.rs`
- [x] 4. `scripts/lib/rust-tests.sh` and the Rust tests step (R2); three local runs in a row, green
- [x] 5. `validate.sh`: the `qemu` group, `images`, `tools` (R1.1, R1.2, R3)
- [x] 6. `ci.yml`: the qemu job, the scope steps, the caches, the cancel step (R1, R4, R5)
- [x] 7. Docs: CLAUDE.md, architecture, headers
- [x] 8. `validate.sh --pre-merge` green; review
- [x] 9. With the user's yes: push, draft pull request, its one run; two throwaway pull requests; the before/after table here

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| scope.sh | one file for each row of spec R3's table | that row's four values (one test per row) |
| scope.sh | `crates/core/Cargo.toml`, `crates/sim/src/x.rs` | qemu; images code |
| scope.sh | `crates/core/tests/engine.rs` (not memory) | groups rust; images none; no qemu |
| scope.sh | `recipes/scripts/x.js` vs `recipes/x.json` | qemu critical vs no qemu |
| scope.sh | `ui/` and `crates/core/src/` | images code |
| scope.sh | `ui/vitest.config.ts`, `ui/src/test/setup.ts` | images none |
| scope.sh | `ui/src/X.test.tsx` and `ui/src/X.tsx` | images radio |
| scope.sh | a deleted file, a name with a space | counted by its path |
| scope.sh | `.github/workflows/pages.yml`, `.github/actions/x/action.yml` | rust normal; all groups critical |
| validate.sh | `--pre-merge`, a normal-level change with qemu in groups | QEMU runs |
| validate.sh | `--changed`, qemu in groups | no QEMU |
| validate.sh | `--pre-merge`, tools no | the four box-script binaries not run |
| validate.sh | `--only qemu` without `ui/node_modules` | runs |
| rust-tests.sh | cargo's JSON with no test binary | fails with that reason |
| ci.yml | a throwaway pull request with a failing test | the run cancelled, the job red |
| scope.sh | a file of `crates/core/src/engine/` | groups rust firmware qemu; images code; level normal; tools no |
| scope.sh | a file of `crates/core/src/storage.rs` | as above, level critical |
| scope.sh | a component of `ui/src/` | groups ui firmware; images radio; no qemu; level normal |
| scope.sh | only a `ui/src/**/X.test.tsx` | groups ui; images none; no firmware, no qemu |
| scope.sh | `ui/` and `firmware/` | images all; qemu |
| scope.sh | a file of `firmware/src/` | rust firmware qemu; images all; critical |
| scope.sh | `scripts/box.sh` | groups rust; tools yes; images none; no qemu |
| scope.sh | `crates/host/tests/box_session_script.rs` | tools yes |
| scope.sh | a file of `crates/host/src/` | groups rust; tools no; images none |
| scope.sh | `release/recipe-key.pub` or `scripts/release.sh` or `.github/workflows/release.yml` | groups rust; level critical; images none; no qemu |
| scope.sh | `.githooks/pre-commit` | groups rust; level normal; images none |
| scope.sh | `.github/workflows/ci.yml` | every group, qemu, images all, tools yes, critical |
| scope.sh | `scripts/scope.sh` or `scripts/validate.sh` | every group, qemu, images all, tools yes, critical |
| scope.sh | an unnamed `scripts/foo.sh` | every group, qemu, images all, tools yes, critical |
| scope.sh | only `docs/x.md` | groups empty; level docs; images none |
| scope.sh | no change | groups empty; level docs; images none; tools no |
| scope.sh | a release bump (version lines only) | groups rust; level docs (unchanged behaviour) |
| scope.sh | an unreadable base | every group, qemu, images all, tools yes, critical (unchanged behaviour) |
| scope.sh | `--crates` | the changed crates' names (unchanged behaviour) |
| rust-tests.sh | the workspace | every binary run, summary line, exit 0 (the step itself, run by validate) |
| rust-tests.sh | a binary that fails | its output printed, exit non-zero (checked once by breaking a test on purpose) |
| rust-tests.sh | a leave-out list | those binaries not run |
| validate.sh | `--only qemu --pre-merge` on a ui-only change | "not touched: skipped" |
| validate.sh | `--only firmware` | no QEMU step |
| ci.yml | the pull request of this change | four jobs, QEMU in its own |

The ci.yml and validate.sh scenarios are checked by the runs of step 8 and 9, not by a Rust test
(no test reads `ci.yml`'s jobs today; `release_workflow.rs` reads `release.yml` only).

## Validation

- [x] `sh scripts/validate.sh --pre-merge` green
- [x] Acceptance criteria of spec.md, with the before/after table below

## Before / after

Before (successful runs of `ci.yml`, 2026-11-26 to 29, `gh run list`, wall-clock minutes):

| Kind | Runs | Median | Range |
| --- | --- | --- | --- |
| Critical pull request (features, QEMU and slow tests) | 10 | 14.8 | 13.0-17.5 |
| Normal pull request (interface, fixes) | 6 | 6.7 | 5.2-7.1 |
| Docs or release bump pull request | 20 | 1.8 | 1.4-2.4 |
| Push to main | 22 | 7.1 | 6.4-9.0 |
| Nightly | 1 | 12.8 | |

After: the pull request's runs, critical (every group, QEMU and the slow tests), all green:

| Job | Before | Run 46312747905 | Run 46314402355 |
| --- | --- | --- | --- |
| Whole run | 14.8 (median of 10) | **10.6** | **8.4** |
| rust (slow tests included, 2,161 tests) | ~10 | 5.7 | 5.7 |
| firmware (five images and clippy) | 11 to 17, QEMU included | 7.1 | 7.3 |
| qemu (its own job) | in the firmware job | 10.5 (setup 1.6, build 1.8, QEMU 7.0) | 8.3 |
| ui | ~1.5 | 1.6 | 2.0 |

The runners differ by up to 1.5 times. QEMU's lines are unchanged: `engine:` peak 297 KB, internal
minimum 165 KB; the eight scripts' runtime 769,904 B, internal RAM 94 KB at the lowest. The qemu job
sets the time: spec 076 shortens it. The interface-only pull requests are not measured here: their
first runs after the merge give the figure. On the Mac, the Rust tests with the slow ones took 113
to 124 s three times in a row; the full run could not be timed fairly (QEMU failed on timing at a
load average of 13 to 42, before and after the change).
