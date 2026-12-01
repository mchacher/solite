//! The one QuickJS runtime of the engine (spec 058, D88) and the share of each recipe in it.
//!
//! Every script recipe has a context of its own in the engine's runtime. QuickJS bounds memory per
//! runtime, so the engine counts what each recipe holds itself: a "current recipe" slot, set before
//! each load and each call and cleared after, tells the allocator whom to charge. On the box the
//! allocator (`firmware/src/script_alloc.rs`) charges each block to the recipe that was running
//! when it was allocated, remembers it in the block, gives it back to that recipe when the block
//! is freed, and refuses an allocation that takes a recipe past its share. On the Mac the core
//! gives no allocator (the workspace forbids `unsafe` and rquickjs's allocator trait is unsafe):
//! it counts the bytes the runtime gained around each call, and holds QuickJS's own memory limit
//! to the share for the length of the call.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rquickjs::Runtime;

use super::limits::{self, Gate, HeldCounter, RefusedFlag, ScriptRuntimes};
use crate::recipes::{MAX_SCRIPT_RECIPES, ScriptClock};

/// The recipes a runtime counts at once: one per script recipe, and one more, for a recipe being
/// loaded that the engine then refuses because `MAX_SCRIPT_RECIPES` are loaded.
pub const OWNER_SLOTS: usize = MAX_SCRIPT_RECIPES + 1;

/// What each recipe holds in the runtime, and which recipe is running (spec 058, R2). Counted in
/// bytes by whoever allocates: the box's allocator, or the core (the Mac).
///
/// An owner is a number that is never given twice (it grows by one at each claim): the number is
/// written in the header of each block the box's allocator gives, so a block that outlives its
/// recipe (a runtime-wide atom it grew) is freed under a number nobody holds any more, and its
/// bytes are dropped from the counting instead of being credited to a later recipe. 0 is no
/// recipe (the runtime's own blocks).
pub struct Owners {
    current: AtomicUsize,
    next: AtomicUsize,
    /// The number each place holds, 0 when the place is free.
    ids: [AtomicUsize; OWNER_SLOTS],
    held: [AtomicUsize; OWNER_SLOTS],
    claim_lock: Mutex<()>,
    share_limit: usize,
}

impl Owners {
    /// The book of a runtime whose recipes may each hold `share_limit` bytes.
    pub fn new(share_limit: usize) -> Arc<Owners> {
        Arc::new(Owners {
            current: AtomicUsize::new(0),
            next: AtomicUsize::new(1),
            ids: std::array::from_fn(|_| AtomicUsize::new(0)),
            held: std::array::from_fn(|_| AtomicUsize::new(0)),
            claim_lock: Mutex::new(()),
            share_limit,
        })
    }

    pub fn share_limit(&self) -> usize {
        self.share_limit
    }

    /// The owner the allocator charges now: the recipe whose code runs, 0 when none does.
    pub fn current(&self) -> usize {
        self.current.load(Ordering::Relaxed)
    }

    fn set_current(&self, owner: usize) {
        self.current.store(owner, Ordering::Relaxed);
    }

    /// The place of an owner, `None` for 0 and for a number that was released.
    fn place(&self, owner: usize) -> Option<usize> {
        if owner == 0 {
            return None;
        }
        (0..OWNER_SLOTS).find(|i| self.ids[*i].load(Ordering::Relaxed) == owner)
    }

    /// The bytes an owner holds (0 for one that was released).
    pub fn held(&self, owner: usize) -> usize {
        self.place(owner)
            .map_or(0, |i| self.held[i].load(Ordering::Relaxed))
    }

    /// True when `size` more bytes keep the owner within its share (the runtime's own blocks, owner
    /// 0, have no share).
    pub fn fits(&self, owner: usize, size: usize) -> bool {
        owner == 0 || self.held(owner).saturating_add(size) <= self.share_limit
    }

    /// Charges `bytes` to an owner.
    pub fn add(&self, owner: usize, bytes: usize) {
        if let Some(i) = self.place(owner) {
            self.held[i].fetch_add(bytes, Ordering::Relaxed);
        }
    }

    /// Gives `bytes` back to an owner; a share never goes below 0, a released owner counts nothing.
    pub fn sub(&self, owner: usize, bytes: usize) {
        if let Some(i) = self.place(owner) {
            // One thread allocates at a time (calls are serialised): a plain read and write.
            self.held[i].store(
                self.held[i].load(Ordering::Relaxed).saturating_sub(bytes),
                Ordering::Relaxed,
            );
        }
    }

    /// Moves an owner's count by a difference (the core's way of counting, on the Mac).
    fn apply(&self, owner: usize, delta: i64) {
        let bytes = usize::try_from(delta.unsigned_abs()).unwrap_or(usize::MAX);
        if delta >= 0 {
            self.add(owner, bytes);
        } else {
            self.sub(owner, bytes);
        }
    }

    /// A new owner number, `None` when every place is taken.
    pub fn claim(&self) -> Option<usize> {
        let _lock = self
            .claim_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let place = (0..OWNER_SLOTS).find(|i| self.ids[*i].load(Ordering::Relaxed) == 0)?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.held[place].store(0, Ordering::Relaxed);
        self.ids[place].store(id, Ordering::Relaxed);
        Some(id)
    }

    /// The owner is gone: its count is dropped, and the blocks that still carry its number count
    /// for nobody.
    pub fn release(&self, owner: usize) {
        let _lock = self
            .claim_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(i) = self.place(owner) {
            self.held[i].store(0, Ordering::Relaxed);
            self.ids[i].store(0, Ordering::Relaxed);
        }
    }
}

/// The engine's runtime: QuickJS's runtime, the gate every call is armed with, the allocator's
/// flags and counters when it keeps them, and the book of the recipes' shares.
pub struct SharedRuntime {
    rt: Runtime,
    gate: Arc<Gate>,
    clock: ScriptClock,
    /// The runtime's limit (`SHARED_MEMORY_LIMIT` on the box).
    limit: usize,
    /// What one recipe may hold (`SCRIPT_MEMORY_LIMIT` on the box).
    share_limit: usize,
    /// QuickJS's own limit: 0 when the allocator holds the limits itself.
    quickjs_limit: usize,
    refused: Option<RefusedFlag>,
    held: Option<HeldCounter>,
    owners: Arc<Owners>,
    /// True when the allocator charges the owners; false: the core counts them by difference.
    owners_counted: bool,
    /// What the runtime held after its last collection (the collector's rule reads it).
    after_gc: Mutex<usize>,
    /// The runtime's first context, used by no recipe: see `new`.
    _anchor: rquickjs::Context,
    /// What the empty context took in the runtime (the box's allocator count, else QuickJS's).
    anchor_bytes: usize,
}

impl SharedRuntime {
    /// The runtime of an engine: made by the adapter, limited and given its handlers here.
    pub fn new(runtimes: &dyn ScriptRuntimes, clock: &ScriptClock) -> Result<Arc<Self>, String> {
        let made = runtimes
            .new_runtime()
            .map_err(|e| format!("no runtime: {e}"))?;
        let limit = runtimes.memory_limit();
        let share_limit = runtimes.share_limit();
        let gate = Arc::new(Gate::default());
        limits::configure(&made.runtime, &gate, clock, limit, runtimes.quickjs_limit());
        // A promise rejected and never handled goes to the shim of the context it belongs to,
        // which reports it at the end of the call (a throw inside a `then` is one).
        made.runtime
            .set_host_promise_rejection_tracker(Some(Box::new(|ctx, promise, reason, handled| {
                if let Ok(entry) = ctx
                    .globals()
                    .get::<_, rquickjs::Object>(super::runtime::SHIM_GLOBAL)
                    && let Ok(hook) = entry.get::<_, rquickjs::Function>("rejected")
                    && hook.call::<_, ()>((promise, reason, handled)).is_err()
                {
                    ctx.catch();
                }
            })));
        let (owners, owners_counted) = match made.owners {
            Some(owners) => (owners, true),
            None => (Owners::new(share_limit), false),
        };
        // rquickjs keeps a runtime-wide cache of the prototype objects of its Rust classes (the
        // functions the shim is given are one), made in the first context that needs one: that
        // context, with its whole global scope, is never freed. An empty context made here comes
        // first and takes that place (measured: about 36 KB on the Mac), so that a recipe's
        // context is freed when the recipe is dropped.
        let held_before = limits::held(&made.runtime, &made.held);
        let anchor =
            rquickjs::Context::base(&made.runtime).map_err(|e| format!("no context: {e}"))?;
        anchor.with(|ctx| {
            let _ = rquickjs::Function::new(ctx.clone(), || ());
        });
        let anchor_bytes = limits::held(&made.runtime, &made.held).saturating_sub(held_before);
        Ok(Arc::new(SharedRuntime {
            rt: made.runtime,
            gate,
            clock: Arc::clone(clock),
            limit,
            share_limit,
            quickjs_limit: runtimes.quickjs_limit(),
            refused: made.refused,
            held: made.held,
            owners,
            owners_counted,
            after_gc: Mutex::new(0),
            _anchor: anchor,
            anchor_bytes,
        }))
    }

    /// The bytes the empty context kept first takes (see `new`).
    pub fn anchor_bytes(&self) -> usize {
        self.anchor_bytes
    }

    pub(super) fn runtime(&self) -> &Runtime {
        &self.rt
    }

    pub(super) fn gate(&self) -> &Gate {
        &self.gate
    }

    pub fn clock(&self) -> &ScriptClock {
        &self.clock
    }

    /// The runtime's limit, in bytes.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// What one recipe may hold, in bytes.
    pub fn share_limit(&self) -> usize {
        self.share_limit
    }

    /// The bytes the runtime holds now (the allocator's count, else QuickJS's own accounting).
    pub fn total_held(&self) -> usize {
        limits::held(&self.rt, &self.held)
    }

    /// QuickJS's accounting of the whole runtime (the measures').
    pub fn memory_usage(&self) -> rquickjs::qjs::JSMemoryUsage {
        self.rt.memory_usage()
    }

    /// A place for a recipe: its owner number in the book. The error when none is free.
    pub fn claim(self: &Arc<Self>) -> Result<Slot, String> {
        let id = self
            .owners
            .claim()
            .ok_or_else(|| "no room for another recipe in the engine".to_string())?;
        Ok(Slot {
            shared: Arc::clone(self),
            id,
        })
    }

    /// True when the allocator refused an allocation since the last `begin`.
    fn was_refused(&self) -> bool {
        limits::was_refused(&self.refused)
    }
}

/// A recipe's place in the runtime. Dropped after its context: the dead context's memory is
/// collected, and its share goes back to 0.
pub struct Slot {
    shared: Arc<SharedRuntime>,
    id: usize,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.shared.rt.run_gc();
        self.shared.owners.release(self.id);
    }
}

/// One load or call in progress: the owner is the current one until it ends.
pub struct Entered<'a> {
    slot: &'a Slot,
    before: usize,
    /// What the call may add to the runtime: the recipe's share left, or the runtime's room if
    /// that is less.
    room: usize,
}

impl Drop for Entered<'_> {
    fn drop(&mut self) {
        self.slot.shared.owners.set_current(0);
    }
}

/// What a call left behind.
#[derive(Debug, Clone, Copy)]
pub struct AfterCall {
    /// The recipe still holds almost all its share after the collection (the call as good as ran
    /// out of memory, caught or not).
    pub exhausted: bool,
    /// What the recipe held when the call ended, before any collection (the peak the counters
    /// keep).
    pub at_end: usize,
    /// What it holds now (after the collection, when there was one).
    pub now: usize,
    /// The allocator refused an allocation during the call.
    pub refused: bool,
}

impl Slot {
    pub fn shared(&self) -> &Arc<SharedRuntime> {
        &self.shared
    }

    /// The bytes this recipe holds, as counted.
    pub fn held(&self) -> usize {
        self.shared.owners.held(self.id)
    }

    /// A load or a call starts: it must end within `ms` of the engine's clock, the refusal flag is
    /// cleared, the collector runs before the recipe's share is used up, and the recipe is the
    /// current owner. On the Mac QuickJS's own limit is held to the share's room for the call.
    pub fn begin(&self, ms: u64) -> Entered<'_> {
        let shared = &self.shared;
        limits::mark_stack();
        shared.gate.arm((shared.clock)().saturating_add(ms));
        let before = shared.total_held();
        let room = shared
            .share_limit
            .saturating_sub(self.held())
            .min(shared.limit.saturating_sub(before));
        shared.rt.set_gc_threshold(before + room / 4 * 3);
        if shared.quickjs_limit != 0 {
            shared
                .rt
                .set_memory_limit(shared.quickjs_limit.min(before + room));
        }
        if let Some(flag) = &shared.refused {
            flag.store(false, Ordering::SeqCst);
        }
        shared.owners.set_current(self.id);
        Entered {
            slot: self,
            before,
            room,
        }
    }

    /// The load or call ended: counts what it gained (the Mac), and when `collect`, runs the
    /// collector under the engine's rule (`limits::should_collect`: above 85 % and grown by 8 KB since the last
    /// collection, above 90 %, or grown by `GC_GROWTH_BYTES`).
    pub fn end(&self, entered: Entered<'_>, collect: bool) -> AfterCall {
        let shared = &self.shared;
        let (before, room) = (entered.before, entered.room);
        drop(entered);
        let at_end_total = shared.total_held();
        if !shared.owners_counted {
            shared
                .owners
                .apply(self.id, at_end_total as i64 - before as i64);
        }
        let at_end = self.held();
        let mut now = at_end;
        let mut grown = at_end_total.saturating_sub(before);
        if collect {
            let mut after_gc = shared
                .after_gc
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let over = limits::should_collect(
                at_end,
                shared.share_limit,
                at_end_total,
                shared.limit,
                *after_gc,
            );
            if over {
                shared.rt.run_gc();
                let total = shared.total_held();
                if !shared.owners_counted {
                    shared
                        .owners
                        .apply(self.id, total as i64 - at_end_total as i64);
                }
                *after_gc = total;
                now = self.held();
                grown = total.saturating_sub(before);
            }
        }
        // The core's own limit (the Mac) tells no refusal: a call that leaves nine tenths of what
        // it was allowed, after the collection, is the one that ran into it (the room is the
        // recipe's share left, or what the runtime had left for it).
        let at_the_ceiling = collect
            && !shared.owners_counted
            && shared.quickjs_limit != 0
            && grown >= room / 10 * 9;
        AfterCall {
            exhausted: now >= shared.share_limit / 10 * 9 || at_the_ceiling,
            at_end,
            now,
            refused: shared.was_refused(),
        }
    }
}
