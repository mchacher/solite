// The measuring code of spec 057 (what one script engine costs), shared by two callers with
// `include!`: `crates/core/tests/engine_layouts.rs` (the Mac) and `firmware/src/script_phase.rs`
// (the QEMU image, through the firmware's PSRAM allocator). It uses rquickjs directly, with the
// engine's own context intrinsics; the caller sets the runtime's stack limit (the engine's is
// 16 KB) and gives the way to read the bytes the whole process holds (spec 088, R7). The context
// is made as the loader makes it: the intrinsics (`Date, Eval, Json, MapSet, Promise`), then the
// core's own registration and the shim (`study_install`), not a stand-in. Nothing of it is in the
// engine.

use rquickjs::context::intrinsic::{Date, Eval, Json, MapSet, Promise};
use rquickjs::{Context, Runtime};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A runtime the caller made, with the allocator's own count of the bytes it holds when it keeps one.
pub struct Made {
    pub runtime: Runtime,
    pub held: Option<Arc<AtomicUsize>>,
}

/// One reading of QuickJS's accounting (after a collection).
#[derive(Debug, Clone, Default)]
pub struct Fig {
    /// The allocator's bytes when it counts them (the box's), else QuickJS's `malloc_size`.
    pub bytes: usize,
    pub malloc_size: i64,
    pub used: i64,
    pub objs: i64,
    pub atoms: i64,
    pub funcs: i64,
    pub code: i64,
}

impl Fig {
    pub fn add(&mut self, other: &Fig) {
        self.bytes += other.bytes;
        self.malloc_size += other.malloc_size;
        self.used += other.used;
        self.objs += other.objs;
        self.atoms += other.atoms;
        self.funcs += other.funcs;
        self.code += other.code;
    }

    pub fn text(&self) -> String {
        format!(
            "{} (malloc {} used {} objs {} atoms {} funcs {} code {})",
            self.bytes, self.malloc_size, self.used, self.objs, self.atoms, self.funcs, self.code
        )
    }
}

pub type Emit<'a> = &'a mut dyn FnMut(&str, &Fig);

fn read(rt: &Runtime, held: &Option<Arc<AtomicUsize>>) -> Fig {
    rt.run_gc();
    let u = rt.memory_usage();
    Fig {
        bytes: match held {
            Some(h) => h.load(Ordering::Relaxed),
            None => usize::try_from(u.malloc_size).unwrap_or(0),
        },
        malloc_size: u.malloc_size,
        used: u.memory_used_size,
        objs: u.obj_count,
        atoms: u.atom_count,
        funcs: u.js_func_count,
        code: u.js_func_code_size,
    }
}

fn context(rt: &Runtime) -> Result<Context, String> {
    Context::custom::<(Date, Eval, Json, MapSet, Promise)>(rt)
        .map_err(|e| format!("no context: {e}"))
}

fn fail(ctx: &rquickjs::Ctx<'_>, e: rquickjs::Error) -> String {
    let thrown = ctx.catch();
    thrown
        .as_exception()
        .and_then(|x| x.message())
        .unwrap_or_else(|| format!("{e}"))
}

fn run(ctx: &Context, code: String) -> Result<(), String> {
    ctx.with(|c| c.eval::<(), _>(code.into_bytes()).map_err(|e| fail(&c, e)))
}

fn text(ctx: &Context, code: String) -> Result<String, String> {
    ctx.with(|c| {
        c.eval::<String, _>(code.into_bytes())
            .map_err(|e| fail(&c, e))
    })
}

fn new_runtime(make: &dyn Fn() -> Result<Made, String>) -> Result<Made, String> {
    make()
}

/// A context with the core's registration and the shim, as the loader leaves it before the script.
fn with_shim(rt: &Runtime) -> Result<Context, String> {
    let ctx = context(rt)?;
    solite_core::recipes::script::study_install(&ctx)?;
    Ok(ctx)
}

/// R1: the parts of the fixed cost, each after the one before it.
pub fn parts(
    make: &dyn Fn() -> Result<Made, String>,
    first: &str,
    emit: Emit,
) -> Result<(), String> {
    let made = new_runtime(make)?;
    emit("runtime (empty)", &read(&made.runtime, &made.held));
    let ctx = context(&made.runtime)?;
    emit("context (intrinsics)", &read(&made.runtime, &made.held));
    solite_core::recipes::script::study_install(&ctx)?;
    emit(
        "shim evaluated (registration included)",
        &read(&made.runtime, &made.held),
    );
    run(
        &ctx,
        "recipe({ id: 'empty', api: 1, version: '1.0.0', name: 'Empty', description: 'Empty', slots: {}, start: function () {} });"
            .to_string(),
    )?;
    text(&ctx, "__solite_shim.def()".to_string())?;
    emit("empty script recipe()", &read(&made.runtime, &made.held));
    drop(ctx);
    let made = new_runtime(make)?;
    let ctx = with_shim(&made.runtime)?;
    run(&ctx, first.to_string())?;
    text(&ctx, "__solite_shim.def()".to_string())?;
    emit("motion-light loaded", &read(&made.runtime, &made.held));
    Ok(())
}

/// What the shim costs in a context (R7): the bytes QuickJS holds for it, and the Rust-side bytes
/// the registration allocates (the book's natives, the boxes of the native functions).
#[derive(Debug, Clone, Copy, Default)]
pub struct ShimCost {
    pub quickjs: i64,
    pub rust: i64,
}

impl ShimCost {
    pub fn total(&self) -> i64 {
        self.quickjs + self.rust
    }

    pub fn text(&self) -> String {
        format!(
            "{} B (QuickJS {} B, Rust-side {} B)",
            self.total(),
            self.quickjs,
            self.rust
        )
    }
}

/// One context made from the bare intrinsics to the shim, between two readings. `rust_side` gives
/// the bytes the process holds now outside what the runtime counts: the Mac's counting allocator
/// (QuickJS allocates through libc there, so it only sees Rust's blocks), and on the box the heap's
/// total less its free bytes less what the runtime's own allocator counted.
fn install_cost(made: &Made, rust_side: &dyn Fn(&Made) -> i64) -> Result<(Context, ShimCost), String> {
    let ctx = context(&made.runtime)?;
    let before = (read(&made.runtime, &made.held).bytes as i64, rust_side(made));
    solite_core::recipes::script::study_install(&ctx)?;
    let after = (read(&made.runtime, &made.held).bytes as i64, rust_side(made));
    let quickjs = after.0 - before.0;
    Ok((
        ctx,
        ShimCost {
            quickjs,
            rust: (after.1 - before.1).max(0),
        },
    ))
}

/// R7: the shim's cost in the first context of a runtime (the atoms it adds are shared by the
/// runtime) and in a context after the first, the Rust-side bytes included. The next one is read
/// three times, in contexts made and dropped, and the smallest Rust-side bytes are kept (another
/// thread allocating during a reading only adds to it).
pub fn shim_cost(
    make: &dyn Fn() -> Result<Made, String>,
    rust_side: &dyn Fn(&Made) -> i64,
) -> Result<(ShimCost, ShimCost), String> {
    let made = new_runtime(make)?;
    let (first_ctx, first) = install_cost(&made, rust_side)?;
    let mut next = ShimCost {
        quickjs: 0,
        rust: i64::MAX,
    };
    for _ in 0..3 {
        let (ctx, cost) = install_cost(&made, rust_side)?;
        next.quickjs = cost.quickjs;
        next.rust = next.rust.min(cost.rust);
        drop(ctx);
        // The next reading starts from a collected runtime.
        read(&made.runtime, &made.held);
    }
    drop(first_ctx);
    Ok((first, next))
}

/// R2, layout 1: one runtime and one context for each recipe (the engine before spec 058). The
/// emitted figure after each recipe is the sum of the runtimes made so far.
pub fn layout_runtimes(
    make: &dyn Fn() -> Result<Made, String>,
    sources: &[(&str, &str)],
    emit: Emit,
) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    let mut kept = Vec::new();
    for (name, source) in sources {
        let made = new_runtime(make)?;
        let ctx = with_shim(&made.runtime)?;
        let step = (|| -> Result<(), String> {
            run(&ctx, (*source).to_string())?;
            text(&ctx, "__solite_shim.def()".to_string()).map(|_| ())
        })();
        if let Err(e) = step {
            notes.push(format!("{name}: {e}"));
        }
        kept.push((made, ctx));
        let mut sum = Fig::default();
        for (made, _) in &kept {
            sum.add(&read(&made.runtime, &made.held));
        }
        emit(&format!("one runtime each, after {name}"), &sum);
    }
    Ok(notes)
}

/// R2, layout 2: one runtime, one context for each recipe (the engine, spec 058).
pub fn layout_contexts(
    make: &dyn Fn() -> Result<Made, String>,
    sources: &[(&str, &str)],
    emit: Emit,
) -> Result<Vec<String>, String> {
    let made = new_runtime(make)?;
    let mut notes = Vec::new();
    let mut kept = Vec::new();
    for (name, source) in sources {
        let ctx = with_shim(&made.runtime)?;
        let step = (|| -> Result<(), String> {
            run(&ctx, (*source).to_string())?;
            text(&ctx, "__solite_shim.def()".to_string()).map(|_| ())
        })();
        if let Err(e) = step {
            notes.push(format!("{name}: {e}"));
        }
        kept.push(ctx);
        emit(
            &format!("one runtime, a context each, after {name}"),
            &read(&made.runtime, &made.held),
        );
    }
    Ok(notes)
}
