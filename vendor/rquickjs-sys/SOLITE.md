# Vendored rquickjs-sys 0.14.0 (Solite, spec 041)

`rquickjs-sys` 0.14.0 as published on crates.io (MIT, QuickJS-ng 0.16.2: `quickjs/LICENSE`), with
six changes:

- `quickjs/quickjs.c`: `JS_ARENA_LARGE_BLOCKS_ONLY` is no longer an unconditional `#define` (the
  small-object arena costs about 85 KB per runtime); an `#ifdef` lets the build set it.
- `build.rs`: defines `JS_ARENA_LARGE_BLOCKS_ONLY=1` (no environment variable needed).
- `quickjs/quickjs.c`: `JS_NO_FUNCTION_SOURCE` (defined by `build.rs`) makes the compiler keep no
  copy of a function's source text at its three sites (function, arrow/method body, class
  constructor). Each function otherwise holds its own source, nested functions included: about
  15 KB for the script shim alone in every runtime. `Function.prototype.toString` then answers
  `function name() { [native code] }`; nothing else reads the text.
- `quickjs/quickjs.c`: `JS_NO_PC2LINE` (defined by `build.rs`, spec 088) makes `compute_pc2line_info`
  build no line table, and `find_line_num` answers -1 (no line) for a function without one (patched:
  it answered the function's first line). An
  error's `stack` has no line numbers; the engine reads an error's `message` only.
- `quickjs/quickjs.c`: the owner of each block lives in QuickJS's own block header (spec 098).
  Every block QuickJS asks of the backing allocator begins with its 8-byte `JSMallocBlockHeader`;
  with `JS_ARENA_LARGE_BLOCKS_ONLY` its first three bytes (`u.block_idx`, `block_size_idx`) were
  only "large block" markers, which nothing reads when the arena is off. The patch stops writing
  and reading them (a block is told from the zero-size block by address), puts the arena branches
  of `js_arena_free`, `js_arena_usable_size` and `js_arena_realloc` under `#if
  !JS_ARENA_LARGE_BLOCKS_ONLY`, gives the `JSRuntime` block a `JSMallocBlockHeader` too
  (`JS_NewRuntime2`, `JS_FreeRuntime`), and pins the layout with `_Static_assert`s. The box's
  allocator (`firmware/src/script_alloc.rs`) writes the owner's number there. `JS_SoliteHeaderSelfTest`
  checks that the three bytes written leave `gc_obj_type`, `mark` and `ref_count` alone (byte 3 is a
  bitfield, which `offsetof` cannot pin), a `realloc` included; `src/lib.rs` has it as the safe
  `solite_header_self_test()`, run by `crates/core/tests/quickjs_header.rs` and by QEMU's study.
- `quickjs/quickjs.c`, `src/lib.rs`: `JS_SoliteMallocSize(ctx)`, QuickJS's own count of the
  runtime's bytes without walking the heap, as the safe `solite_malloc_size(ctx)`: the Mac's live
  term of the books' room check reads it inside a call, where `Runtime::memory_usage` would take
  the lock the call holds (spec 098).
- `build.rs`: `cargo:rerun-if-changed` for `quickjs/` and `build.rs`, so that a change of the
  patched C sources rebuilds them (the build script printed other `rerun-if-env-changed` lines,
  which turn cargo's default of watching the package's files off).

Dropped, not needed to build: `quickjs/` tests, docs, examples, generators and the command-line
programs; `vendor/wasi-libc`, `wasm-shim`; the bundled bindings for `wasm32-*` and Windows targets.
The root `Cargo.toml` and `firmware/Cargo.toml` patch crates.io's crate with this one.
