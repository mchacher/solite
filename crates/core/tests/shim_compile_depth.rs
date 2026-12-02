//! The shim's compile depth (spec 098, R5, the 2026-11-29 inbox line): how little of the stack
//! QuickJS needs to compile the thin layer and load an empty recipe. The test loads it under
//! decreasing stack limits, in steps of 256 bytes, and prints the smallest limit at which it
//! loads: `shim compile depth: <n> B of <RUNTIME_STACK_BYTES> B`. It fails when that is above
//! three quarters of the platform's `RUNTIME_STACK_BYTES`: a trim of the shim that made the compile
//! deeper (a nested construct) would otherwise show up first as a recipe that no longer loads
//! on a box whose stack is smaller than the Mac's.

use rquickjs::context::intrinsic::{Date, Eval, Json, MapSet, Promise};
use rquickjs::{Context, Runtime};
use solite_core::recipes::script::{RUNTIME_STACK_BYTES, study_install};

const STEP: usize = 256;

/// Whether the shim and an empty recipe load in a runtime held to `limit` bytes of stack.
fn loads_under(limit: usize) -> bool {
    let Ok(runtime) = Runtime::new() else {
        return false;
    };
    runtime.set_max_stack_size(limit);
    let Ok(ctx) = Context::custom::<(Date, Eval, Json, MapSet, Promise)>(&runtime) else {
        return false;
    };
    if study_install(&ctx).is_err() {
        return false;
    }
    ctx.with(|ctx| {
        ctx.eval::<(), _>(
            "recipe({ id: 'empty', api: 1, version: '1.0.0', name: 'Empty', description: 'Empty', slots: {}, start: function () {} });",
        )
        .is_ok()
            && ctx.eval::<String, _>("__solite_shim.def()").is_ok()
    })
}

#[test]
fn the_shim_compiles_within_three_quarters_of_the_stack() {
    assert!(
        loads_under(RUNTIME_STACK_BYTES),
        "the shim does not load under the full stack of {RUNTIME_STACK_BYTES} B"
    );
    let mut limit = RUNTIME_STACK_BYTES;
    while limit > STEP && loads_under(limit - STEP) {
        limit -= STEP;
    }
    println!("shim compile depth: {limit} B of {RUNTIME_STACK_BYTES} B");
    assert!(
        limit <= RUNTIME_STACK_BYTES / 4 * 3,
        "the shim needs {limit} B of the {RUNTIME_STACK_BYTES} B stack to compile, over three quarters"
    );
}
