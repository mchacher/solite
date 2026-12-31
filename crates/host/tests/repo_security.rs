//! The repository's supply-chain rules (spec 079): every GitHub action is pinned by its commit
//! hash (R6), and Dependabot watches every dependency tree and every action (R5). They read the
//! repository's own files; each checker is also run on a small example that must fail.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The references of `uses:` lines that are neither a local action (`./...`) nor
/// `owner/repo[/path]@<40 lowercase hex> # vX.Y.Z`, as `file:line: reference`.
fn unpinned(file: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start().trim_start_matches("- ").trim_start();
        let Some(reference) = trimmed.strip_prefix("uses:") else {
            continue;
        };
        let reference = reference.trim();
        if reference.starts_with("./") || is_pinned(reference) {
            continue;
        }
        found.push(format!("{file}:{}: {reference}", index + 1));
    }
    found
}

fn is_pinned(reference: &str) -> bool {
    let Some((action, rest)) = reference.split_once('@') else {
        return false;
    };
    let Some((hash, comment)) = rest.split_once(" # ") else {
        return false;
    };
    let owner_repo = action.split('/').count() >= 2 && !action.contains(' ');
    let hash_ok = hash.len() == 40 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let version_ok = comment
        .strip_prefix('v')
        .map(|v| {
            let parts: Vec<&str> = v.split('.').collect();
            parts.len() == 3
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        })
        .unwrap_or(false);
    owner_repo && hash_ok && version_ok
}

/// The workflow and composite-action files, relative to the root.
fn action_files() -> Vec<String> {
    let mut files = Vec::new();
    for entry in fs::read_dir(root().join(".github/workflows")).expect("workflows") {
        let name = entry
            .expect("entry")
            .file_name()
            .into_string()
            .expect("utf-8");
        if name.ends_with(".yml") || name.ends_with(".yaml") {
            files.push(format!(".github/workflows/{name}"));
        }
    }
    for dir in action_dirs() {
        files.push(format!("{dir}/action.yml"));
    }
    files.sort();
    files
}

/// `.github/actions/<name>`, one per composite action.
fn action_dirs() -> Vec<String> {
    let mut dirs: Vec<String> = fs::read_dir(root().join(".github/actions"))
        .expect("actions")
        .map(|e| e.expect("entry").file_name().into_string().expect("utf-8"))
        .map(|name| format!(".github/actions/{name}"))
        .collect();
    dirs.sort();
    dirs
}

#[test]
fn every_action_of_the_repository_is_pinned_by_its_hash() {
    let mut found = Vec::new();
    for file in action_files() {
        let text = fs::read_to_string(root().join(&file)).expect("read");
        found.extend(unpinned(&file, &text));
    }
    assert!(
        found.is_empty(),
        "pin these by commit hash, `@<sha> # vX.Y.Z`:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_tag_is_reported() {
    assert_eq!(
        unpinned("ci.yml", "steps:\n      - uses: actions/checkout@v4\n"),
        vec!["ci.yml:2: actions/checkout@v4".to_string()]
    );
}

#[test]
fn a_hash_without_its_version_or_a_short_hash_is_reported() {
    let text = "\
      - uses: actions/cache@0057852bfaa89a56745cba8c7296529d2fc39830
      - uses: actions/cache@0057852b # v4.3.0
      - uses: actions/cache@0057852bfaa89a56745cba8c7296529d2fc39830 # v4
";
    assert_eq!(unpinned("x.yml", text).len(), 3);
}

#[test]
fn a_local_action_and_a_pinned_one_pass() {
    let text = "\
      - uses: ./.github/actions/firmware-toolchain
      - uses: actions/cache/restore@0057852bfaa89a56745cba8c7296529d2fc39830 # v4.3.0
    - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
";
    assert!(unpinned("x.yml", text).is_empty());
}

/// Dependabot's entries, one text block each, from `- package-ecosystem:` to the next.
fn dependabot_blocks(text: &str) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("- package-ecosystem:") {
            blocks.push(String::new());
        }
        if let Some(block) = blocks.last_mut() {
            block.push_str(line);
            block.push('\n');
        }
    }
    blocks
}

/// The folders (`/`, `/firmware`...) each entry names, by ecosystem, from `directories:` written
/// as a block list (the form R5 uses).
fn dependabot_dirs(text: &str) -> Vec<(String, BTreeSet<String>)> {
    let mut entries = Vec::new();
    for block in dependabot_blocks(text) {
        let mut ecosystem = String::new();
        let mut dirs = BTreeSet::new();
        let mut in_list = false;
        for line in block.lines() {
            let trimmed = line.trim();
            if let Some(e) = trimmed.strip_prefix("- package-ecosystem:") {
                ecosystem = e.trim().to_string();
            } else if trimmed == "directories:" {
                in_list = true;
            } else if in_list && trimmed.starts_with("- ") {
                let dir = trimmed[2..].trim().trim_matches('"').trim_matches('\'');
                dirs.insert(dir.to_string());
            } else {
                in_list = false;
            }
        }
        entries.push((ecosystem, dirs));
    }
    entries
}

/// The folders holding `name`, as `/` or `/<path>`, outside generated and vendored trees and the
/// worktrees under `.claude/`.
fn folders_holding(name: &str) -> BTreeSet<String> {
    fn walk(dir: &Path, rel: &str, name: &str, out: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let file = entry.file_name().into_string().unwrap_or_default();
            let path = entry.path();
            if path.is_dir() {
                let skip = file.starts_with('.')
                    || matches!(file.as_str(), "node_modules" | "target" | "vendor" | "dist");
                if !skip {
                    walk(&path, &format!("{rel}/{file}"), name, out);
                }
            } else if file == name {
                out.insert(if rel.is_empty() {
                    "/".to_string()
                } else {
                    rel.to_string()
                });
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(&root(), "", name, &mut out);
    out
}

/// What `expected` lists that Dependabot's `ecosystem` entry does not.
fn missing(
    entries: &[(String, BTreeSet<String>)],
    ecosystem: &str,
    expected: &BTreeSet<String>,
) -> Vec<String> {
    let listed: BTreeSet<String> = entries
        .iter()
        .filter(|(e, _)| e == ecosystem)
        .flat_map(|(_, dirs)| dirs.iter().cloned())
        .collect();
    expected
        .difference(&listed)
        .map(|dir| format!("{ecosystem}: {dir}"))
        .collect()
}

#[test]
fn dependabot_watches_every_tree_and_every_action() {
    let text = fs::read_to_string(root().join(".github/dependabot.yml")).expect("dependabot.yml");
    let entries = dependabot_dirs(&text);
    let mut actions: BTreeSet<String> = action_dirs().iter().map(|d| format!("/{d}")).collect();
    actions.insert("/".to_string());
    let mut found = missing(&entries, "cargo", &folders_holding("Cargo.lock"));
    found.extend(missing(
        &entries,
        "npm",
        &folders_holding("package-lock.json"),
    ));
    found.extend(missing(&entries, "github-actions", &actions));
    assert!(
        found.is_empty(),
        "add to .github/dependabot.yml:\n{}",
        found.join("\n")
    );
    // The trees are the ones known on 2026-11-30, so a walk that finds nothing fails too.
    assert!(folders_holding("Cargo.lock").contains("/firmware"));
    assert!(folders_holding("package-lock.json").contains("/tools/e2e"));
}

#[test]
fn a_folder_missing_from_dependabot_is_reported() {
    let text = "updates:\n  - package-ecosystem: npm\n    directories:\n      - \"/ui\"\n    schedule:\n      interval: weekly\n";
    let entries = dependabot_dirs(text);
    let expected: BTreeSet<String> = ["/ui", "/tools/e2e"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        missing(&entries, "npm", &expected),
        vec!["npm: /tools/e2e".to_string()]
    );
}

#[test]
fn an_inline_list_of_folders_is_not_read() {
    // R5 writes `directories:` as a block list; any other form reads as no folder, so the
    // folders test fails instead of passing on a list it cannot read.
    let entries = dependabot_dirs("  - package-ecosystem: npm\n    directories: [\"/ui\"]\n");
    assert_eq!(entries.len(), 1);
    assert!(entries[0].1.is_empty());
}

#[test]
fn every_dependabot_entry_is_weekly_with_its_cooldown_and_limit() {
    let text = fs::read_to_string(root().join(".github/dependabot.yml")).expect("dependabot.yml");
    let blocks = dependabot_blocks(&text);
    assert_eq!(blocks.len(), 3, "cargo, npm, github-actions");
    for block in &blocks {
        for needle in [
            "interval: weekly",
            "default-days: 14",
            "open-pull-requests-limit: 5",
            "prefix: chore(",
        ] {
            assert!(block.contains(needle), "{needle} missing in:\n{block}");
        }
    }
}

/// The lines of one job of a workflow, from `  <name>:` to the next job.
fn job<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("  {name}:");
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line == header {
            inside = true;
        } else if inside
            && line.starts_with("  ")
            && !line.starts_with("   ")
            && !line.trim().is_empty()
            && !line.trim_start().starts_with('#')
        {
            break;
        }
        if inside {
            lines.push(line);
        }
    }
    lines
}

#[test]
fn the_audit_job_checks_its_tool_and_cancels_nothing() {
    let ci = fs::read_to_string(root().join(".github/workflows/ci.yml")).expect("ci.yml");
    let body = job(&ci, "audit").join("\n");
    assert!(body.contains("name: validate (audit)"), "the audit job");
    assert!(body.contains("timeout-minutes: 10"));
    assert!(body.contains("contents: read") && !body.contains("write"));
    assert!(
        !body.contains("gh run cancel"),
        "its failure cancels nothing"
    );
    assert!(!body.contains("if:"), "it runs on every event");
    let check = body
        .find("sha256sum -c")
        .expect("the archive's SHA-256 checked");
    let install = body.find("install -m 0755").expect("installed");
    assert!(check < install, "checked before it is installed");
    assert!(body.contains("sh scripts/validate.sh --only audit"));
    for var in ["DENY_VERSION: ", "DENY_SHA256: "] {
        assert!(ci.contains(var), "{var}");
    }
}

#[test]
fn the_contract_job_runs_at_night_only_and_reads_sowel() {
    let read = |name: &str| {
        fs::read_to_string(root().join(".github/workflows").join(name)).expect("a workflow")
    };
    // Apart from the nightly verdict on Solite.
    assert!(!read("ci.yml").contains("sowel_contract"));
    let contract = read("contract.yml");
    assert!(contract.contains("schedule:") && contract.contains("workflow_dispatch:"));
    assert!(!contract.contains("pull_request:") && !contract.contains("push:"));
    let body = job(&contract, "contract").join("\n");
    assert!(body.contains("timeout-minutes: 20"));
    assert!(body.contains("contents: read") && !body.contains("write"));
    assert_eq!(body.matches("actions/checkout@").count(), 2);
    assert_eq!(body.matches("persist-credentials: false").count(), 2);
    assert!(body.contains("repository: mchacher/sowel") && body.contains("ref: main"));
    assert!(body.contains("SOWEL_STRICT: \"1\""));
    assert!(body.contains("--test sowel_contract"));
}

/// The entries of `deny.toml`'s `ignore = [...]` that are not an inline table with an id and a
/// non-empty reason (cargo-deny also accepts a bare `"RUSTSEC-..."` string, with no reason).
fn ignores_without_reason(deny: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut inside = false;
    for line in deny.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("ignore = [") {
            inside = true;
            continue;
        }
        if !inside || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with(']') {
            inside = false;
            continue;
        }
        let reason = trimmed.split("reason = \"").nth(1).unwrap_or("");
        let ok = trimmed.starts_with("{ id = \"")
            && reason.trim_end_matches(['"', '}', ',', ' ']).len() > 10;
        if !ok {
            found.push(trimmed.to_string());
        }
    }
    found
}

#[test]
fn every_ignored_advisory_has_its_reason() {
    let deny = fs::read_to_string(root().join("deny.toml")).expect("deny.toml");
    assert!(deny.contains("{ id = \"RUSTSEC-"), "the ignores are read");
    let found = ignores_without_reason(&deny);
    assert!(found.is_empty(), "ignores without their reason: {found:?}");
}

#[test]
fn a_bare_or_unexplained_ignore_is_reported() {
    let deny = "[advisories]\nignore = [\n    # a comment\n    \"RUSTSEC-2027-0001\",\n    { id = \"GHSA-xxxx\" },\n    { id = \"RUSTSEC-2027-0002\", reason = \"not reachable: the backend is never selected\" },\n]\n";
    assert_eq!(ignores_without_reason(deny).len(), 2);
}

#[test]
fn the_security_policy_and_the_reviews_list_exist() {
    let policy = fs::read_to_string(root().join("SECURITY.md")).expect("SECURITY.md");
    assert!(policy.contains("private vulnerability reporting"));
    assert!(!policy.contains('@'), "no e-mail address");
    let reviewer =
        fs::read_to_string(root().join(".claude/agents/code-reviewer.md")).expect("code-reviewer");
    assert!(reviewer.contains("**Security** (spec 079)"));
}

/// "Never a panic outside tests" (CLAUDE.md): on the box a panic is a reboot (`panic = abort`), so
/// the two crates that read what devices, files and requests send have clippy refuse the calls that
/// panic. The lint itself runs in the validate command's clippy.
#[test]
fn the_core_and_the_recipe_sdk_refuse_a_panic_outside_tests() {
    for file in ["crates/core/src/lib.rs", "crates/recipe-sdk/src/lib.rs"] {
        let text = fs::read_to_string(root().join(file)).expect("lib.rs");
        let code: String = text.split_whitespace().collect();
        assert!(
            code.contains(
                "#![cfg_attr(not(test),deny(clippy::unwrap_used,clippy::expect_used,clippy::panic))]"
            ),
            "{file} does not deny unwrap, expect and panic outside tests"
        );
    }
}
