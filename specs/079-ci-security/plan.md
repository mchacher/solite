# Plan: Spec 079

## Decided in autonomy

The user asked to chain the next roadmap item in autonomy (2026-11-30): no question asked, each
choice recorded here and in D107. The spec review's five questions were settled so:

- The audit is a group of `validate.sh` (`--only audit`) in a CI job of its own, rather than steps
  written in `ci.yml`: `validate.sh` stays the one verdict, runnable on the Mac. No other run of
  `validate.sh` includes it: the full run does not depend on the network.
- A red audit blocks the merge like any other check (an update, or an ignore with its reason).
- cargo-deny 0.21.0 (2026-11-16), the latest release at least two weeks old (0.22.x are 3 to 11
  days old), downloaded and checked by SHA-256, rather than `taiki-e/install-action`: one
  third-party action fewer.
- The two advisories ignored with their reason rather than fixed: Solite is not exposed to
  RUSTSEC-2026-0620, and its fix (`curve25519-dalek` 5.1.0) was published the day before; it
  comes as Dependabot's security update once alerts are on (no cooldown for those). chrono has no
  replacement upstream.
- `npm audit` includes the development packages (stricter; they run on the CI and the Mac).
- The audit job's failure does not cancel the others.
- Dependabot rather than Renovate (no app to install); a 14-day cooldown, the same two-week rule;
  `/firmware` kept though Dependabot's runner may not know the `esp` channel (fixed on its first
  run if it fails).
- `publish = false` on Solite's crates rather than allowing wildcards.
- Private vulnerability reporting turned on by the user before the merge.

## Steps

- [x] 1. Living spec updated (the new section)
- [x] 2. Types of the core: not applicable
- [x] 3. Logic in the core: not applicable
- [x] 4. Adapters: not applicable
- [x] 5. API: not applicable
- [x] 6. Interface: not applicable
- [x] 7. `deny.toml`, `publish = false`
- [x] 8. `validate.sh`'s audit group, `scope.sh`'s rule
- [x] 9. `ci.yml`'s audit job; every action pinned; `release_workflow.rs` follows the pins
- [x] 10. `.github/dependabot.yml`, `SECURITY.md`, the review's security list
- [x] 11. Tests (below)
- [x] 12. Docs: architecture, D107, CLAUDE.md, README, reference.md, roadmap, specs index; what
      this change makes false

## Test plan

| Module | Scenario | Expected | Test |
| ------ | -------- | -------- | ---- |
| `validate.sh --only audit` | Nominal: fake `cargo-deny` and `npm` that succeed | Both trees with `--config deny.toml --locked check`, then the three folders with `npm audit --audit-level=high`, in that order; exit 0; the OK line | `validate_audit.rs`: `the_audit_checks_both_rust_trees_then_the_three_npm_folders` |
| `validate.sh --only audit` | cargo-deny missing (HOME and PATH without it) | Exit 1; `cargo install cargo-deny --locked --version 0.21.0`; nothing called | `without_cargo_deny_the_audit_fails_and_says_how_to_install_it` |
| `validate.sh --only audit` | The root tree fails (exit 3) | Exit 3; only the root tree called; no OK line | `a_failing_root_tree_stops_the_audit_with_its_status` |
| `validate.sh --only audit` | The firmware's tree fails | Exit 3; npm not called | `a_failing_firmware_tree_stops_before_npm` |
| `validate.sh --only audit` | npm audit fails in `tools/e2e` (exit 4); also the unreachable registry or database, which is the tool's failure | Exit 4; no OK line | `a_flaw_in_one_npm_folder_fails_the_audit` |
| `validate.sh --pre-merge --only audit` | A docs-only change | The audit runs in full, nothing "skipped" | `a_docs_only_pull_request_still_runs_the_whole_audit` |
| `validate.sh --skip-slow` / `--fast` `--only audit` | The other options | The audit runs in full | `skip_slow_and_fast_do_not_skip_the_audit` |
| `validate.sh --only audit` | The root's channel passed to cargo-deny (the code review's blocking finding: the firmware's folder names `esp`) | Each cargo-deny call runs with `RUSTUP_TOOLCHAIN` = the root's channel | Every nominal test (the fake logs it) |
| `validate.sh --only audit` | `rust-toolchain.toml` names no channel | Exit 1, nothing called | `without_the_roots_channel_the_audit_fails_before_any_check` |
| `validate.sh --only` | An unknown group | Exit 2; the message lists `audit` | `an_unknown_group_lists_audit` |
| `validate.sh` other runs | Not `--only audit` | No audit (R3.5): the block exits before them and nothing else calls cargo-deny | By reading; the full run and `--pre-merge` of Phase 4 run without cargo-deny on the CI's other jobs |
| `scope.sh` | `deny.toml`, `.github/dependabot.yml`, `SECURITY.md`, `.claude/agents/code-reviewer.md` changed | rust, normal, none, no | `scope_script.rs`: `the_audits_policy_and_dependabot_run_the_rust_group` |
| Pins | The repository's workflows and actions | Only the two allowed forms | `repo_security.rs`: `every_action_of_the_repository_is_pinned_by_its_hash` |
| Pins | `uses: actions/checkout@v4` | Reported with its file and line | `a_tag_is_reported` |
| Pins | A full hash without `# vX.Y.Z`, a short hash, `# v4` | Reported | `a_hash_without_its_version_or_a_short_hash_is_reported` |
| Pins | A local action, pinned lines | Accepted | `a_local_action_and_a_pinned_one_pass` |
| Pins (release) | The composite action restores a cache, every action pinned | Green with the hashes | `release_workflow.rs`: `no_cache_is_saved_and_third_party_actions_are_pinned` |
| Dependabot | The repository | Every lockfile folder and composite action listed | `dependabot_watches_every_tree_and_every_action` |
| Dependabot | A folder missing; an inline list | Reported; read as empty | `a_folder_missing_from_dependabot_is_reported`, `an_inline_list_of_folders_is_not_read` |
| Dependabot | Each entry | Weekly, 14-day cooldown, limit 5, a `chore(` prefix | `every_dependabot_entry_is_weekly_with_its_cooldown_and_limit` |
| CI audit job | `ci.yml` | `contents: read` only, no cancel, no `if`, the SHA-256 checked before the install, `--only audit`, the version and hash in `env` | `the_audit_job_checks_its_tool_and_cancels_nothing` |
| `deny.toml` | Each ignore | Has a reason | `every_ignored_advisory_has_its_reason` |
| `deny.toml` | A bare `"RUSTSEC-..."` string, an id without reason | Reported | `a_bare_or_unexplained_ignore_is_reported` |
| `SECURITY.md`, review | The files | The channel named, no e-mail; the security list | `the_security_policy_and_the_reviews_list_exist` |
| Unchanged | cargo-deny on both trees (the demo); the tampered archive | Green with the two ignores; the tamper case is `sha256sum -c`'s, in the CI only | Demo |

## Validation

- [ ] Validate command green
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
