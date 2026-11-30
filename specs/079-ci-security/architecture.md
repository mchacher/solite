# Architecture: Spec 079

## Overview

```
pull request, push to main, night, by hand
  └─ ci.yml
       ├─ validate (rust | ui | firmware | qemu)      unchanged, actions pinned by hash
       └─ validate (audit)                            new, in parallel
            ├─ rustup toolchain install               cargo metadata
            ├─ cargo-deny 0.21.0 (release archive, SHA-256 checked)
            ├─ Node 24
            └─ sh scripts/validate.sh --only audit
                 ├─ cargo-deny check, Cargo.toml          deny.toml
                 ├─ cargo-deny check, firmware/Cargo.toml deny.toml
                 └─ npm audit --audit-level=high × ui, tools/z2m-coverage, tools/e2e

Dependabot (outside the CI): cargo × 2, npm × 3, github-actions × 2, weekly, 14-day cooldown
```

## Data

None at run time. Configuration files: `deny.toml` (the Rust policy), `.github/dependabot.yml`,
`SECURITY.md`.

## Files changed

| File | Change |
| ---- | ------ |
| `deny.toml` | New: advisories (two ignores with their reason), licences, bans, sources |
| `crates/core/Cargo.toml`, `crates/host/Cargo.toml`, `crates/ui-embed/Cargo.toml`, `firmware/Cargo.toml` | `publish = false` (the others had it) |
| `scripts/validate.sh` | The `audit` group: `--only audit` runs it alone and exits; no other run includes it; cargo-deny runs with the root's toolchain (`RUSTUP_TOOLCHAIN`) |
| `scripts/scope.sh` | `deny.toml`: rust, normal, no image |
| `.github/workflows/ci.yml` | The `audit` job; actions pinned; header: five jobs |
| `.github/workflows/release.yml`, `pages.yml`, `.github/actions/firmware-toolchain/action.yml` | Actions pinned by hash |
| `.github/dependabot.yml` | New |
| `SECURITY.md` | New |
| `.claude/agents/code-reviewer.md` | A "Security" list |
| `crates/host/tests/repo_security.rs` | New: the pins, Dependabot's folders |
| `crates/host/tests/validate_audit.rs` | New: the audit group, with fake `cargo-deny` and `npm` |
| `crates/host/tests/scope_script.rs` | `deny.toml` and `dependabot.yml` rules |
| `crates/host/tests/release_workflow.rs` | The composite action's cache restore found in its pinned form; its pin loop covers `actions/*` too |
| `README.md`, `.claude/skills/solite-feature/reference.md` | The `--only audit` command; the commit scope `deps` |
| `docs/living-spec/README.md`, `docs/architecture.md`, `docs/decisions.md` (D107), `CLAUDE.md`, `docs/roadmap.html`, `docs/specs-index.md` | Docs |

## Reused

- The download-and-check pattern of espup in `ci.yml` (a release asset fetched with `curl -fsSL`),
  with a SHA-256 check added.
- `crates/host/tests/scope_script.rs`'s temporary git repository, for the `validate.sh` tests.
- `rust-cache`'s pin (`@<sha> # v2.9.3`) as the form of every pin.
