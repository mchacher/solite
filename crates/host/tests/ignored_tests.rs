//! `#[ignore]` means "slow" (D34): the full verdict runs every ignored test (`--include-ignored`),
//! so a test ignored for another reason (it calls the network, it writes a file for a person) would
//! run there all the same, and turn it red for a reason that says nothing of the change.

use std::fs;
use std::path::{Path, PathBuf};

/// The ignored tests that are not slow ones, each safe to run in the full verdict: (file, reason).
const NAMED: &[(&str, &str)] = &[
    // A demo's history for a person to look at: without its variables it writes into a temporary
    // folder of its own, and checks what it wrote.
    (
        "crates/host/tests/history_demo.rs",
        "writes a demo file: run by hand, see the top of the file",
    ),
];

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                rust_files(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn every_ignored_test_is_a_slow_one_or_is_named() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for folder in ["crates", "firmware/src"] {
        rust_files(&root.join(folder), &mut files);
    }
    let mut slow = 0;
    let mut refused = Vec::new();
    for file in files {
        let name = file.strip_prefix(&root).unwrap().display().to_string();
        for (n, line) in fs::read_to_string(&file).expect("read").lines().enumerate() {
            let line = line.trim();
            let attribute = line.starts_with("#[ignore")
                || (line.starts_with("#[cfg_attr") && line.contains("ignore"));
            if !attribute {
                continue;
            }
            if line.starts_with("#[ignore = \"slow:") {
                slow += 1;
            } else if !NAMED
                .iter()
                .any(|(f, why)| *f == name && line == format!("#[ignore = \"{why}\"]"))
            {
                refused.push(format!("{name}:{}: {line}", n + 1));
            }
        }
    }
    assert!(
        refused.is_empty(),
        "ignored for another reason than being slow (\"slow: ...\", or named here):\n{}",
        refused.join("\n")
    );
    assert!(slow > 5, "the sources were not read: {slow} slow tests");
}
