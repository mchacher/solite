//! `scripts/scope.sh` (spec 074 R3) run in a temporary git repository: a base commit on `main`,
//! then a branch with the scenario's files, and the four lines it prints compared with the table
//! of the spec. It decides whether the engine's memory is measured in QEMU on a pull request, which
//! images are built and which tests run: each rule of the table has its test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/scope.sh");
static COUNTER: AtomicUsize = AtomicUsize::new(0);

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
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    fs::write(path, text).expect("write");
}

/// A repository holding `scripts/scope.sh` and the `base` files on `main`, then a branch `change`.
fn repo(base: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "solite-scope-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).expect("folder");
    fs::copy(SCRIPT, dir.join("scripts/scope.sh")).expect("copy scope.sh");
    git(&dir, &["init", "-q"]);
    write(&dir, "README.md", "base\n");
    for (file, text) in base {
        write(&dir, file, text);
    }
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    git(&dir, &["checkout", "-q", "-b", "change"]);
    dir
}

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("sh")
        .arg("scripts/scope.sh")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("sh runs");
    assert!(
        out.status.success(),
        "scope.sh: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("utf-8");
    let _ = fs::remove_dir_all(dir);
    text
}

/// The four lines for a change that adds (and commits) these files.
fn scope(files: &[&str]) -> String {
    let dir = repo(&[]);
    for file in files {
        // scripts/scope.sh itself is in the repository: a change appends a comment to it.
        let path = dir.join(file);
        let before = fs::read_to_string(&path).unwrap_or_default();
        write(&dir, file, &format!("{before}\n# changed\n"));
    }
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "change"]);
    run(&dir, &["main"])
}

fn expect(groups: &str, level: &str, images: &str, tools: &str) -> String {
    let groups = if groups.is_empty() {
        String::new()
    } else {
        format!(" {groups}")
    };
    format!("groups:{groups}\nlevel: {level}\nimages: {images}\ntools: {tools}\n")
}

#[test]
fn the_sowel_subset_runs_the_rust_group() {
    assert_eq!(
        scope(&["docs/sowel-subset.md"]),
        expect("rust", "normal", "none", "no")
    );
}

#[test]
fn the_living_spec_runs_the_rust_group_at_the_docs_level() {
    assert_eq!(
        scope(&["docs/living-spec/zones.md"]),
        expect("rust", "docs", "none", "no")
    );
}

#[test]
fn docs_and_specs_only_run_nothing() {
    assert_eq!(
        scope(&["docs/x.md", "specs/074-x/spec.md", "inputs/a.pdf"]),
        expect("", "docs", "none", "no")
    );
}

#[test]
fn the_firmware_builds_every_image_and_runs_qemu() {
    // tools: box_script.rs checks that only radio_uart.rs names the radio's pins.
    assert_eq!(
        scope(&["firmware/src/main.rs"]),
        expect("rust firmware qemu", "critical", "all", "yes")
    );
}

#[test]
fn a_script_the_qemu_image_embeds_runs_qemu() {
    assert_eq!(
        scope(&["crates/core/tests/fixtures/scripts/big-recipe.js"]),
        expect("rust firmware qemu", "critical", "code", "no")
    );
}

#[test]
fn a_dependency_builds_every_image_and_runs_qemu() {
    for file in ["vendor/x/lib.rs", "Cargo.lock", "rust-toolchain.toml"] {
        assert_eq!(
            scope(&[file]),
            expect("rust firmware qemu", "critical", "all", "yes"),
            "{file}"
        );
    }
}

#[test]
fn a_memory_test_of_the_core_runs_qemu() {
    assert_eq!(
        scope(&["crates/core/tests/script_memory.rs"]),
        expect("rust firmware qemu", "critical", "code", "no")
    );
}

#[test]
fn a_test_of_the_core_runs_the_rust_group_only() {
    assert_eq!(
        scope(&["crates/core/tests/engine.rs"]),
        expect("rust", "normal", "none", "no")
    );
}

#[test]
fn the_binding_plans_shared_with_the_interface_run_both_sides() {
    assert_eq!(
        scope(&["crates/core/tests/fixtures/binding-plans.json"]),
        expect("rust ui", "normal", "none", "no")
    );
}

/// The interface's table is the core's (spec 127): the Rust test that compares them runs too.
#[test]
fn the_contracts_the_interface_loads_run_the_core_too() {
    assert_eq!(
        scope(&["ui/src/lib/equipment-contracts.json"]),
        expect("rust ui firmware", "normal", "radio", "no")
    );
}

#[test]
fn a_test_of_the_simulator_runs_the_rust_group_only() {
    assert_eq!(
        scope(&["crates/sim/tests/scenario.rs"]),
        expect("rust", "normal", "none", "no")
    );
}

/// The repository's own files, as git tracks them (and the new ones it does not ignore).
fn repository_files() -> Vec<String> {
    let out = Command::new("git")
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .output()
        .expect("git runs");
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .expect("utf-8")
        .lines()
        .map(str::to_string)
        .collect()
}

/// A `case` pattern of the shell: `*` is any text, `/` included; the rest is literal.
fn matches(pattern: &str, file: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == file,
        Some((head, rest)) => file.strip_prefix(head).is_some_and(|tail| {
            (0..=tail.len())
                .filter(|i| tail.is_char_boundary(*i))
                .any(|i| matches(rest, &tail[i..]))
        }),
    }
}

/// A rule that names a path the repository does not have protects nothing (audit of 2026-12-29:
/// `crates/core/src/storage*` and `home/save*` matched no file).
#[test]
fn every_path_the_table_names_exists() {
    let script = fs::read_to_string(SCRIPT)
        .expect("scope.sh")
        .replace("\\\n", " ");
    let files = repository_files();
    let mut inside = false;
    let mut patterns = 0;
    let mut missing = Vec::new();
    for line in script.lines().map(str::trim) {
        if line == "case \"$f\" in" {
            inside = true;
        } else if line == "esac" {
            inside = false;
        } else if inside && !line.starts_with('#') && !line.starts_with("rule ") {
            let Some((names, _)) = line.split_once(')') else {
                continue;
            };
            for pattern in names.split('|').map(str::trim) {
                patterns += 1;
                if !files.iter().any(|f| matches(pattern, f)) {
                    missing.push(pattern.to_string());
                }
            }
        }
    }
    assert!(patterns > 30, "the table was not read: {patterns} patterns");
    assert!(
        missing.is_empty(),
        "scope.sh names no file with {missing:?}"
    );
}

#[test]
fn the_cores_critical_paths_run_qemu_at_the_critical_level() {
    let files = repository_files();
    for file in [
        "crates/core/src/engine/mod.rs",
        "crates/core/src/engine/slots.rs",
        "crates/core/src/engine/saver.rs",
        "crates/core/src/history/ring.rs",
        "crates/core/src/storage_mount.rs",
        "crates/core/src/update/mod.rs",
        "crates/core/src/backup/mod.rs",
        "crates/core/src/recipes/script/mod.rs",
    ] {
        assert!(files.iter().any(|f| f == file), "{file} does not exist");
        assert_eq!(
            scope(&[file]),
            expect("rust firmware qemu", "critical", "code", "no"),
            "{file}"
        );
    }
}

/// `sowel_contract.rs` reads it: a change that touches only it can turn that test red.
#[test]
fn the_decisions_run_the_rust_group() {
    assert_eq!(
        scope(&["docs/decisions.md"]),
        expect("rust", "normal", "none", "no")
    );
}

#[test]
fn the_core_runs_qemu_at_the_normal_level() {
    assert_eq!(
        scope(&["crates/core/src/orders/queue.rs"]),
        expect("rust firmware qemu", "normal", "code", "no")
    );
}

#[test]
fn a_manifest_or_the_simulator_runs_qemu() {
    for file in [
        "crates/core/Cargo.toml",
        "crates/sim/src/lib.rs",
        "crates/recipe-sdk/src/lib.rs",
        "Cargo.toml",
    ] {
        assert_eq!(
            scope(&[file]),
            expect("rust firmware qemu", "normal", "code", "no"),
            "{file}"
        );
    }
}

#[test]
fn a_script_recipe_runs_qemu_at_the_critical_level() {
    assert_eq!(
        scope(&["recipes/scripts/motion-light.js"]),
        expect("rust firmware qemu", "critical", "code", "no")
    );
}

#[test]
fn another_recipe_file_builds_the_images_without_qemu() {
    assert_eq!(
        scope(&["recipes/catalog.json"]),
        expect("rust firmware", "normal", "code", "no")
    );
}

#[test]
fn the_interface_embedding_builds_the_radio_image() {
    assert_eq!(
        scope(&["crates/ui-embed/src/lib.rs"]),
        expect("rust firmware", "normal", "radio", "no")
    );
}

#[test]
fn a_test_of_the_boxs_scripts_runs_them() {
    for file in [
        "crates/host/tests/box_script.rs",
        "crates/host/tests/box_session_script.rs",
        "crates/host/tests/demo_script.rs",
        "crates/host/tests/measure_script.rs",
    ] {
        assert_eq!(
            scope(&[file]),
            expect("rust", "normal", "none", "yes"),
            "{file}"
        );
    }
}

#[test]
fn the_host_runs_the_rust_group_only() {
    assert_eq!(
        scope(&["crates/host/src/main.rs"]),
        expect("rust", "normal", "none", "no")
    );
}

#[test]
fn the_interfaces_tests_build_no_image() {
    for file in [
        "ui/src/App.test.tsx",
        "ui/src/lib/x.test.ts",
        "ui/src/test-setup.ts",
        "ui/src/test-utils.ts",
        "ui/vitest.config.ts",
        "ui/eslint.config.js",
    ] {
        assert_eq!(
            scope(&[file]),
            expect("ui", "normal", "none", "no"),
            "{file}"
        );
    }
}

#[test]
fn the_interface_builds_the_radio_image_without_qemu() {
    assert_eq!(
        scope(&["ui/src/App.tsx"]),
        expect("ui firmware", "normal", "radio", "no")
    );
}

#[test]
fn the_tools_run_the_ui_group() {
    assert_eq!(
        scope(&["tools/z2m-coverage/src/x.ts"]),
        expect("ui", "normal", "none", "no")
    );
}

#[test]
fn the_boxs_scripts_run_their_tests_only() {
    for file in [
        "scripts/box.sh",
        "scripts/box-session.sh",
        "scripts/demo-garage.sh",
        "scripts/measure-api.sh",
    ] {
        assert_eq!(
            scope(&[file]),
            expect("rust", "normal", "none", "yes"),
            "{file}"
        );
    }
}

#[test]
fn the_release_files_run_the_slow_rust_tests_without_qemu() {
    for file in [
        "scripts/release.sh",
        "scripts/release-verdict.sh",
        "release/recipe-key.pub",
        ".github/workflows/release.yml",
    ] {
        assert_eq!(
            scope(&[file]),
            expect("rust", "critical", "none", "no"),
            "{file}"
        );
    }
}

#[test]
fn the_verdicts_scripts_and_the_ci_run_everything() {
    for file in [
        "scripts/qemu.sh",
        "scripts/lib/firmware.sh",
        "scripts/lib/rust-tests.sh",
        "scripts/validate.sh",
        "scripts/scope.sh",
        ".github/workflows/ci.yml",
        ".github/actions/firmware-toolchain/action.yml",
        "scripts/other.sh",
    ] {
        assert_eq!(
            scope(&[file]),
            expect("rust ui firmware qemu", "critical", "all", "yes"),
            "{file}"
        );
    }
}

#[test]
fn the_hooks_and_other_workflows_run_the_rust_group() {
    for file in [".githooks/pre-commit", ".github/workflows/pages.yml"] {
        assert_eq!(
            scope(&[file]),
            expect("rust", "normal", "none", "no"),
            "{file}"
        );
    }
}

#[test]
fn the_audits_policy_and_dependabot_run_the_rust_group() {
    for file in [
        "deny.toml",
        ".github/dependabot.yml",
        "SECURITY.md",
        ".claude/agents/code-reviewer.md",
    ] {
        assert_eq!(
            scope(&[file]),
            expect("rust", "normal", "none", "no"),
            "{file}"
        );
    }
}

#[test]
fn an_unknown_file_runs_every_build_group() {
    assert_eq!(
        scope(&["Makefile"]),
        expect("rust ui firmware", "normal", "all", "no")
    );
}

#[test]
fn the_interface_and_the_core_build_the_cores_images() {
    assert_eq!(
        scope(&["ui/src/App.tsx", "crates/core/src/orders/queue.rs"]),
        expect("rust ui firmware qemu", "normal", "code", "no")
    );
}

#[test]
fn the_interface_and_the_firmware_build_every_image() {
    assert_eq!(
        scope(&["ui/src/App.tsx", "firmware/src/main.rs"]),
        expect("rust ui firmware qemu", "critical", "all", "yes")
    );
}

#[test]
fn an_interface_test_and_a_component_build_the_radio_image() {
    assert_eq!(
        scope(&["ui/src/App.test.tsx", "ui/src/App.tsx"]),
        expect("ui firmware", "normal", "radio", "no")
    );
}

#[test]
fn no_change_runs_nothing() {
    let dir = repo(&[]);
    assert_eq!(run(&dir, &["main"]), expect("", "docs", "none", "no"));
}

#[test]
fn a_deleted_file_counts_by_its_path() {
    let dir = repo(&[("crates/core/src/orders/queue.rs", "x\n")]);
    git(&dir, &["rm", "-q", "crates/core/src/orders/queue.rs"]);
    git(&dir, &["commit", "-q", "-m", "delete"]);
    assert_eq!(
        run(&dir, &["main"]),
        expect("rust firmware qemu", "normal", "code", "no")
    );
}

#[test]
fn a_name_with_a_space_is_one_file() {
    assert_eq!(
        scope(&["ui/src/a b.test.tsx"]),
        expect("ui", "normal", "none", "no")
    );
}

#[test]
fn an_uncommitted_file_counts() {
    let dir = repo(&[]);
    write(&dir, "firmware/src/new.rs", "x\n");
    assert_eq!(
        run(&dir, &["main"]),
        expect("rust firmware qemu", "critical", "all", "yes")
    );
}

#[test]
fn a_release_bump_runs_the_rust_groups_quick_checks() {
    let dir = repo(&[("Cargo.toml", "[workspace.package]\nversion = \"0.1.0\"\n")]);
    write(
        &dir,
        "Cargo.toml",
        "[workspace.package]\nversion = \"0.2.0\"\n",
    );
    write(&dir, "docs/release-notes.md", "0.2.0\n");
    git(&dir, &["commit", "-q", "-am", "bump"]);
    assert_eq!(run(&dir, &["main"]), expect("rust", "docs", "none", "no"));
}

#[test]
fn an_unreadable_base_runs_everything() {
    let dir = repo(&[]);
    assert_eq!(
        run(&dir, &["no-such-ref"]),
        expect("rust ui firmware qemu", "critical", "all", "yes")
    );
}

#[test]
fn crates_names_the_changed_packages() {
    let dir = repo(&[(
        "crates/host/Cargo.toml",
        "[package]\nname = \"solite-host\"\n",
    )]);
    write(&dir, "crates/host/src/main.rs", "x\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "host"]);
    assert_eq!(run(&dir, &["--crates", "main"]), "solite-host \n");
}
