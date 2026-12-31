//! `scripts/lib/rust-tests.sh` with a fake `cargo` on the PATH: what it asks cargo to build. The
//! core's test files that need the feature `script-recipes` (`required-features`) are skipped in
//! silence without it, so a development run of the core's changed tests must name it.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scripts/lib/rust-tests.sh"
);

/// The arguments the script gives to the first `cargo` it runs, with these options. The fake
/// builds nothing, so the script then stops by itself ("cargo built no test binary").
fn build_command(label: &str, args: &[&str]) -> Vec<String> {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("solite-rust-tests-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("folder");
    let fake = dir.join("cargo");
    fs::write(
        &fake,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" >>\"$(dirname \"$0\")/args\"\n",
    )
    .expect("write");
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).expect("executable");
    let path = format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("sh")
        .arg(SCRIPT)
        .args(args)
        .env("PATH", path)
        .output()
        .expect("sh runs");
    let asked = fs::read_to_string(dir.join("args")).unwrap_or_else(|e| {
        panic!(
            "cargo was not run ({e}): {}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    let _ = fs::remove_dir_all(&dir);
    asked.lines().map(str::to_string).collect()
}

fn names_the_feature(args: &[String]) -> bool {
    args.windows(2)
        .any(|w| w[0] == "--features" && w[1] == "solite-core/script-recipes")
}

#[test]
fn the_cores_tests_are_built_with_the_script_recipes() {
    let args = build_command("core", &["--packages", "solite-core "]);
    assert!(names_the_feature(&args), "{args:?}");
}

#[test]
fn the_core_beside_another_package_keeps_the_feature() {
    let args = build_command("two", &["--packages", "solite-sim solite-core"]);
    assert!(names_the_feature(&args), "{args:?}");
}

#[test]
fn a_package_without_the_core_names_no_feature_of_it() {
    // Cargo refuses a feature of a package that is not selected.
    let args = build_command("host", &["--packages", "solite-host"]);
    assert!(!args.iter().any(|a| a == "--features"), "{args:?}");
}
