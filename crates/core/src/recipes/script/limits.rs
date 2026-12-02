//! The bounds of a script runtime (spec 041, R3.3) and the way they are held: QuickJS's own memory
//! limit, an interrupt handler reading the engine's monotonic clock, a stack limit, and a rule for
//! the garbage collector. The runtimes themselves come from the `ScriptRuntimes` adapter: the host
//! uses the system's allocator (`SystemRuntimes`), the firmware its PSRAM allocator.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rquickjs::Runtime;

use super::shared::Owners;
use crate::recipes::ScriptClock;

/// Source text of one script recipe, at most. Only a script given by `--recipe-script` (the Mac's)
/// keeps its source, for its context to be made again; an installed script's file is read again
/// when needed (spec 058), so the box holds a source only while it loads.
pub const MAX_SCRIPT_BYTES: usize = 32 * 1024;
pub use crate::recipes::{SCRIPT_ADMISSION_ROOM, SHARED_MEMORY_LIMIT};
/// What one recipe may hold in the runtime, its share (spec 053: a script of 32 KB with 4
/// instances holds 180,668 bytes in QEMU, and its load ran out of memory at 208 KB: the share is
/// 224 KB, D85). It holds `MAX_INSTANCES_PER_SCRIPT` instances (measured in QEMU: about 8-10 KB
/// each).
pub const SCRIPT_MEMORY_LIMIT: usize = 224 * 1024;
/// The same share on the Mac (`SystemRuntimes`), twice the box's, 448 KB: QuickJS's objects hold
/// 8-byte pointers there and `malloc_size` rounds each block up, so the same recipe counts about
/// 1.6 times the 32-bit figure (measured: `motion-light` with 8 instances holds about
/// 206 KB on the Mac, over 2 times under this limit).
pub const SYSTEM_MEMORY_LIMIT: usize = 2 * SCRIPT_MEMORY_LIMIT;
/// The runtime's limit on the Mac, twice the box's like the share.
pub const SYSTEM_SHARED_LIMIT: usize = 2 * SHARED_MEMORY_LIMIT;
/// One call into a script takes at most this long (the interrupt handler stops it). Measured on
/// the box: a call of `motion-light` takes about 24 ms on average and up to 83 ms at 160 MHz
/// (2026-11-26); 200 ms leaves room for the slowest without letting a loop hold the engine long.
pub const SCRIPT_CALL_LIMIT_MS: u64 = 200;
/// Loading a script (compile, top level, the `recipe()` call, its info) takes at most this long:
/// it is done once, and compiling is slow on the box.
pub const SCRIPT_LOAD_LIMIT_MS: u64 = 1000;
/// QuickJS's stack limit on the box: a deep recursion stops at this many bytes of stack, on
/// whichever thread the call is made.
pub const SCRIPT_STACK_BYTES: usize = 16 * 1024;
/// The limit a runtime gets: the box's 16 KB on a 32-bit build; twice that on the Mac and the CI
/// (64 bits, frames about twice as large, debug builds larger still), as the memory limits double
/// there. On 64 bits the box's figure left about 100 bytes of slack in a debug build.
pub const RUNTIME_STACK_BYTES: usize = if cfg!(target_pointer_width = "32") {
    SCRIPT_STACK_BYTES
} else {
    2 * SCRIPT_STACK_BYTES
};
/// A recipe's definition (`RecipeInfo` as JSON text) is at most this many bytes, checked at load.
/// The largest of the catalogue's eight is 8,005 bytes (`schedule-on-off`, 20 slots, two languages);
/// the engine keeps one copy of each of 8 recipes' definitions: 64 KB at most (12 KB took the worst case to 1,069,838 bytes, over its 1 MiB ceiling).
pub const MAX_INFO_BYTES: usize = 8 * 1024;
/// Timers an instance holds, at most. Worst case: 16 entries of about 100 bytes per instance.
pub const MAX_TIMERS: usize = 16;
/// Handlers an instance holds, at most (`on`, `onZone` and `onMotionReport` together): the book of
/// the instance is bounded like its timers. The catalogue's scripts use at most 5.
pub const MAX_HANDLERS: usize = 32;
/// Lines one call logs, at most; one more says `Log lines dropped`.
pub const MAX_LOG_LINES_PER_CALL: usize = 20;
/// An alias a script listens to is at most this many bytes (Sowel's aliases are a few words). The
/// book refuses a longer one; the engine checks the end of each call again.
pub const MAX_ALIAS_BYTES: usize = 64;
/// The distinct aliases an instance listens to hold at most this many bytes in all (spec 088, R8:
/// each is kept once in the instance's book, and the 33 KB the book would hold at 32 aliases of 64
/// bytes was most of it). A handler on an alias already listened to adds none.
pub const MAX_ALIAS_TOTAL_BYTES: usize = 512;
/// The most one book operation can grow `Book::heap_bytes()` by (spec 098, R7): above the largest
/// `Vec` doubling of the handlers (6 bytes each) or the timers (24 bytes each), the alias text (at
/// most `MAX_ALIAS_TOTAL_BYTES`, 512) or the state text (at most 512, `reserve_exact`). A growing
/// operation is refused before it runs when this many more bytes do not fit the recipe's share or
/// the runtime's limit, so the book's growth never passes either.
pub const MAX_BOOK_STEP: usize = 1024;
/// A log line the thin layer hands the engine is at most this many bytes (400 characters of up to
/// 4 bytes): the engine checks it again at the end of each call.
pub const MAX_END_LINE_BYTES: usize = 1600;
/// The garbage collector runs by itself inside a call once the recipe has used three quarters of
/// its room (`shared::Slot::begin`), and after a call that leaves the runtime or the recipe above
/// 85 % of its limit, or the runtime more than `GC_GROWTH_BYTES` above what the last collection
/// left (an instance that leaks is collected well before the limit; a runtime that merely holds
/// its instances is not collected after every call). A recipe that, after that, still holds nine
/// tenths of its share has failed in all but name.
pub const GC_GROWTH_BYTES: usize = 32 * 1024;
/// Above 85 % of its limit the runtime is collected after a call only when it grew this much since
/// the last collection (not after every call: a runtime that sits at 85 % would be collected each
/// time), and always above 90 %.
pub const GC_NEAR_LIMIT_GROWTH_BYTES: usize = 8 * 1024;

/// Whether the runtime is collected after a call (spec 088): the recipe or the runtime above 85 %
/// of its limit and grown by `GC_NEAR_LIMIT_GROWTH_BYTES` since the last collection, either above
/// 90 % (it would fail otherwise), or the runtime grown by `GC_GROWTH_BYTES`.
pub fn should_collect(
    share: usize,
    share_limit: usize,
    total: usize,
    limit: usize,
    after_gc: usize,
) -> bool {
    let grown = total.saturating_sub(after_gc);
    let near = share > share_limit / 100 * 85 || total > limit / 100 * 85;
    let at = share >= share_limit / 10 * 9 || total >= limit / 10 * 9;
    (near && grown >= GC_NEAR_LIMIT_GROWTH_BYTES) || at || grown > GC_GROWTH_BYTES
}

thread_local! {
    /// The address of a local of the frame that began the call on this thread (stack grows down).
    static STACK_BASE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Notes where the stack stands as a call begins.
pub fn mark_stack() {
    let here = 0u8;
    STACK_BASE.with(|b| b.set(std::ptr::from_ref(&here) as usize));
}

/// The bytes of stack used since `mark_stack` on this thread (0 when none was marked).
pub fn stack_used() -> usize {
    let here = 0u8;
    let base = STACK_BASE.with(std::cell::Cell::get);
    if base == 0 {
        0
    } else {
        base.saturating_sub(std::ptr::from_ref(&here) as usize)
    }
}

/// Whether a native call is refused as too deep: more of the script's stack used than its size
/// less the room kept for the native call's own frames (spec 088). Never true when the stack's
/// base is unknown (`used` 0).
pub fn native_too_deep(used: usize, stack: usize, room: usize) -> bool {
    used > stack.saturating_sub(room)
}

/// Set by a runtime's allocator when it refuses an allocation (one flag per runtime).
pub type RefusedFlag = Arc<AtomicBool>;
/// The bytes a runtime's allocator holds, counted as it goes (one per runtime).
pub type HeldCounter = Arc<AtomicUsize>;

/// What `ScriptRuntimes::new_runtime` makes.
pub struct NewRuntime {
    pub runtime: Runtime,
    /// The runtime's own refusal flag, when its allocator can tell; the system's cannot.
    pub refused: Option<RefusedFlag>,
    /// What the runtime's allocator holds, when it counts it: read after each call in place of
    /// QuickJS's own accounting, which walks the whole heap (slow on the box, where the heap is in
    /// PSRAM). The system's allocator does not count: `None`.
    pub held: Option<HeldCounter>,
    /// The book of the recipes' shares, when the allocator charges each block to the recipe that
    /// was running (the box's does); `None`: the core counts what each recipe gains around its
    /// calls.
    pub owners: Option<Arc<Owners>>,
}

/// Where the engine gets its runtimes. The core never touches the allocator: the host's default
/// is `SystemRuntimes`, the firmware gives a runtime over its own allocator, which also tells
/// when it refused an allocation.
pub trait ScriptRuntimes: Send + Sync {
    /// A new runtime, with no limit set (the core sets them), and its own refusal flag when its
    /// allocator holds it to the limit itself: the flag is set when the allocator refused an
    /// allocation, and a script that caught the error still fails the recipe. The core clears it
    /// before each call and each load. The system's allocator cannot tell (QuickJS's own limit
    /// reports through the error only): no flag, and the core then also fails a call that ends
    /// holding almost its whole limit.
    fn new_runtime(&self) -> Result<NewRuntime, String>;

    /// The memory limit of the runtime: what the collector's thresholds are counted against.
    fn memory_limit(&self) -> usize {
        SHARED_MEMORY_LIMIT
    }

    /// What one recipe may hold in the runtime (its share): what the 90 % rule is counted against.
    fn share_limit(&self) -> usize {
        SCRIPT_MEMORY_LIMIT.min(self.memory_limit())
    }

    /// QuickJS's own memory limit (0: none, the allocator holds the limit itself and QuickJS's
    /// accounting, which is not the allocator's, never refuses first).
    fn quickjs_limit(&self) -> usize {
        self.memory_limit()
    }
}

/// QuickJS over the system's allocator, which counts with `malloc_size`: the host's runtimes.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRuntimes;

impl ScriptRuntimes for SystemRuntimes {
    fn new_runtime(&self) -> Result<NewRuntime, String> {
        Ok(NewRuntime {
            runtime: Runtime::new().map_err(|e| e.to_string())?,
            refused: None,
            held: None,
            owners: None,
        })
    }

    fn memory_limit(&self) -> usize {
        SYSTEM_SHARED_LIMIT
    }

    fn share_limit(&self) -> usize {
        SYSTEM_MEMORY_LIMIT
    }
}

/// Why a call was stopped from outside the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The call ran past `SCRIPT_CALL_LIMIT_MS`.
    Time,
    /// The script called the engine with a handle that is not one of its instances'.
    ForgedHandle,
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reason::Time => write!(f, "took more than {SCRIPT_CALL_LIMIT_MS} ms"),
            Reason::ForgedHandle => {
                f.write_str("called the engine with a handle that is not its own")
            }
        }
    }
}

/// What the interrupt handler reads, and what the host functions can set: the time the current
/// call must end by, and a kill switch with its reason.
#[derive(Debug, Default)]
pub struct Gate {
    /// A mutex, not an atomic: the Xtensa target has no 64-bit atomics.
    deadline: Mutex<u64>,
    killed: AtomicBool,
    reason: Mutex<Option<Reason>>,
}

impl Gate {
    /// A new call starts: it must end by `deadline` (milliseconds of the engine's clock).
    pub fn arm(&self, deadline: u64) {
        self.killed.store(false, Ordering::SeqCst);
        *self.reason.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.deadline.lock().unwrap_or_else(PoisonError::into_inner) = deadline;
    }

    /// Stops the call at the interrupt handler's next look, for this reason (the first one is
    /// kept).
    pub fn kill(&self, reason: Reason) {
        let mut slot = self.reason.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(reason);
        }
        self.killed.store(true, Ordering::SeqCst);
    }

    /// True once the call was stopped from outside.
    pub fn is_killed(&self) -> bool {
        self.killed.load(Ordering::SeqCst)
    }

    /// Why the call was stopped, if it was (and forgets it).
    pub fn take(&self) -> Option<Reason> {
        self.killed.store(false, Ordering::SeqCst);
        self.reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// Sets the limits of a new runtime: `quickjs_limit` is QuickJS's own (0: none), `limit` the one
/// the collector's thresholds are counted against.
pub fn configure(
    runtime: &Runtime,
    gate: &Arc<Gate>,
    clock: &ScriptClock,
    limit: usize,
    quickjs_limit: usize,
) {
    runtime.set_memory_limit(quickjs_limit);
    runtime.set_max_stack_size(RUNTIME_STACK_BYTES);
    runtime.set_gc_threshold(limit / 4 * 3);
    let (gate, clock) = (Arc::clone(gate), Arc::clone(clock));
    runtime.set_interrupt_handler(Some(Box::new(move || {
        if gate.killed.load(Ordering::SeqCst) {
            return true;
        }
        let deadline = *gate.deadline.lock().unwrap_or_else(PoisonError::into_inner);
        if clock() >= deadline {
            gate.kill(Reason::Time);
            return true;
        }
        false
    })));
}

/// True when the runtime's allocator refused an allocation since `before_call`/`before_load`.
pub fn was_refused(refused: &Option<RefusedFlag>) -> bool {
    refused
        .as_ref()
        .is_some_and(|flag| flag.swap(false, Ordering::SeqCst))
}

/// The bytes the runtime holds now: the allocator's count when it keeps one, else QuickJS's own
/// accounting (which walks the whole heap).
pub fn held(runtime: &Runtime, counter: &Option<HeldCounter>) -> usize {
    match counter {
        Some(counter) => counter.load(Ordering::Relaxed),
        None => usize::try_from(runtime.memory_usage().malloc_size).unwrap_or(0),
    }
}

#[cfg(test)]
mod collector_tests {
    use super::*;

    const LIMIT: usize = 1000 * 1024;
    const SHARE: usize = 224 * 1024;

    #[test]
    fn near_the_limit_the_runtime_is_collected_when_it_grew_by_8_kb_not_after_every_call() {
        let near = LIMIT / 100 * 86;
        // Above 85 % but grown by less than 8 KB since the last collection: not collected.
        assert!(!should_collect(1, SHARE, near, LIMIT, near - 8 * 1024 + 1));
        // Grown by 8 KB: collected.
        assert!(should_collect(1, SHARE, near, LIMIT, near - 8 * 1024));
        // The recipe's own share above 85 % counts as the runtime's limit does.
        let share = SHARE / 100 * 86;
        assert!(!should_collect(share, SHARE, 1000, LIMIT, 1000));
        assert!(should_collect(share, SHARE, 1000 + 8 * 1024, LIMIT, 1000));
        // Under 85 % only a growth of 32 KB collects.
        assert!(!should_collect(
            1,
            SHARE,
            100_000,
            LIMIT,
            100_000 - 32 * 1024
        ));
        assert!(should_collect(
            1,
            SHARE,
            100_001,
            LIMIT,
            100_000 - 32 * 1024
        ));
        // At 90 % it always collects.
        assert!(should_collect(SHARE / 10 * 9, SHARE, 1, LIMIT, 1));
        assert!(should_collect(
            1,
            SHARE,
            LIMIT / 10 * 9,
            LIMIT,
            LIMIT / 10 * 9
        ));
    }

    #[test]
    fn the_stack_used_is_counted_from_the_mark() {
        mark_stack();
        fn deeper(n: u32) -> usize {
            let pad = [n as u8; 256];
            if n == 0 {
                stack_used() + usize::from(pad[0])
            } else {
                deeper(n - 1) + usize::from(pad[1] == 255)
            }
        }
        assert!(deeper(8) >= 2048, "{}", deeper(8));
    }
}

#[cfg(test)]
mod native_depth_tests {
    use super::*;

    #[test]
    fn a_native_call_is_refused_only_past_the_stack_less_its_room() {
        let (stack, room) = (SCRIPT_STACK_BYTES, 1536);
        assert!(
            !native_too_deep(0, stack, room),
            "an unknown base never refuses"
        );
        assert!(
            !native_too_deep(stack - room, stack, room),
            "at the line: allowed"
        );
        assert!(
            native_too_deep(stack - room + 1, stack, room),
            "one byte past: refused"
        );
        assert!(native_too_deep(stack, stack, room));
        assert!(
            native_too_deep(10, 100, 200),
            "a room larger than the stack refuses any known depth"
        );
    }
}
