//! `scripts/validate.sh --only audit` (spec 079 R3) run in a temporary git repository, with fake
//! `cargo-deny` and `npm` that write each call to a log and fail when told to: what it calls, in
//! which order, where it stops, and that no option or change skips it. HOME and PATH hold no real
//! cargo-deny, so the result does not depend on the machine.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const VALIDATE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/validate.sh");
const SCOPE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/scope.sh");
static COUNTER: AtomicUsize = AtomicUsize::new(0);

const FAKE_DENY: &str = r#"#!/bin/sh
echo "cargo-deny [${RUSTUP_TOOLCHAIN:-none}] $*" >>"$AUDIT_LOG"
if [ -n "$FAIL_DENY" ]; then
  case " $* " in *" $FAIL_DENY "*) echo "advisories FAILED" >&2; exit 3 ;; esac
fi
"#;

const FAKE_NPM: &str = r#"#!/bin/sh
here=$(pwd -P)
echo "npm ${here#"$REPO/"} $*" >>"$AUDIT_LOG"
if [ -n "$FAIL_NPM" ] && [ "${here#"$REPO/"}" = "$FAIL_NPM" ]; then
  echo "found 1 high severity vulnerability" >&2
  exit 4
fi
"#;

struct Repo {
    dir: PathBuf,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}");
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    fs::write(path, text).expect("write");
}

fn executable(path: &Path, text: &str) {
    write(path, text);
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
}

/// A repository on a branch `change` (one docs file changed since `main`), its three npm folders,
/// ci.yml's DENY_VERSION, and a `bin/` holding fake `npm` and, if `with_deny`, `cargo-deny`.
fn repo(with_deny: bool) -> Repo {
    let dir = std::env::temp_dir().join(format!(
        "solite-audit-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).expect("folder");
    fs::copy(VALIDATE, dir.join("scripts/validate.sh")).expect("copy validate.sh");
    fs::copy(SCOPE, dir.join("scripts/scope.sh")).expect("copy scope.sh");
    // A channel no machine has: the audit must pass it, not take one of its own.
    write(
        &dir.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"9.99\"\n",
    );
    write(
        &dir.join(".github/workflows/ci.yml"),
        "env:\n  DENY_VERSION: 0.21.0\n",
    );
    for folder in ["ui", "tools/z2m-coverage", "tools/e2e"] {
        write(&dir.join(folder).join("package-lock.json"), "{}\n");
    }
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    git(&dir, &["checkout", "-q", "-b", "change"]);
    write(&dir.join("docs/note.md"), "a docs-only change\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "docs"]);
    executable(&dir.join("bin/npm"), FAKE_NPM);
    if with_deny {
        executable(&dir.join("bin/cargo-deny"), FAKE_DENY);
    }
    Repo { dir }
}

fn run(repo: &Repo, args: &[&str], env: &[(&str, &str)]) -> (Output, Vec<String>) {
    let log = repo.dir.join("audit.log");
    let path = format!("{}:/usr/bin:/bin", repo.dir.join("bin").display());
    let mut command = Command::new("/bin/sh");
    command
        .arg("scripts/validate.sh")
        .args(args)
        .current_dir(&repo.dir)
        .env_clear()
        .env("PATH", path)
        .env("HOME", repo.dir.join("home"))
        .env("AUDIT_LOG", &log)
        .env("REPO", fs::canonicalize(&repo.dir).expect("canonical path"));
    for (key, value) in env {
        command.env(key, value);
    }
    let out = command.output().expect("sh runs");
    let calls = fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    (out, calls)
}

fn every_call() -> Vec<String> {
    vec![
        "cargo-deny [9.99] --manifest-path Cargo.toml --config deny.toml --locked check"
            .to_string(),
        "cargo-deny [9.99] --manifest-path firmware/Cargo.toml --config deny.toml --locked check"
            .to_string(),
        "npm ui audit --audit-level=high".to_string(),
        "npm tools/z2m-coverage audit --audit-level=high".to_string(),
        "npm tools/e2e audit --audit-level=high".to_string(),
    ]
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn the_audit_checks_both_rust_trees_then_the_three_npm_folders() {
    let repo = repo(true);
    let (out, calls) = run(&repo, &["--only", "audit"], &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(calls, every_call());
    assert!(stdout(&out).contains("validate --only audit: OK"));
    assert!(stdout(&out).contains("== Audit: the Rust dependencies of firmware/Cargo.toml"));
}

#[test]
fn without_cargo_deny_the_audit_fails_and_says_how_to_install_it() {
    let repo = repo(false);
    let (out, calls) = run(&repo, &["--only", "audit"], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("cargo install cargo-deny --locked --version 0.21.0"),
        "{}",
        stderr(&out)
    );
    assert!(calls.is_empty(), "nothing called: {calls:?}");
    assert!(!stdout(&out).contains("OK"));
}

#[test]
fn a_failing_root_tree_stops_the_audit_with_its_status() {
    let repo = repo(true);
    let (out, calls) = run(&repo, &["--only", "audit"], &[("FAIL_DENY", "Cargo.toml")]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(calls, every_call()[..1].to_vec());
    assert!(!stdout(&out).contains("validate --only audit: OK"));
}

#[test]
fn a_failing_firmware_tree_stops_before_npm() {
    let repo = repo(true);
    let (out, calls) = run(
        &repo,
        &["--only", "audit"],
        &[("FAIL_DENY", "firmware/Cargo.toml")],
    );
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(calls, every_call()[..2].to_vec());
}

#[test]
fn a_flaw_in_one_npm_folder_fails_the_audit() {
    let repo = repo(true);
    let (out, calls) = run(&repo, &["--only", "audit"], &[("FAIL_NPM", "tools/e2e")]);
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(calls, every_call());
    assert!(!stdout(&out).contains("validate --only audit: OK"));
}

#[test]
fn a_docs_only_pull_request_still_runs_the_whole_audit() {
    let repo = repo(true);
    let (out, calls) = run(
        &repo,
        &["--pre-merge", "--base", "main", "--only", "audit"],
        &[],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!stdout(&out).contains("skipped"));
    assert_eq!(calls, every_call());
}

#[test]
fn skip_slow_and_fast_do_not_skip_the_audit() {
    for option in ["--skip-slow", "--fast"] {
        let repo = repo(true);
        let (out, calls) = run(&repo, &[option, "--only", "audit"], &[]);
        assert!(out.status.success(), "{option}: {}", stderr(&out));
        assert_eq!(calls, every_call(), "{option}");
    }
}

#[test]
fn without_the_roots_channel_the_audit_fails_before_any_check() {
    let repo = repo(true);
    write(&repo.dir.join("rust-toolchain.toml"), "[toolchain]\n");
    let (out, calls) = run(&repo, &["--only", "audit"], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("rust-toolchain.toml names no channel"));
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn an_unknown_group_lists_audit() {
    let repo = repo(true);
    let (out, calls) = run(&repo, &["--only", "security"], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("e2e or audit"), "{}", stderr(&out));
    assert!(calls.is_empty());
}
