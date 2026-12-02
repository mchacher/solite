#![allow(non_upper_case_globals)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
#![allow(clippy::unreadable_literal)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::upper_case_acronyms)]
#![allow(clippy::uninlined_format_args)]
#![no_std]

use ::core::ptr;

/// Common error message for converting between C `size_t` and Rust `usize`;
pub const SIZE_T_ERROR: &str =
    "conversion between C type 'size_t' and Rust type 'usize' overflowed.";

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));

#[cfg(not(feature = "bindgen"))]
include!(concat!("bindings/", bindings_env!("TARGET"), ".rs"));

#[cfg(target_pointer_width = "64")]
include!("inlines/ptr_64.rs");

#[cfg(target_pointer_width = "32")]
include!("inlines/ptr_32_nan_boxing.rs");

include!("inlines/common.rs");

// Solite patch (spec 098): two C functions of the vendored `quickjs.c`, behind safe wrappers so
// that the core, which forbids `unsafe`, can call them.
extern "C" {
    fn JS_SoliteMallocSize(ctx: *mut JSContext) -> usize;
    fn JS_SoliteHeaderSelfTest() -> bool;
}

/// The bytes QuickJS's own accounting holds for the runtime of `ctx`, without walking the heap
/// (`Runtime::memory_usage` does, and takes the runtime's lock, which a running call holds).
/// `ctx` is a live context's pointer (`rquickjs::Ctx::as_raw`).
///
/// Safe in its signature only because the core forbids `unsafe` (D11) and has to call it: a
/// documented exception (D123). Its contract is that of an `unsafe fn`: `ctx` points to a live
/// context, and its callers (`Slot::book_fits`, and the test `quickjs_header.rs`) pass `Ctx::as_raw()` of the context its call
/// runs in. The crate is vendored for Solite and is not an API anyone else uses.
pub fn solite_malloc_size(ctx: ptr::NonNull<JSContext>) -> usize {
    // SAFETY: the caller holds a live context (the wrapper's contract); the function only reads
    // the runtime's counter.
    unsafe { JS_SoliteMallocSize(ctx.as_ptr()) }
}

/// Runs the patch's self-test of the block header (the owner bytes the box's allocator keeps in
/// the first three bytes of QuickJS's `JSMallocBlockHeader` leave `gc_obj_type`, `mark` and
/// `ref_count` alone, a `realloc` included): true when everything holds.
pub fn solite_header_self_test() -> bool {
    // SAFETY: the function makes and frees a runtime of its own with the default allocator.
    unsafe { JS_SoliteHeaderSelfTest() }
}
