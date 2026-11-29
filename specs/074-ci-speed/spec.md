# Spec 074: ci-speed

## Context

A pull request that touches the core waits 13 to 17.5 minutes for its CI (median 14.8 over 10
runs); one that touches the interface about 6.7; the user is tired of waiting. Two read-only audits
of 2026-11-29 (CI logs of 9 runs and of 312 runs, the code of `scripts/` and `.github/`) found where
the time goes:

- the engine's run in QEMU (350 to 524 s, computing, not waiting) runs in the firmware job after
  the builds of the five images (4 min 50 to 7 min 25), one after the other;
- `cargo test` runs the ~115 test binaries one after another: 467 s with the slow tests, 75 % of it
  in 7 binaries that wait (production delays, two builds of the host, shell scripts);
- `scripts/scope.sh` picks the checks badly both ways: a change of the interface builds the five
  firmware images (only the radio image embeds `ui/dist`), a change of `release/` or of a workflow
  runs QEMU; and a change of `crates/core/src/engine`, `home` (but `save*`), `devices` or `zones`
  never runs QEMU on a pull request, though the script phase's heap gate has 16 KB of margin
  (596 KB read, 612 KB allowed, D88);
- the repository's Actions caches hold 10.96 GB, over GitHub's 10 GB: pull requests save caches
  only they can read, and an old cache will be evicted at random;
- a job that fails in 1.5 min leaves the firmware job running 16 more minutes.

The audits also found the tests are not too many: 89 of 115 binaries take under a second, the 726
interface tests 36 s; the 4 real faults caught in 312 runs were caught by fast tests; no slow test
and no QEMU run failed, yet they are the only guards of the box's real memory and of the update
key. So nothing is removed: the work is when and how the checks run.

## Goals

1. A critical pull request (QEMU and the slow tests) waits at most 12 minutes.
2. A pull request of the interface waits at most 4 minutes; one of interface tests only, 2.
3. Every memory limit, signature, update and flash-wear check runs where it runs today or more
   often, with one exception the user approves: a change of the release files (`release/`,
   `scripts/release.sh`, `release.yml`) runs their Rust tests in full, slow ones included, but no
   longer QEMU nor the firmware images (no image a pull request builds carries anything of them:
   the key and the signing are the release workflow's, which builds its own images from the tag).
   QEMU runs on every pull request that changes the core's or the simulator's code.
4. The gain is measured on the CI before and after, and reported.

## Out of scope

- Shortening the QEMU run itself (a FAT partition prefilled on the host instead of the 100 to 155 s
  `seed`), a gate on the 4-instance replay, the radio image in its own job: a second change, once
  this one's gain is measured (roadmap inbox).
- What a push to `main` runs (unchanged: every group without the slow checks, D87's net).
- When the slow Rust tests run (unchanged: on critical pull requests, every night, on the Mac).
- Deleting the old caches: the user runs the `gh cache delete` commands this change prints in its
  pull request.

## Requirements

### R1: QEMU in a job of its own

1. `validate.sh` gets a fourth group, `qemu`: the engine's run in QEMU (`scripts/qemu.sh`, which
   builds the `sim,scripts` image itself). `--only qemu` runs only it; `--only firmware` no longer
   runs it. The full run (`sh scripts/validate.sh`, no `--only`) still runs every check, QEMU last,
   as today; `--skip-slow` still leaves QEMU out.
2. In `--pre-merge`, the `qemu` group runs QEMU whenever it is in `groups`, whatever the level (the
   level decides the slow Rust tests only). In `--changed`, QEMU never runs (D87).
3. The `qemu` group does not need `ui/node_modules` (the `sim,scripts` image embeds no interface).
4. `ci.yml` gets a fourth job, `validate (qemu)`, side by side with the three others: the system
   packages of ESP-IDF and the libraries of QEMU, the ESP32 toolchain, the ESP-IDF, QEMU and
   firmware caches (the firmware cache read only), then `validate.sh --only qemu`. No Node. It runs
   on pull requests, every night and by hand; not on a push to `main` (`if:` on the job), where
   QEMU never ran.
5. The firmware job loses QEMU's libraries and QEMU's cache.
6. In the qemu and firmware jobs of a pull request, a first step reads `scripts/scope.sh`; when the
   group is not in `groups`, the later steps are skipped (no toolchain, no cache restored) and the
   job is green.

### R2: The Rust test binaries side by side

1. The step "Rust: tests" of `validate.sh` (outside `--changed`) builds the tests once
   (`cargo test --workspace --no-run`), then runs the test binaries three at a time, each from its
   package's folder as cargo does, the longest first (a list in `scripts/lib/rust-tests.sh`, with
   its measured times in a comment: `rotation`, `box_session_script`, `update`, `ws`, `serve`), with
   `--include-ignored` when the slow tests are wanted. The doc tests run apart
   (`cargo test --workspace --doc`).
2. Each binary's output goes to a file; at the end the step prints one line (binaries, tests
   passed, ignored) and, for each binary that failed, its output; the step fails when one did.
3. Not cargo-nextest: it runs one process per test, and `serve.rs`, `ws.rs` and `update.rs` share
   a preparation per file (D34).
4. The JSON of cargo does not parse, or names no test binary: the step fails with that reason
   (never a green step that ran nothing).
5. A binary that cannot run beside the others (it needs a port or a folder another one uses, seen in
   the three Mac runs or the CI run) is named in the script with its reason and run alone after the others.

### R3: `scope.sh` by what each check protects

`scope.sh` prints four lines from the change's files (the base, the release bump and the unreadable
base are handled as today):

```
groups: rust ui firmware qemu     the groups to run (may be empty)
level: docs|normal|critical       critical: the slow Rust tests run
images: all|code|radio|none       the firmware images to build; firmware is in groups unless none
tools: yes|no                     the tests of the box's shell scripts run
```

Each file gives its values from the first row of this table that matches it; the change takes the
union of the groups, the largest `images` (`all` > `code` > `radio` > `none`), critical if one file
is, `tools: yes` if one file says so. "Tests of the core" means `crates/core/tests/` but its
`*memory*` files.

| Files | groups | images | level | tools |
| --- | --- | --- | --- | --- |
| `docs/sowel-subset.md` | rust | none | normal | no |
| `docs/living-spec/**` | rust | none | docs | no |
| `docs/**`, `specs/**`, `inputs/**`, `*.md` | (none) | none | docs | no |
| `firmware/**`, `vendor/**`, `Cargo.lock`, `rust-toolchain.toml` | rust firmware qemu | all | critical | yes (`box_script.rs` checks the radio's pins in `firmware/src`) |
| `crates/core/tests/fixtures/scripts/**` (embedded in the QEMU image by `script_phase.rs`) | rust firmware qemu | code | critical | no |
| `crates/core/tests/*memory*`, `crates/sim/tests/*memory*` | rust firmware qemu | code | critical | no |
| tests of the core, `crates/sim/tests/**` | rust | none | normal | no |
| `crates/core/src/{update,backup,radio,recipes/script,recipes/install}/**`, `crates/core/src/storage*`, `crates/core/src/home/save*` | rust firmware qemu | code | critical | no |
| `crates/core/**`, `crates/sim/**`, `crates/recipe-sdk/**`, `Cargo.toml` (their manifests and `build.rs` included) | rust firmware qemu | code | normal | no |
| `recipes/scripts/**` | rust firmware qemu | code | critical | no |
| `recipes/**` | rust firmware | code | normal | no |
| `crates/ui-embed/**` | rust firmware | radio | normal | no |
| `crates/host/tests/{box_script,box_session_script,demo_script,measure_script}.rs` | rust | none | normal | yes |
| `crates/**` (the host and the other crates) | rust | none | normal | no |
| `ui/**/*.test.ts`, `ui/**/*.test.tsx`, `ui/src/test/**`, `ui/vitest.config.*`, `ui/eslint.config.*` | ui | none | normal | no |
| `ui/**` | ui firmware | radio | normal | no |
| `tools/**` | ui | none | normal | no |
| `scripts/box.sh`, `scripts/box-session.sh`, `scripts/demo-garage.sh`, `scripts/measure-api.sh` | rust | none | normal | yes |
| `scripts/release.sh`, `release/**`, `.github/workflows/release.yml` | rust | none | critical | no |
| `scripts/qemu.sh`, `scripts/lib/**`, `scripts/validate.sh`, `scripts/scope.sh`, `.github/workflows/ci.yml`, `.github/actions/**`, any other file of `scripts/` | rust ui firmware qemu | all | critical | yes |
| `.githooks/**`, `.github/**` | rust | none | normal | no |
| anything else | rust ui firmware | all | normal | no |

1. A change with no file: empty groups, `level: docs`, `images: none`, `tools: no`.
2. An unreadable base: every group, `images: all`, critical, `tools: yes`.
3. A release bump: `groups: rust`, `level: docs`, `images: none`, `tools: no` (as today).
4. `--pre-merge` and `--changed` with `tools: no` leave the four test binaries of the box's scripts
   out (`box_script`, `box_session_script`, `demo_script`, `measure_script`); every other run (main,
   the nightly, the Mac's full run) runs them.
5. `--only <group>` of a group not in `groups` is skipped, as today; the `rust` group always runs
   the docs check.
6. `scope.sh --crates` is unchanged. File names with spaces are read one per line.

What `images` builds in `validate.sh`:

- `all`: the five images, each with its clippy, and every check of today;
- `code`: `box`, `flash-saves` and `radio`, built, measured and checked as today, without the
  firmware's clippy (the firmware's own code did not change; a core change that only makes a
  firmware warning shows on `main` and every night) and without the plain `sim` image (a size line
  and a QuickJS absence that only `firmware/` can change);
- `radio`: the radio image only, built, measured, with its settings and embedding checks, no clippy.

### R4: Caches

1. The Rust caches (`Swatinem/rust-cache`, every job) are saved on `main` only (`save-if`).
2. The ESP-IDF download cache is restored on every run and saved on `main` only (its key and path
   do not change, so the existing cache is still found).
3. The ESP32 toolchain and QEMU caches keep their rule (saved on a miss; their keys rarely change).
4. The pull request's description lists the `gh cache delete` commands of the old ESP-IDF caches
   and of the caches saved by pull requests, for the user to run.

### R5: A failed job stops the pull request's run

On a pull request, each job of `ci.yml` ends with a step that runs only when the job failed and
cancels the run (`gh run cancel`, `actions: write` for that job only). A cancel that fails (a fork's
read-only token, a run already cancelled) is ignored and the job keeps its own failure. On `main`
and at night, every job runs to its end, so every failure is seen.

## Living spec delta

Nothing: the CI and the checks are not part of what the tool does for its users
(`Living-Spec: none — the CI and the verdict's scheduling, no behaviour of the tool`).

### No longer true

Searched in `docs/` (roadmap and decisions excepted), `README.md`, `CLAUDE.md`, `.claude/`,
`inputs/README.md`, `docs/release.md`, the comments of `scripts/` for: `three jobs`,
`--only rust|ui|firmware`, `QEMU`, `scope.sh`, `critical`, `--skip-slow`, `validate (`:

- `ci.yml` header: "cut into three jobs" → four jobs.
- `validate.sh` header: `--only rust|ui|firmware`, "the three together are exactly the full run",
  "critical ..., the touched groups in full, QEMU included" → four groups; QEMU by its group.
- `CLAUDE.md` commands: `--only rust|ui|firmware|e2e` → `rust|ui|firmware|qemu|e2e`.
- `docs/architecture.md` "Checks" row → adds the qemu job and the scope's outputs.
- `.claude/skills/solite-feature/SKILL.md` Phase 4: "critical paths run in full, QEMU included"
  → QEMU when the change reaches the engine's memory.
- Decision D87 (critical paths: "QEMU included", release and CI paths): amended by a new decision,
  D102, never edited.

## Acceptance criteria

Times are wall-clock minutes of `gh run view`, compared with the "before" table of `plan.md`
(medians of the last runs of the same kind).

- [x] The pull request of this change (it touches `ci.yml` and `scope.sh`: every group, QEMU and
      the slow tests, the critical case) runs in at most 12 min, on its one run (no re-run: the
      user, 2026-11-29); the runner's region is noted, since runners differ by up to 1.5 times.
- [ ] (not run: the first interface pull requests after the merge measure it) A throwaway draft pull request changing only a `*.test.tsx` runs in at most 2 min, with the
      firmware and qemu jobs skipped and no cache restored; one changing an interface component
      in at most 4 min, the qemu job skipped (one run each, the user's yes first; closed without
      merge). If the radio image alone is slower than planned, the measured time is reported and
      the target is not changed.
- [x] The rust job with the slow tests runs in at most 5 min, and counts as many tests passed as
      the same commit's `cargo test --workspace -- --include-ignored` on the Mac (exactly).
- [x] The binaries side by side make no test flaky: three full runs of the Rust tests in a row on
      the Mac, slow ones included, all green, and the CI run green (this detects frequent flakes
      only; a rare one would show in the nights).
- [x] `scope.sh` gives, for each row of the table of R3, the values of the table (the test of
      `scope.sh`), and on the CI a pull request touching only `ui/src/` shows the qemu job skipped.
- [x] QEMU's `engine:` line and `script phase` lines give the same values as the last nightly run
      within 2 KB (the same image, the same scenario).
- [ ] (not measured fairly: the Mac was loaded, QEMU failed on timing before and after) The full run on the Mac (`time sh scripts/validate.sh`) is no slower than on `main` before
      the change (within 5 %).
- [x] `validate.sh --only firmware` runs no QEMU step.
- [x] A before/after table, run by run, in `plan.md` and in the pull request.

## Edge cases

- A change with no file, of `docs/` only, or a release bump: R3.1 and R3.3.
- A change of both `ui/` and `firmware/`: `images: all`; of `ui/` and `crates/core/`: `images: code`.
- A change mixing an interface test and a component: `images: radio`.
- A deleted file: it counts by its path, as a changed file.
- A test binary that hangs: the job's timeout ends it, as today.
- Two binaries that need the same port or folder: R2.5.
- The cancel step on a run already cancelled, or with a read-only token: R5.

## Sowel contract

None: nothing is exposed.

## How the user will check it

A table before/after of the CI durations (pull request of this change, one run; two throwaway
pull requests), with the run numbers, the medians, and what is still slow and why. The
`scope.sh` answers for five typical changes, shown in the terminal. The QEMU lines before and after.
