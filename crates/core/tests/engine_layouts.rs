//! What one script engine costs (spec 057, spec 088): QuickJS's own count after each part of the
//! fixed cost, two layouts of four recipes, and the shim's cost in a first context and in a next
//! one, the Rust-side bytes included. The figures are printed (`-- --nocapture`); the assertions
//! are that the loads succeed. The measuring code is shared with the QEMU image
//! (`fixtures/engine_study.rs`); its context is the core's real registration and the shim.

use std::sync::Mutex;

use peak_alloc::PeakAlloc;
use rquickjs::Runtime;

mod study {
    include!("fixtures/engine_study.rs");
}
use study::{Fig, Made};

#[global_allocator]
static ALLOC: PeakAlloc = PeakAlloc;

/// The figures are read from the whole process's allocator: one test at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const RECIPES: [(&str, &str); 4] = [
    (
        "motion-light",
        include_str!("../../../recipes/scripts/motion-light.js"),
    ),
    (
        "state-watch",
        include_str!("../../../recipes/scripts/state-watch.js"),
    ),
    (
        "state-trigger-light",
        include_str!("../../../recipes/scripts/state-trigger-light.js"),
    ),
    (
        "schedule-on-off",
        include_str!("../../../recipes/scripts/schedule-on-off.js"),
    ),
];

/// The stack limit of the engine's runtimes (`SCRIPT_STACK_BYTES`), doubled: the Mac's frames are
/// those of 64 bits.
fn make() -> Result<Made, String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    runtime.set_max_stack_size(2 * 16 * 1024);
    Ok(Made {
        runtime,
        held: None,
    })
}

fn print(name: &str, fig: &Fig) {
    println!("engine study: {name} {}", fig.text());
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[test]
fn the_parts_of_the_fixed_cost() {
    let _one = lock();
    study::parts(&make, RECIPES[0].1, &mut |n, f| print(n, f)).expect("the parts measure");
}

#[test]
fn two_layouts_of_four_recipes() {
    let _one = lock();
    let notes =
        study::layout_runtimes(&make, &RECIPES, &mut |n, f| print(n, f)).expect("one runtime each");
    println!("engine study: one runtime each, notes {notes:?}");
    assert!(notes.is_empty(), "{notes:?}");
    let notes =
        study::layout_contexts(&make, &RECIPES, &mut |n, f| print(n, f)).expect("a context each");
    println!("engine study: a context each, notes {notes:?}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn the_shim_in_a_first_context_and_in_a_next_one() {
    let _one = lock();
    let (first, next) =
        study::shim_cost(&make, &|_| ALLOC.current_usage() as i64).expect("the shim measures");
    println!("engine study: shim first context {}", first.text());
    println!("engine study: shim next context {}", next.text());
    assert!(first.quickjs > 0 && next.quickjs > 0);
    assert!(next.quickjs <= first.quickjs, "{first:?} {next:?}");
}
