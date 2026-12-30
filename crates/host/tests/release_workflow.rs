//! `.github/workflows/release.yml` and its composite action (spec 038, R3): plain text checks, since
//! a workflow cannot be run here. They guard the rules that keep the signing key safe: where the
//! secret is read, which job may write, when a job runs, and that no cache is saved.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

const WORKFLOW: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../.github/workflows/release.yml"
);
const ACTION: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../.github/actions/firmware-toolchain/action.yml"
);
const CI: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../.github/workflows/ci.yml"
);

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The lines of one top-level job (from `  <name>:` up to the next job), comments left out.
fn job(text: &str, name: &str) -> Vec<String> {
    let header = format!("  {name}:");
    let mut inside = false;
    let mut lines = Vec::new();
    let mut in_jobs = false;
    for line in text.lines() {
        if line == "jobs:" {
            in_jobs = true;
            continue;
        }
        if !in_jobs {
            continue;
        }
        let is_job_header = line.starts_with("  ")
            && !line.starts_with("   ")
            && !line.trim_start().starts_with('#')
            && line.trim_end().ends_with(':');
        if is_job_header {
            inside = line == header;
            continue;
        }
        if inside && !line.trim_start().starts_with('#') {
            lines.push(line.to_string());
        }
    }
    assert!(!lines.is_empty(), "job {name} not found");
    lines
}

fn code_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect()
}

const TAG_IF: &str = "if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')";

#[test]
fn contents_write_is_only_in_the_publish_job() {
    let text = read(WORKFLOW);
    let writers: Vec<&str> = code_lines(&text)
        .into_iter()
        .filter(|l| l.contains("contents: write"))
        .collect();
    assert_eq!(
        writers.len(),
        1,
        "one `contents: write` expected: {writers:?}"
    );
    assert!(
        job(&text, "publish")
            .iter()
            .any(|l| l.contains("contents: write"))
    );
    // The workflow's own permissions are read-only.
    assert!(text.contains("\npermissions:\n  contents: read\n"));
}

#[test]
fn the_secrets_are_read_by_two_steps_of_the_sign_job_only() {
    let text = read(WORKFLOW);
    // Every line that names a key variable and reads a secret is one of the two `env:` entries
    // (the signing key, and the old key of a bridging release, spec 040).
    for l in code_lines(&text)
        .into_iter()
        .filter(|l| l.contains("SOLITE_UPDATE_KEY") && l.contains("secrets."))
    {
        assert!(
            matches!(
                l.trim(),
                "SOLITE_UPDATE_KEY: ${{ secrets.SOLITE_UPDATE_KEY }}"
                    | "SOLITE_UPDATE_KEY_PREVIOUS: ${{ secrets.SOLITE_UPDATE_KEY_PREVIOUS }}"
            ),
            "{l}"
        );
    }
    // `secrets.` appears four times in the whole workflow (two secrets, two steps), all in the
    // sign job.
    let secrets: Vec<&str> = code_lines(&text)
        .into_iter()
        .filter(|l| l.contains("secrets."))
        .collect();
    assert_eq!(secrets.len(), 4, "{secrets:?}");
    let sign = job(&text, "sign");
    for name in [
        "secrets.SOLITE_UPDATE_KEY }}",
        "secrets.SOLITE_UPDATE_KEY_PREVIOUS }}",
    ] {
        assert_eq!(
            sign.iter().filter(|l| l.contains(name)).count(),
            2,
            "{name}"
        );
    }
    // The job that runs third-party build code (build.rs, cmake, pip, npm) never names a secret.
    for other in ["firmware", "dry-run", "publish"] {
        assert!(
            job(&text, other)
                .iter()
                .all(|l| !l.contains("SOLITE_UPDATE_KEY")),
            "{other} must not name the secret"
        );
    }
    // The normal command is unchanged; the bridge's reads the old key to sign and the new one as
    // the next key.
    assert!(
        sign.iter()
            .any(|l| l.contains("--key-env SOLITE_UPDATE_KEY \\"))
    );
    let body = sign.join("\n");
    assert!(body.contains("--key-env SOLITE_UPDATE_KEY_PREVIOUS"));
    assert!(body.contains("--next-key-env SOLITE_UPDATE_KEY \\"));
    // The key is never passed on a command line.
    assert!(!text.contains("--key $"));
    assert!(!text.contains("--next-key $"));
}

#[test]
fn a_bridge_without_its_secret_is_refused_and_a_normal_release_keeps_its_command() {
    let text = read(WORKFLOW);
    let body = job(&text, "sign").join("\n");
    // The refusal step: the file present, the old key empty, an error and no release.
    let refusal = body
        .find("[ -f release/update-key.bridge ] && [ -z \"$SOLITE_UPDATE_KEY_PREVIOUS\" ]")
        .expect("the bridge's refusal");
    assert!(body[refusal..].contains("::error::release/update-key.bridge is present but the secret SOLITE_UPDATE_KEY_PREVIOUS is not set"));
    // Unset right after, before the other refusals and the build.
    let unset = body.find("unset SOLITE_UPDATE_KEY_PREVIOUS").unwrap();
    assert!(refusal < unset);
    assert!(unset < body.find("merge-base").unwrap());
    // The signing step: the bridge's command under the file's test, the current one in `else`.
    let step = body.find("Sign and check the release").unwrap();
    let signing = &body[step..];
    let test = signing.find("if [ -f release/update-key.bridge ]").unwrap();
    let bridge = signing
        .find("--key-env SOLITE_UPDATE_KEY_PREVIOUS")
        .unwrap();
    let normal = signing.find("--key-env SOLITE_UPDATE_KEY \\").unwrap();
    assert!(test < bridge && bridge < signing.find("else").unwrap());
    assert!(signing.find("else").unwrap() < normal);
    // The firmware job is unchanged: it builds with the committed public key, no bridge.
    assert!(
        job(&text, "firmware")
            .iter()
            .all(|l| !l.contains("bridge") && !l.contains("--next-key"))
    );
}

#[test]
fn the_dry_run_of_a_bridge_makes_its_own_second_key_and_bridge_file_and_reads_no_secret() {
    let text = read(WORKFLOW);
    let dry = job(&text, "dry-run").join("\n");
    let test = dry.find("if [ -f release/update-key.bridge ]").unwrap();
    let bridge = &dry[test..];
    assert!(bridge.contains("--update-keygen \"$RUNNER_TEMP/dry/next-key\""));
    assert!(bridge.contains("echo \"version $version\""));
    assert!(bridge.contains("echo \"previous $(cat \"$RUNNER_TEMP/dry/key.pub\")\""));
    for option in [
        "--key-file \"$RUNNER_TEMP/dry/key\"",
        "--next-key-file \"$RUNNER_TEMP/dry/next-key\"",
        "--public-key-file \"$RUNNER_TEMP/dry/next-key.pub\"",
        "--bridge-file \"$RUNNER_TEMP/dry/update-key.bridge\"",
    ] {
        assert!(bridge.contains(option), "{option}");
    }
    // Without the file, the dry run is the current one.
    let else_at = bridge.find("else").unwrap();
    assert!(
        bridge[else_at..].contains("--public-key-file \"$RUNNER_TEMP/dry/key.pub\"")
            && !bridge[else_at..].contains("--next-key-file")
    );
    assert!(!dry.contains("secrets.") && !dry.contains("SOLITE_UPDATE_KEY"));
}

#[test]
fn the_sign_job_builds_nothing_but_the_host_program() {
    let text = read(WORKFLOW);
    let body = job(&text, "sign").join("\n");
    assert!(!body.contains("firmware-toolchain"));
    for tool in [
        "npm",
        "espup",
        "export-esp.sh",
        "setup-node",
        "--build-only",
    ] {
        assert!(!body.contains(tool), "the sign job holds the key: {tool}");
    }
    assert!(body.contains("cargo build -p solite-host --release"));
    assert!(body.contains("--prebuilt \"$RUNNER_TEMP/firmware\""));
    assert!(body.contains("name: firmware"));
}

#[test]
fn the_firmware_job_has_no_environment_no_secret_and_reads_only() {
    let text = read(WORKFLOW);
    let firmware = job(&text, "firmware");
    assert!(firmware.iter().any(|l| l.trim() == TAG_IF));
    assert!(firmware.iter().any(|l| l.trim() == "contents: read"));
    assert!(
        firmware
            .iter()
            .all(|l| !l.contains("environment:") && !l.contains("secrets."))
    );
    let body = firmware.join("\n");
    assert!(body.contains("uses: ./.github/actions/firmware-toolchain"));
    assert!(body.contains(
        "sh scripts/release.sh \"${GITHUB_REF_NAME#v}\" --build-only --out \"$RUNNER_TEMP/build\""
    ));
    assert!(!body.contains("--key"));
    assert!(body.contains("name: firmware"));
}

#[test]
fn the_sign_job_runs_in_the_release_environment_on_a_tag_only() {
    let text = read(WORKFLOW);
    let sign = job(&text, "sign");
    assert!(sign.iter().any(|l| l.trim() == "environment: release"));
    assert!(sign.iter().any(|l| l.trim() == TAG_IF));
    assert!(sign.iter().any(|l| l.trim() == "needs: firmware"));
    assert!(sign.iter().any(|l| l.trim() == "contents: read"));
    let publish = job(&text, "publish");
    assert!(publish.iter().any(|l| l.trim() == TAG_IF));
    assert!(publish.iter().any(|l| l.trim() == "needs: sign"));
    assert!(publish.iter().all(|l| !l.contains("environment:")));
}

#[test]
fn the_dry_run_is_manual_with_no_environment_and_no_secret() {
    let text = read(WORKFLOW);
    let dry = job(&text, "dry-run");
    assert!(
        dry.iter()
            .any(|l| l.trim() == "if: github.event_name == 'workflow_dispatch'")
    );
    assert!(
        dry.iter()
            .all(|l| !l.contains("environment:") && !l.contains("secrets."))
    );
    assert!(
        dry.iter()
            .all(|l| !l.contains("gh release") && !l.contains("contents: write"))
    );
    assert!(dry.iter().any(|l| l.contains("--update-keygen")));
    // Only the manifest and the checksums are kept, under a name with the commit.
    assert!(
        dry.iter()
            .any(|l| l.contains("name: dry-run-${{ github.sha }}"))
    );
    assert!(dry.iter().any(|l| l.contains("dry-release/manifest.json")));
    assert!(dry.iter().any(|l| l.contains("dry-release/SHA256SUMS")));
    assert!(
        dry.iter()
            .all(|l| !l.contains(".sup") && !l.contains("flash.bin"))
    );
}

#[test]
fn triggers_and_concurrency() {
    let text = read(WORKFLOW);
    assert!(text.contains("  push:\n    tags: [\"v*\"]"));
    assert!(text.contains("  workflow_dispatch:"));
    // One group per kind of run: a dry run never cancels a pending tag run.
    assert!(text.contains(
        "concurrency:\n  group: release-${{ github.event_name }}\n  cancel-in-progress: false"
    ));
}

#[test]
fn publishing_is_refused_without_the_secret_the_key_or_main() {
    let text = read(WORKFLOW);
    let build = job(&text, "sign");
    let body = build.join("\n");
    assert!(body.contains(
        "::error::the secret SOLITE_UPDATE_KEY is not set in the environment release: an unsigned release is never published (see docs/release.md)"
    ));
    assert!(body.contains("[ -z \"$SOLITE_UPDATE_KEY\" ]"));
    // The variable is gone from the refusal step's shell right after the emptiness test.
    let test_at = body.find("[ -z \"$SOLITE_UPDATE_KEY\" ]").unwrap();
    let unset_at = body.find("unset SOLITE_UPDATE_KEY").unwrap();
    assert!(test_at < unset_at);
    assert!(unset_at < body.find("update-key.pub").unwrap());
    assert!(body.contains("release/update-key.pub"));
    assert!(body.contains("git merge-base --is-ancestor \"$GITHUB_SHA\" origin/main"));
    assert!(build.iter().any(|l| l.contains("fetch-depth: 0")));
    // The refusals come before the build.
    let refusal = body.find("merge-base").unwrap();
    assert!(refusal < body.find("rustup").unwrap());
    assert!(refusal < body.find("cargo build").unwrap());
    assert!(body.contains("--out \"$RUNNER_TEMP/release\""));
    assert!(body.contains("name: release"));
}

#[test]
fn no_job_saves_a_cache_through_setup_node() {
    // `cache: npm` makes setup-node save ~/.npm in its post step on a miss.
    for (name, text) in [
        ("release.yml", read(WORKFLOW)),
        ("action.yml", read(ACTION)),
    ] {
        for l in code_lines(&text) {
            assert!(
                !l.trim_start().starts_with("cache:"),
                "{name}: `{l}` saves a cache"
            );
        }
    }
    // No npm cache is restored either: nothing of a previous run's ~/.npm.
    assert!(!read(ACTION).contains("~/.npm"));
}

#[test]
fn the_firmware_job_refuses_a_tag_off_main_before_its_build() {
    let text = read(WORKFLOW);
    let start = text.find("\n  firmware:").unwrap();
    let end = text.find("\n  sign:").unwrap();
    let body = &text[start..end];
    let refusal = body.find("merge-base --is-ancestor").unwrap();
    assert!(body.contains("release/update-key.pub"));
    assert!(refusal < body.find("firmware-toolchain").unwrap());
    assert!(body.contains("fetch-depth: 0"));
    assert!(!body.contains("SOLITE_UPDATE_KEY"));
}

#[test]
fn the_toolchain_keys_and_pins_are_ci_ymls() {
    let action = read(ACTION);
    let ci = read(CI);
    let value = |text: &str, prefix: &str| -> String {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(prefix).map(|v| v.trim().to_string()))
            .unwrap_or_else(|| panic!("no `{prefix}`"))
    };
    // espup's version: the action's default and ci.yml's env.
    assert_eq!(
        value(&action, "default:"),
        value(&ci, "ESPUP_VERSION:"),
        "espup version"
    );
    // The Xtensa toolchain's key: the same text, the version variable aside.
    let key = |text: &str| {
        value(text, "key: esp-toolchain-")
            .replace("${{ inputs.espup-version }}", "<espup>")
            .replace("${{ env.ESPUP_VERSION }}", "<espup>")
    };
    assert_eq!(key(&action), key(&ci), "esp-toolchain key");
    // The rust-cache action: the same commit in ci.yml (every use) and in the action.
    let pin = "Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3";
    for (name, text) in [
        ("action.yml", &action),
        ("ci.yml", &ci),
        ("release.yml", &read(WORKFLOW)),
    ] {
        for l in text.lines().filter(|l| l.contains("Swatinem/rust-cache@")) {
            assert!(l.contains(pin), "{name}: {l}");
        }
    }
    // Both workspaces have their shared key on both sides.
    for key in ["shared-key: firmware", "shared-key: rust"] {
        assert!(action.contains(key), "{key}");
        assert!(ci.contains(key), "{key}");
    }
}

#[test]
fn the_publish_job_lists_the_four_assets_and_never_replaces() {
    let text = read(WORKFLOW);
    let body = job(&text, "publish").join("\n");
    for asset in [
        "solite-$version.sup",
        "solite-$version-flash.bin",
        "SHA256SUMS",
        "manifest.json",
    ] {
        assert!(body.contains(asset), "{asset}");
    }
    assert!(body.contains("gh release create \"$GITHUB_REF_NAME\""));
    assert!(body.contains("--verify-tag"));
    assert!(body.contains("--notes-file notes.md"));
    assert!(body.contains("GH_TOKEN: ${{ github.token }}"));
    // Neither a draft nor a pre-release, never an edit of an existing release.
    assert!(!body.contains("--draft") && !body.contains("--prerelease"));
    assert!(!body.contains("--clobber") && !body.contains("gh release edit"));
    assert!(!body.contains("secrets."));
}

#[test]
fn no_cache_is_saved_and_third_party_actions_are_pinned() {
    let workflow = read(WORKFLOW);
    let action = read(ACTION);
    for (name, text) in [("release.yml", &workflow), ("action.yml", &action)] {
        let code = code_lines(text).join("\n");
        assert!(
            !code.contains("actions/cache@"),
            "{name}: a cache that saves"
        );
        assert!(!code.contains("actions/cache/save"), "{name}");
        for l in code.lines().filter(|l| l.contains("uses:")) {
            let spec = l.split("uses:").nth(1).unwrap().trim();
            if spec.starts_with("./") {
                continue;
            }
            let at = spec.split('@').nth(1).unwrap_or("");
            let sha = at.split_whitespace().next().unwrap_or("");
            assert!(
                sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()),
                "{name}: {spec} is not pinned by a commit SHA"
            );
            assert!(spec.contains("# v"), "{name}: {spec} lacks its tag comment");
        }
    }
    let rust_caches = action.matches("Swatinem/rust-cache@").count();
    assert_eq!(action.matches("save-if: \"false\"").count(), rust_caches);
    assert!(action.contains("actions/cache/restore@"));
    assert!(action.contains("GITHUB_TOKEN: ${{ github.token }}"));
    assert!(!code_lines(&action).join("\n").contains("secrets."));
    // The rust-cache of the sign job is restore-only too.
    let sign = job(&workflow, "sign").join("\n");
    assert_eq!(
        sign.matches("Swatinem/rust-cache@").count(),
        sign.matches("save-if: \"false\"").count()
    );
}

#[test]
fn the_build_jobs_use_the_composite_action_and_the_release_script() {
    let text = read(WORKFLOW);
    for name in ["firmware", "dry-run"] {
        let body = job(&text, name).join("\n");
        assert!(
            body.contains("uses: ./.github/actions/firmware-toolchain"),
            "{name}"
        );
        assert!(body.contains("sh scripts/release.sh"), "{name}");
    }
    let dry = job(&text, "dry-run").join("\n");
    assert!(dry.contains("cargo build -p solite-host --release"));
    assert!(
        job(&text, "publish")
            .iter()
            .all(|l| !l.contains("release.sh"))
    );
}

#[test]
fn the_firmware_and_sign_jobs_refuse_a_tag_without_the_recipe_keys_public_file_and_the_dry_run_makes_its_own()
 {
    // Spec 042 R1.5: the image carries the recipe key's public half; no release without it.
    let text = read(WORKFLOW);
    for name in ["firmware", "sign"] {
        let body = job(&text, name).join("\n");
        let refusal = body.find("release/recipe-key.pub").unwrap();
        assert!(
            body.contains("::error::release/recipe-key.pub is absent"),
            "{name}"
        );
        assert!(
            refusal < body.find("cargo build").unwrap_or(usize::MAX),
            "{name}"
        );
    }
    let dry = job(&text, "dry-run").join("\n");
    assert!(dry.contains("--update-keygen \"$RUNNER_TEMP/dry/recipe-key\""));
    assert!(dry.contains("--recipe-key-file \"$RUNNER_TEMP/dry/recipe-key.pub\""));
    // The committed file is never read by the dry run, and the private half is never a secret here.
    assert!(!dry.contains("release/recipe-key.pub"));
    assert!(!text.contains("SOLITE_RECIPE_KEY"));
}

/// Spec 081 R6: the test hooks of the thread watch (`watch-hooks`) are in no release build: not in
/// the release script, not in the workflow or its toolchain action, and in no `default` feature.
#[test]
fn the_watch_hooks_feature_is_in_no_release_build() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/release.sh");
    for path in [WORKFLOW, ACTION, script] {
        assert!(
            !read(path).contains("watch-hooks"),
            "{path} names the feature watch-hooks: it never belongs to a release build"
        );
    }
    for manifest in ["crates/core", "crates/host", "firmware"] {
        let path = format!("{}/../../{manifest}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
        let text = read(&path);
        assert!(
            !text
                .lines()
                .any(|l| l.trim_start().starts_with("default") && l.contains("watch-hooks")),
            "{path}: watch-hooks is in a default feature"
        );
    }
}

const VERDICT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scripts/release-verdict.sh"
);

/// A release is signed from a commit whose checks passed: both tag jobs ask `release-verdict.sh`
/// before they build anything, and the sign job asks it again (a run can turn red during the
/// build, and a re-run of the sign job alone must not skip it).
#[test]
fn the_firmware_and_sign_jobs_refuse_a_commit_without_a_green_ci_run() {
    let text = read(WORKFLOW);
    for (name, build) in [("firmware", "firmware-toolchain"), ("sign", "rustup")] {
        let lines = job(&text, name);
        assert!(lines.iter().any(|l| l.trim() == "actions: read"), "{name}");
        let body = lines.join("\n");
        let step = body
            .find("run: sh scripts/release-verdict.sh \"$GITHUB_SHA\"")
            .unwrap_or_else(|| panic!("{name} does not ask for the CI's verdict"));
        assert!(
            body[..step].contains("GH_TOKEN: ${{ github.token }}"),
            "{name}"
        );
        assert!(step < body.find(build).unwrap(), "{name}");
        // Nothing that would let the job go on after a refusal.
        assert!(!body.contains("continue-on-error"), "{name}");
    }
}

/// Runs `release-verdict.sh` with a fake `gh` that answers this JSON (or fails), and gives whether
/// it accepted the commit, its messages and what it asked `gh`.
fn verdict(label: &str, gh: &str) -> (bool, String, String) {
    let dir = std::env::temp_dir().join(format!("solite-verdict-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("folder");
    let fake = dir.join("gh");
    fs::write(
        &fake,
        format!("#!/bin/sh\necho \"$@\" >\"$(dirname \"$0\")/asked\"\n{gh}\n"),
    )
    .expect("write");
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).expect("executable");
    let path = format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("sh")
        .args([VERDICT, "abc123"])
        .env("PATH", path)
        .output()
        .expect("sh runs");
    let asked = fs::read_to_string(dir.join("asked")).unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), said, asked)
}

/// What `gh run list --json event,status,conclusion` prints: the newest run first.
fn runs(list: &[(&str, &str, &str)]) -> String {
    let items: Vec<String> = list
        .iter()
        .map(|(event, status, conclusion)| {
            format!(r#"{{"event":"{event}","status":"{status}","conclusion":"{conclusion}"}}"#)
        })
        .collect();
    format!("cat <<'JSON'\n[{}]\nJSON", items.join(","))
}

#[test]
fn a_green_run_on_the_commit_is_accepted() {
    for (n, event) in ["push", "schedule", "workflow_dispatch"].iter().enumerate() {
        let (ok, said, asked) = verdict(
            &format!("green{n}"),
            &runs(&[(event, "completed", "success")]),
        );
        assert!(ok, "{event}: {said}");
        assert!(asked.contains("run list"), "{asked}");
        assert!(asked.contains("--workflow ci.yml"), "{asked}");
        assert!(asked.contains("--commit abc123"), "{asked}");
    }
}

#[test]
fn a_commit_without_a_green_run_is_refused() {
    let cases: [(&str, String); 6] = [
        ("none", runs(&[])),
        ("red", runs(&[("push", "completed", "failure")])),
        ("running", runs(&[("push", "in_progress", "")])),
        ("cancelled", runs(&[("push", "completed", "cancelled")])),
        // A pull request's run is scaled to its files: not a verdict of the commit.
        ("pr", runs(&[("pull_request", "completed", "success")])),
        // The night found it red after its push had passed.
        (
            "later",
            runs(&[
                ("schedule", "completed", "failure"),
                ("push", "completed", "success"),
            ]),
        ),
    ];
    for (label, gh) in cases {
        let (ok, said, _) = verdict(label, &gh);
        assert!(!ok, "{label}: {said}");
        assert!(said.contains("::error::"), "{label}: {said}");
    }
}

#[test]
fn an_answer_that_cannot_be_read_is_a_refusal() {
    for (label, gh) in [("fails", "exit 1"), ("garbage", "echo not-json")] {
        let (ok, said, _) = verdict(label, gh);
        assert!(!ok, "{label}: {said}");
        assert!(said.contains("::error::"), "{label}: {said}");
    }
}
