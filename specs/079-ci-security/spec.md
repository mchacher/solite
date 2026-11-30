# Spec 079: ci-security

## Context

Increment K1 of milestone K ("a box that holds on its own", `docs/roadmap.html`), from the note
`inputs/note-durcissement-ci.md` (2026-11-29, corrected 2026-11-30). Solite publishes a signed
firmware that other Sowel users flash; its CI checks quality thoroughly (format, lint, tests, the
Sowel contract, memory, QEMU) but nothing about vulnerabilities: no dependency audit, no update
bot, 27 GitHub action references to a moving tag (`@v4`) in the three workflows and the composite
action, `release.yml` included, which runs with the signing key; no security policy.

A first run of cargo-deny 0.21.0 on 2026-11-30, from the root, on both trees:

- advisories: RUSTSEC-2026-0620 (`curve25519-dalek` 5.0.0, a wrong result in the AVX-512 backend,
  through `ed25519-dalek`, which checks the update and recipe signatures; both trees) and
  RUSTSEC-2026-0543 (`chrono` unmaintained, a build dependency of `esp-idf-sys`; the firmware's
  tree only);
- licences: every crate under AGPL-3.0-only, MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception,
  BSD-3-Clause, ISC, Unicode-3.0, Zlib or Unlicense;
- bans: one duplicate in the root tree (`syn`), eight in the firmware's (ESP-IDF's); three of
  Solite's crates refused as wildcards (path dependencies of crates not marked private);
- sources: crates.io only, no git source.

`npm audit --audit-level=high` found nothing in the three npm folders. Repository settings read
with `gh api` the same day: secret scanning and push protection on; Dependabot alerts, Dependabot
security updates and private vulnerability reporting off.

## Goals

1. Every pull request, push to `main` and night checks both Rust trees' dependencies
   (advisories, licences, banned or wildcard versions, sources) and the npm folders' known flaws,
   in a job of its own that adds no time to a pull request.
2. Dependencies and actions are proposed for update weekly, by Dependabot, two weeks after their
   release.
3. Every action is pinned by its commit hash, and a test keeps it so.
4. A `SECURITY.md` says how to report a flaw privately and how a fix is published.
5. The code review checks security on every change.

## Out of scope

- Fuzzing, a SBOM, a nightly macOS job (roadmap, after K).
- Static analysis (CodeQL): not in the note's first pull request.
- Turning on GitHub's settings (Dependabot alerts and security updates, private vulnerability
  reporting): the user's; private vulnerability reporting is a merge condition (acceptance).
- Updating `curve25519-dalek` to 5.1.0 (published 2026-11-29): Dependabot's security update
  proposes it once its alerts are on.

## Requirements

### R1: The Rust policy, `deny.toml`

1. One file at the root, read for both trees, with `RUSTUP_TOOLCHAIN` set to the root's channel
   (read from `rust-toolchain.toml`): cargo-deny runs `cargo metadata` from the manifest's folder,
   where rustup would take `firmware/rust-toolchain.toml`'s `esp` channel, which the CI's audit
   job does not install and which is not needed to read a lockfile (the code review's finding;
   with `1.100`, the firmware's tree reads green despite its `.cargo/config.toml`):
   `cargo-deny --manifest-path Cargo.toml --config deny.toml --locked check`, and the same with
   `firmware/Cargo.toml`.
2. **Advisories**: RustSec's database, fetched at each run; a vulnerability, an unmaintained or an
   unsound crate, direct or transitive (`unmaintained = "all"`, `unsound = "all"`), and a yanked
   version are refused.
3. **Ignores**: each names the advisory in a comment (why Solite is not exposed, what removes it)
   and in its `reason`; a test checks every ignore has a reason. The two of 2026-11-30:
   RUSTSEC-2026-0620 (no `curve25519_dalek_backend` cfg, no `target-cpu=native`; the box is
   Xtensa, the Mac ARM; removed when 5.1.0 is merged) and RUSTSEC-2026-0543 (run on the build
   machine only through `esp-idf-sys`; removed when it drops it). An ignore no longer needed shows
   as the warning `advisory-not-detected` (with one file for two trees, an ignore of one tree
   always shows it in the other: a warning, not a failure).
4. **Licences**: allowed, the nine above; any other is refused.
5. **Bans**: a `*` version is refused; two versions of one crate are shown, not refused. Solite's
   own crates are all `publish = false` (none is on crates.io), so their path dependencies are
   not wildcards.
6. **Sources**: crates.io only; another registry or a git source is refused.

### R2: The npm audit

`npm audit --audit-level=high` in `ui/`, `tools/z2m-coverage/` and `tools/e2e/`, development
packages included (they run on the CI and the developer's machine). It reads the
`package-lock.json`: no `npm ci` needed.

### R3: The `audit` group of `validate.sh`

1. `sh scripts/validate.sh --only audit` runs R1 on the root tree, then the firmware's, then R2 in
   `ui/`, `tools/z2m-coverage/`, `tools/e2e/`, each under a step line
   (`== Audit: the Rust dependencies of <manifest>`, `== Audit: the npm packages of <folder>`), and
   ends with `validate --only audit: OK`.
2. It is dispatched right after the options are read, before the scope, the docs-only shortcut
   and every other group: `--pre-merge`, `--skip-slow`, `--fast`, `--changed` and `--base` change
   nothing; a docs-only change runs it in full.
3. Without `cargo-deny` on the PATH (`command -v cargo-deny`), it fails, exit 1, nothing called,
   with `validate: cargo-deny is missing. Install it: cargo install cargo-deny --locked --version
   <v>`, `<v>` read from `DENY_VERSION` in `.github/workflows/ci.yml` (the one place the version
   is written).
4. It stops at the first check that fails, with that check's exit status; no OK line.
5. No other run of `validate.sh` includes it (the full run, `--skip-slow`, `--pre-merge`,
   `--changed`, `--fast` without `--only audit`).
6. `--only` accepts `audit`; its error message lists it.

### R4: The CI's audit job

1. `ci.yml` gets a fifth job, `validate (audit)`, with no `if`: every event of the workflow (pull
   request, push to `main`, the night, by hand); Ubuntu 24.04, 10 minutes at most, `contents:
   read` only.
2. It installs the toolchain of `rust-toolchain.toml` (cargo-deny reads `cargo metadata`),
   downloads cargo-deny's `x86_64-unknown-linux-musl` archive of the version `DENY_VERSION` and
   checks it against `DENY_SHA256` (both in the workflow's `env`, bumped by hand: Dependabot does
   not see them) before installing it; Node 24, no cache; then
   `sh scripts/validate.sh --only audit`.
3. It has no "Stop the run" step: its failure cancels no other job. The other jobs' failure
   cancels it, as today. A red audit blocks the merge like any other check.

### R5: Dependabot

`.github/dependabot.yml`, version 2, `directories` written as block lists:

1. `cargo` in `/` and `/firmware`; `npm` in `/ui`, `/tools/z2m-coverage`, `/tools/e2e`;
   `github-actions` in `/` and `/.github/actions/firmware-toolchain`.
2. Each entry: weekly, Monday; `cooldown: default-days: 14`; at most 5 open pull requests.
   Cargo and npm: the minor and patch updates of a folder in one pull request (a group with
   `update-types: [minor, patch]`), a major one alone, commits `chore(deps): ...`. Actions: one
   pull request per action across both folders (`group-by: dependency-name`: the same rust-cache
   commit must stay in `ci.yml`, `release.yml` and the composite action,
   `release_workflow.rs`), commits `chore(ci): ...`. `deps` joins the commit scopes of
   `.claude/skills/solite-feature/reference.md`.
3. A test checks that every folder holding a `Cargo.lock` or a `package-lock.json` (outside
   dot-folders, `node_modules`, `target`, `vendor`, `dist`) and every folder of
   `.github/actions/` is listed, and that every entry has its interval, cooldown, limit and prefix.

### R6: Actions pinned by hash

1. Every `uses:` of `.github/workflows/*.yml` and `.github/actions/*/action.yml` is a local action
   (`./...`) or `owner/repo[/path]@<40 lowercase hex> # vX.Y.Z`: the commit each tag pointed to on
   2026-11-30, no version change. checkout v4.4.0, cache (and `restore`, `save`) v4.3.0,
   setup-node v4.4.0, upload-artifact v4.6.2, download-artifact v4.3.0, configure-pages v5.0.0,
   deploy-pages v4.0.5, upload-pages-artifact v3.0.1; rust-cache stays v2.9.3.
2. A Rust test reads these files and fails on any other form, naming the file, the line and the
   reference. `release_workflow.rs`'s own pin check now covers `actions/*` too.

### R7: `SECURITY.md`

At the root: the supported version (the latest release; a fix ships as a new signed release,
D52 to D54, installed from the interface or by USB); what is in scope (the firmware, the host
program, the interface, the update and recipe signatures, the backup, the API, the release
workflow) and not (the Dongle Max's original firmware, Sowel itself); the private channel
(GitHub's private vulnerability reporting, the repository's Security tab, never a public issue);
an indicative answer within 7 days and a fix or a plan within 30; what a useful report holds. No
e-mail address.

### R8: The review's security checks

`.claude/agents/code-reviewer.md` gets a "Security (spec 079)" list: input from outside (radio
frames, HTTP and WebSocket bodies, files read back, update and recipe files, backup archives)
bounded and validated before use; no new `unsafe` outside the firmware's adapters (D11); no
secret, token, password or key in a log line or an error message; a new route behind the
authentication and the role allow-list; a new dependency justified and passing the audit, a new
action pinned by its hash; nothing that weakens a signature, a hash, a check, or an ignore of
`deny.toml` without its reason.

### R9: `scope.sh`

`deny.toml` takes the rust group at the normal level, no image, no box script test (the audit job
runs on every pull request anyway). `.github/dependabot.yml` keeps the `.github/*` rule.
`SECURITY.md` and `.claude/agents/code-reviewer.md`, read by `repo_security.rs`, take the rust
group at the normal level (the code review's finding: as docs they ran no test).

## Living spec delta

### docs/living-spec/README.md

- New, after "Publishing a release", the section **"Audits its dependencies and takes flaw
  reports"**: the audit and when it runs (R1 to R4), the ignored advisories and how one shows
  when no longer needed, Dependabot's cadence and wait (R5), the actions pinned by hash and their
  test (R6), `SECURITY.md` and its channel (R7), the review's list (R8).

### No longer true

- `CLAUDE.md`: the command line `--only rust|ui|firmware|qemu|e2e` → with `audit`, and what it
  needs; "`sh scripts/validate.sh` is the verdict: ..." → adds that the audit is its own group.
- `README.md`: a command line for `--only audit`.
- `docs/architecture.md`, row "Checks": "in four groups that are the CI's four parallel jobs" →
  four of the CI's jobs, the fifth `audit`; its files column names `deny.toml`,
  `.github/dependabot.yml`, `SECURITY.md`.
- `scripts/validate.sh`'s header: the `--only audit` form; `ci.yml`'s header: the fifth job and
  the pins.
- `.claude/skills/solite-feature/reference.md`: the scope `deps`.
- `crates/host/tests/release_workflow.rs`: `actions/cache/restore@v4` → any pinned `restore@`; its
  pin loop no longer skips `actions/*`.
- `docs/roadmap.html`: K6 named its decision "D104", a number taken by spec 075: "a decision".
- D102 ("four groups and four jobs"): amended by D107 (a fifth, separate job).

## Acceptance criteria

- [x] `sh scripts/validate.sh --only audit` is green on the Mac with cargo-deny 0.21.0.
- [x] The pull request shows `validate (audit)` green: the proof that the CI's toolchain reads
      the firmware's tree from the root; its duration reported (the 10-minute timeout is the gate).
- [x] No `uses:` with a tag left in `.github/`; the pin test passes, and fails on a tag put back.
- [x] Each pin's hash is the commit of its version tag (`git ls-remote` in the demo).
- [x] `.github/dependabot.yml` names every lockfile folder and the composite action (its test).
- [x] `SECURITY.md` and the review's security list exist (their test).
- [x] Before the merge, the user has turned on private vulnerability reporting (the channel
      `SECURITY.md` names), read back with `gh api`.

## Edge cases

- **An advisory published tomorrow**: the audit turns red on every pull request and on `main`
  until an update or an ignore with its reason; the other jobs still give the change's verdict.
- **The advisory database or the npm registry unreachable**: the tool fails, so the audit fails
  with its status (no silent pass): R3.4.
- **cargo-deny missing on the Mac**: `--only audit` fails with how to install the CI's version.
- **A new npm folder, crate tree or composite action**: the Dependabot test fails until it is
  listed. **A new action with a tag**: the pin test fails.
- **The release's archive tampered with**: `sha256sum -c` fails the job before installing it (a
  static test checks the order; the check itself is the CI's).
- **`SECURITY.md` names a channel that is off**: private vulnerability reporting is a merge
  condition.
- **A Dependabot pull request**: the same CI; its token is read-only, so the other jobs' "Stop the
  run" cancels nothing (`|| true`) and every job runs to its end; merged by the user.
- **Dependabot on `/firmware`**: its `esp` channel may not be known to Dependabot's runner; the
  entry's error shows in the repository's Dependabot tab, and is corrected then.
- **`group-by` not honoured for actions**: two pull requests for one action, and
  `release_workflow.rs` red on the first until the second is merged with it.

## Sowel contract

None: nothing exposed changes.

## How the user will check it

Result, 2026-11-30 (Mac): `validate.sh --only audit` green with cargo-deny 0.21.0 (both trees `advisories ok, bans ok, licenses ok, sources ok` with the root's toolchain 1.100; `found 0 vulnerabilities` in the three npm folders); the pin test failed on `pages.yml:35` with a tag put back, then passed; every hash checked against its tag with `git ls-remote` by the code review; the settings read with `gh api` after the user turned them on: private vulnerability reporting, Dependabot alerts and security updates on. The pull request's `validate (audit)` job is the CI's proof.


1. On the Mac: `sh scripts/validate.sh --only audit`, its two cargo-deny verdicts and the three
   npm audits.
2. The pull request's checks: the `validate (audit)` job, green, and its duration.
3. The pin test, and the same test failing on a tag put back on purpose; each hash checked
   against its tag with `git ls-remote`.
4. The repository's security settings read with `gh api`, and the list of what to turn on.
