//! The firmware's main task has an 8 KB stack (`CONFIG_ESP_MAIN_TASK_STACK_SIZE=8000`); a `Home`
//! built on it overflows it (the safe mode's crash loop of 2026-11-30, found by spec 081's box
//! run). The firmware has no tests of its own and the overflow is the ESP32's, so this plain text
//! check pins the rule where it was broken: the safe mode builds its home on a job thread with an
//! internal stack, never on the main task.

use std::fs;

const MAIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../firmware/src/main.rs");

/// The text of `fn <name>` up to the next line that closes a top-level item.
fn function(text: &str, name: &str) -> String {
    let start = text
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("fn {name} not found in {MAIN}"));
    let rest = &text[start..];
    let end = rest.find("\n}\n").map_or(rest.len(), |end| end + 3);
    rest[..end].to_string()
}

#[test]
fn the_safe_mode_builds_its_home_on_a_job_thread_not_on_the_main_task() {
    let text = fs::read_to_string(MAIN).unwrap_or_else(|e| panic!("{MAIN}: {e}"));
    let safe = function(&text, "safe_home");
    assert!(
        safe.contains("job_thread::run("),
        "safe_home must build the home inside job_thread::run, off the main task's 8 KB stack"
    );
    // Every build of the home sits inside the job thread's closure: after `job_thread::run(` and
    // before the match on its result.
    let opened = safe.find("job_thread::run(").unwrap_or(usize::MAX);
    let closed = safe
        .find("match built")
        .expect("safe_home matches the job thread's result");
    for build in ["load_home(", "Home::new("] {
        for (at, _) in safe.match_indices(build) {
            assert!(
                opened < at && at < closed,
                "{build} must run inside the job thread, not on the main task"
            );
        }
    }
    assert!(
        safe.contains("StackPlace::Internal"),
        "the safe home's thread reads the flash: its stack must be in internal RAM (D59)"
    );
}
