//! The patch of the vendored QuickJS that lets the box's allocator keep each block's owner in the
//! first three bytes of QuickJS's own `JSMallocBlockHeader` (spec 098, R4): the C self-test
//! writes the three bytes of a block taken through a runtime, and reads `gc_obj_type`, `mark` and
//! `ref_count` back unchanged, a `realloc` included. It runs here, on the Mac and the CI's Linux,
//! over the patched source; QEMU's engine study runs the same test on the Xtensa build.

#[test]
fn the_owner_bytes_of_a_block_header_leave_the_gc_fields_alone() {
    assert!(
        rquickjs::qjs::solite_header_self_test(),
        "the first three bytes of QuickJS's block header are not free of its own fields"
    );
}

#[test]
fn quickjs_own_count_is_read_without_walking_the_heap() {
    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let before = runtime.memory_usage().malloc_size;
    let seen = context.with(|ctx| rquickjs::qjs::solite_malloc_size(ctx.as_raw()));
    assert_eq!(seen as i64, before, "the live count is the runtime's own");
    let grown = context.with(|ctx| {
        ctx.eval::<(), _>("globalThis.keep = new Array(1000).fill('x'.repeat(100));")
            .unwrap();
        rquickjs::qjs::solite_malloc_size(ctx.as_raw())
    });
    assert!(grown > seen + 1000, "{grown} after {seen}");
}
