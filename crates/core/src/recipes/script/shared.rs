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
//! to the share for the length of the call. Each recipe's share also holds its instances' books
//! (handlers, timers, state, on the Rust heap): the book's own bytes are charged to the owner next
//! to the runtime's (`Owners::add_books`), and a growing call is checked against the share and the
//! runtime's limit first (`Slot::book_fits`, spec 098).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rquickjs::Runtime;

use super::limits::{self, Gate, HeldCounter, RefusedFlag, ScriptRuntimes};
use crate::recipes::{MAX_SCRIPT_RECIPES, ScriptClock};

/// The recipes a runtime counts at once: one per script recipe, and one more, for a recipe being
/// loaded that the engine then refuses because `MAX_SCRIPT_RECIPES` are loaded.
pub const OWNER_SLOTS: usize = MAX_SCRIPT_RECIPES + 1;

/// The largest owner number: 24 bits, what QuickJS's block header leaves the backing allocator.
pub const OWNER_MAX: usize = (1 << 24) - 1;

/// What each recipe holds in the runtime, and which recipe is running (spec 058, R2). Counted in
/// bytes by whoever allocates: the box's allocator, or the core (the Mac).
///
/// An owner is a number of 24 bits, given by growing by one at each claim (from 1 to
/// `OWNER_MAX`, then again from 1, skipping a number a place still holds): the number is written
/// in three bytes of QuickJS's own header of each block the box's allocator gives, so a block that
/// outlives its recipe (a runtime-wide atom it grew) is freed under a number nobody holds any more,
/// and its bytes are dropped from the counting instead of being credited to a later recipe (until
/// the numbers come round again: one load a minute, 31 years). 0 is no recipe (the runtime's own
/// blocks).
pub struct Owners {
    current: AtomicUsize,
    next: AtomicUsize,
    /// The largest number ever given (0 before the first claim).
    claimed_max: AtomicUsize,
    /// The number each place holds, 0 when the place is free.
    ids: [AtomicUsize; OWNER_SLOTS],
    /// What the runtime's blocks hold for each place (the allocator's, or the core's difference).
    held: [AtomicUsize; OWNER_SLOTS],
    /// What the books of each place's instances hold (spec 098), and the sum over the places.
    books: [AtomicUsize; OWNER_SLOTS],
    books_total: AtomicUsize,
    claim_lock: Mutex<()>,
    share_limit: usize,
}

impl Owners {
    /// The book of a runtime whose recipes may each hold `share_limit` bytes.
    pub fn new(share_limit: usize) -> Arc<Owners> {
        Arc::new(Owners {
            current: AtomicUsize::new(0),
            next: AtomicUsize::new(1),
            claimed_max: AtomicUsize::new(0),
            ids: std::array::from_fn(|_| AtomicUsize::new(0)),
            held: std::array::from_fn(|_| AtomicUsize::new(0)),
            books: std::array::from_fn(|_| AtomicUsize::new(0)),
            books_total: AtomicUsize::new(0),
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

    /// The bytes an owner holds: its blocks in the runtime and its instances' books (0 for one
    /// that was released).
    pub fn held(&self, owner: usize) -> usize {
        self.place(owner).map_or(0, |i| {
            self.held[i]
                .load(Ordering::Relaxed)
                .saturating_add(self.books[i].load(Ordering::Relaxed))
        })
    }

    /// True when `owner` is a number nobody was ever given: above the largest claimed. A block
    /// freed under one has a corrupt header (0, the runtime's own blocks, and a number that was
    /// released are legitimate).
    pub fn never_claimed(&self, owner: usize) -> bool {
        owner != 0 && owner > self.claimed_max.load(Ordering::Relaxed)
    }

    /// What the books of every instance hold (the runtime's count, with its blocks', is the
    /// scripts' line of the memory budget).
    pub fn books_total(&self) -> usize {
        self.books_total.load(Ordering::Relaxed)
    }

    /// Charges `bytes` of book to an owner (and to the runtime).
    pub fn add_books(&self, owner: usize, bytes: usize) {
        if let Some(i) = self.place(owner) {
            self.books[i].fetch_add(bytes, Ordering::Relaxed);
            self.books_total.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    /// Gives `bytes` of book back; never more than the owner holds, a released owner counts nothing.
    pub fn sub_books(&self, owner: usize, bytes: usize) {
        if let Some(i) = self.place(owner) {
            // One thread charges at a time (calls are serialised): a plain read and write.
            let taken = bytes.min(self.books[i].load(Ordering::Relaxed));
            self.books[i].fetch_sub(taken, Ordering::Relaxed);
            self.books_total.fetch_sub(taken, Ordering::Relaxed);
        }
    }

    /// True when `size` more bytes keep the owner within its share (the runtime's own blocks, owner
    /// 0, have no share).
    pub fn fits(&self, owner: usize, size: usize) -> bool {
        owner == 0 || self.held(owner).saturating_add(size) <= self.share_limit
    }

    /// True when `size` more bytes fit the runtime's `limit` given the allocator's own count
    /// `used`: the books of every instance are inside the limit too (spec 098), so the allocator
    /// asks here rather than comparing `used` alone.
    pub fn runtime_fits(&self, used: usize, size: usize, limit: usize) -> bool {
        used.saturating_add(self.books_total()).saturating_add(size) <= limit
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
        // The next number, from 1 to `OWNER_MAX` and round again, skipping one a place holds.
        let mut id = self.next.load(Ordering::Relaxed);
        loop {
            if id == 0 || id > OWNER_MAX {
                id = 1;
            }
            if self.place(id).is_none() {
                break;
            }
            id += 1;
        }
        self.next.store(id + 1, Ordering::Relaxed);
        self.claimed_max.fetch_max(id, Ordering::Relaxed);
        self.held[place].store(0, Ordering::Relaxed);
        self.books[place].store(0, Ordering::Relaxed);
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
            let books = self.books[i].swap(0, Ordering::Relaxed);
            self.books_total.fetch_sub(books, Ordering::Relaxed);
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
    /// What the runtime held after its last collection (the collector's rule reads it), books
    /// included.
    after_gc: Mutex<usize>,
    /// The runtime's own count when the call in progress began (the Mac's live term of the book
    /// check: what QuickJS gained since is the recipe's).
    call_usage: AtomicUsize,
    /// A book operation was refused since the last `begin` (the allocator's own flag tells only of
    /// its own refusals).
    book_refused: AtomicBool,
    /// The runtime's first context, used by no recipe: see `new`.
    _anchor: rquickjs::Context,
    /// What the empty context took in the runtime (the box's allocator count, else QuickJS's).
    anchor_bytes: usize,
    /// What the runtime held before that context: its own blocks (the runtime, its atoms).
    base_bytes: usize,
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
            call_usage: AtomicUsize::new(0),
            book_refused: AtomicBool::new(false),
            _anchor: anchor,
            anchor_bytes,
            base_bytes: held_before,
        }))
    }

    /// The bytes the empty context kept first takes (see `new`).
    pub fn anchor_bytes(&self) -> usize {
        self.anchor_bytes
    }

    /// What the runtime's blocks hold beyond the runtime's own base, the books apart: the anchor
    /// and what the recipes hold (the anchor alone once every recipe is gone).
    pub fn beyond_base(&self) -> usize {
        self.runtime_held().saturating_sub(self.base_bytes)
    }

    /// What the books of every instance hold, charged to their recipes.
    pub fn books_total(&self) -> usize {
        self.owners.books_total()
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

    /// The bytes the runtime's blocks hold now (the allocator's count, else QuickJS's own
    /// accounting): the books are not in it.
    fn runtime_held(&self) -> usize {
        limits::held(&self.rt, &self.held)
    }

    /// The bytes the runtime holds in all now: its blocks and the books of every instance (spec
    /// 098).
    pub fn total_held(&self) -> usize {
        self.runtime_held()
            .saturating_add(self.owners.books_total())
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

    /// True when the allocator refused an allocation, or a book operation was refused, since the
    /// last `begin`.
    fn was_refused(&self) -> bool {
        limits::was_refused(&self.refused) | self.book_refused.swap(false, Ordering::SeqCst)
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
    /// What the runtime's blocks held at the start, and with the books.
    before_raw: usize,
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

    /// The bytes this recipe holds, as counted: its blocks and its instances' books.
    pub fn held(&self) -> usize {
        self.shared.owners.held(self.id)
    }

    /// Charges `bytes` more of book to this recipe, or gives `bytes` back.
    pub fn add_books(&self, bytes: usize) {
        self.shared.owners.add_books(self.id, bytes);
    }

    pub fn sub_books(&self, bytes: usize) {
        self.shared.owners.sub_books(self.id, bytes);
    }

    /// True when `need` more bytes of book fit this recipe's share and the runtime's limit, counted
    /// live (spec 098, R3). Inside a call (`ctx` given) on the box the allocator's counts are
    /// live; on the Mac they are those of the call's start, and what QuickJS gained since (read
    /// from its own counter) is added to both.
    pub fn book_fits(&self, need: usize, ctx: Option<&rquickjs::Ctx<'_>>) -> bool {
        let shared = &self.shared;
        let (held, used) = match ctx {
            Some(ctx) if !shared.owners_counted => {
                let now = rquickjs::qjs::solite_malloc_size(ctx.as_raw());
                let gained = now.saturating_sub(shared.call_usage.load(Ordering::Relaxed));
                (
                    self.held().saturating_add(gained),
                    now.saturating_add(shared.owners.books_total()),
                )
            }
            _ => (self.held(), shared.total_held()),
        };
        held.saturating_add(need) <= shared.share_limit && used.saturating_add(need) <= shared.limit
    }

    /// A book operation was refused for want of room: the call ends as one whose allocation was
    /// refused (the recipe fails alone with `out of memory`).
    pub fn refuse_book(&self) {
        self.shared.book_refused.store(true, Ordering::SeqCst);
    }

    /// A load or a call starts: it must end within `ms` of the engine's clock, the refusal flag is
    /// cleared, the collector runs before the recipe's share is used up, and the recipe is the
    /// current owner. On the Mac QuickJS's own limit is held to the share's room for the call.
    pub fn begin(&self, ms: u64) -> Entered<'_> {
        let shared = &self.shared;
        limits::mark_stack();
        shared.gate.arm((shared.clock)().saturating_add(ms));
        // QuickJS's own thresholds count its blocks only: the books are the Rust heap's, and the
        // room they leave is taken off here.
        let before_raw = shared.runtime_held();
        let before = before_raw.saturating_add(shared.owners.books_total());
        let room = shared
            .share_limit
            .saturating_sub(self.held())
            .min(shared.limit.saturating_sub(before));
        shared.rt.set_gc_threshold(before_raw + room / 4 * 3);
        if shared.quickjs_limit != 0 {
            shared
                .rt
                .set_memory_limit(shared.quickjs_limit.min(before_raw + room));
        }
        shared.call_usage.store(before_raw, Ordering::Relaxed);
        if let Some(flag) = &shared.refused {
            flag.store(false, Ordering::SeqCst);
        }
        shared.book_refused.store(false, Ordering::SeqCst);
        shared.owners.set_current(self.id);
        Entered {
            slot: self,
            before_raw,
            before,
            room,
        }
    }

    /// The load or call ended: counts what it gained (the Mac), and when `collect`, runs the
    /// collector under the engine's rule (`limits::should_collect`: above 85 % and grown by 8 KB since the last
    /// collection, above 90 %, or grown by `GC_GROWTH_BYTES`).
    pub fn end(&self, entered: Entered<'_>, collect: bool) -> AfterCall {
        let shared = &self.shared;
        let (before_raw, before, room) = (entered.before_raw, entered.before, entered.room);
        drop(entered);
        // The core counts the runtime's own bytes by difference: the books, charged as they
        // change, are never in it (no double count).
        // One reading of the runtime's own count (on the Mac QuickJS's accounting walks the heap).
        let raw_end = shared.runtime_held();
        if !shared.owners_counted {
            shared
                .owners
                .apply(self.id, raw_end as i64 - before_raw as i64);
        }
        let at_end_total = raw_end.saturating_add(shared.owners.books_total());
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
                let raw_before_gc = raw_end;
                shared.rt.run_gc();
                if !shared.owners_counted {
                    shared
                        .owners
                        .apply(self.id, shared.runtime_held() as i64 - raw_before_gc as i64);
                }
                let total = shared.total_held();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipes::script::limits::SystemRuntimes;

    fn owners() -> Arc<Owners> {
        Owners::new(1000)
    }

    #[test]
    fn owner_numbers_are_24_bits_and_come_round_skipping_a_number_a_place_holds() {
        let owners = owners();
        let first = owners.claim().unwrap();
        assert_eq!(first, 1);
        // Number 1 is held by a place; the counter is at the last number.
        owners.next.store(OWNER_MAX, Ordering::Relaxed);
        assert_eq!(owners.claim(), Some(OWNER_MAX));
        // The next claim starts again at 1, which a place holds: 2.
        assert_eq!(owners.claim(), Some(2));
        // Never 0, never past 24 bits.
        for _ in 0..3 {
            owners.release(2);
            let id = owners.claim().unwrap();
            assert!((1..=OWNER_MAX).contains(&id), "{id}");
        }
    }

    #[test]
    fn a_count_given_back_for_a_released_or_unknown_owner_changes_nothing_and_never_goes_below_zero()
     {
        let owners = owners();
        let a = owners.claim().unwrap();
        owners.add(a, 100);
        owners.sub(a, 500);
        assert_eq!(owners.held(a), 0, "never below 0");
        owners.add(a, 100);
        owners.release(a);
        owners.sub(a, 10);
        owners.add(a, 10);
        owners.sub(12345, 10);
        owners.sub(0, 10);
        assert_eq!(owners.held(a), 0);
        let b = owners.claim().unwrap();
        owners.add(b, 7);
        owners.sub(a, 7);
        assert_eq!(
            owners.held(b),
            7,
            "a released number does not touch the new owner"
        );
    }

    #[test]
    fn a_number_nobody_was_given_is_told_from_a_released_one() {
        let owners = owners();
        let a = owners.claim().unwrap();
        assert!(!owners.never_claimed(0), "the runtime's own blocks");
        assert!(!owners.never_claimed(a));
        assert!(owners.never_claimed(a + 1));
        owners.release(a);
        assert!(!owners.never_claimed(a), "a released number was given once");
        assert!(owners.never_claimed(OWNER_MAX));
    }

    #[test]
    fn books_charged_to_an_owner_leave_with_it() {
        let owners = owners();
        let (a, b) = (owners.claim().unwrap(), owners.claim().unwrap());
        owners.add_books(a, 300);
        owners.add_books(b, 50);
        owners.add(a, 100);
        assert_eq!(owners.books_total(), 350);
        assert_eq!(owners.held(a), 400, "the share holds blocks and books");
        owners.sub_books(b, 500);
        assert_eq!(owners.books_total(), 300, "never more than the owner holds");
        owners.release(a);
        assert_eq!(owners.books_total(), 0, "what the other owner holds, none");
        assert_eq!(owners.held(a), 0);
        owners.add_books(a, 10);
        assert_eq!(owners.books_total(), 0, "a released owner counts nothing");
    }

    #[test]
    fn the_box_checks_the_runtime_with_the_books_and_the_share_with_the_books() {
        let owners = owners();
        let a = owners.claim().unwrap();
        owners.add_books(a, 100);
        owners.add(a, 800);
        // The runtime: used 5000 + books 100 + size 400 = 5500, the limit.
        assert!(owners.runtime_fits(5000, 400, 5500));
        assert!(!owners.runtime_fits(5000, 401, 5500));
        // The share (1000): 900 held with the books, 100 more fits, 101 does not.
        assert_eq!(owners.held(a), 900);
        assert!(owners.fits(a, 100));
        assert!(!owners.fits(a, 101));
        // The runtime's own blocks (owner 0) have no share.
        assert!(owners.fits(0, 10_000_000));
    }

    #[test]
    fn a_runtime_dropped_frees_with_no_panic_and_its_counts_go_to_zero() {
        let clock: ScriptClock = Arc::new(|| 0);
        let shared = SharedRuntime::new(&SystemRuntimes, &clock).unwrap();
        let slot = shared.claim().unwrap();
        slot.add_books(1234);
        assert_eq!(shared.owners.books_total(), 1234);
        let owners = Arc::clone(&shared.owners);
        drop(slot);
        assert_eq!(owners.books_total(), 0);
        drop(shared);
        assert_eq!(owners.books_total(), 0);
        assert_eq!(owners.held(1), 0);
    }

    /// The runtimes of a test: the system's, with limits of the test's choice.
    struct Limits {
        runtime: usize,
        share: usize,
    }

    impl ScriptRuntimes for Limits {
        fn new_runtime(&self) -> Result<limits::NewRuntime, String> {
            SystemRuntimes.new_runtime()
        }

        fn memory_limit(&self) -> usize {
            self.runtime
        }

        fn share_limit(&self) -> usize {
            self.share
        }
    }

    fn slot_in(runtime: usize, share: usize) -> (Arc<SharedRuntime>, Slot) {
        let clock: ScriptClock = Arc::new(|| 0);
        let shared = SharedRuntime::new(&Limits { runtime, share }, &clock).unwrap();
        let slot = shared.claim().unwrap();
        (shared, slot)
    }

    #[test]
    fn a_book_step_must_fit_the_share_with_the_books_counted() {
        let step = limits::MAX_BOOK_STEP;
        let (_shared, slot) = slot_in(10_000_000, 10_000);
        assert!(slot.book_fits(step, None), "nothing held");
        // The share holds the books: 1024 more fit up to 10,000 bytes, not one byte over.
        slot.add_books(10_000 - step);
        assert!(slot.book_fits(step, None), "exactly at the share");
        slot.add_books(1);
        assert!(!slot.book_fits(step, None), "one byte over the share");
        slot.sub_books(1);
        assert!(slot.book_fits(step, None));
    }

    #[test]
    fn a_book_step_must_fit_the_runtime_limit_with_the_books_counted_the_share_not_being_full() {
        let step = limits::MAX_BOOK_STEP;
        let (shared, slot) = slot_in(400_000, 400_000);
        let used = shared.total_held();
        // The books of this recipe, and of another one, fill the runtime to 1 byte short of a step.
        slot.add_books(400_000 - used - step + 1);
        assert!(
            !slot.book_fits(step, None),
            "one byte over the runtime's limit"
        );
        slot.sub_books(1);
        assert!(slot.book_fits(step, None), "exactly at the runtime's limit");
        // A second recipe's books count against the same limit.
        let other = shared.claim().unwrap();
        other.add_books(1);
        assert!(!slot.book_fits(step, None));
    }

    #[test]
    fn a_refused_book_is_told_to_the_end_of_the_call() {
        let (_shared, slot) = slot_in(10_000_000, 10_000_000);
        let entered = slot.begin(1000);
        slot.refuse_book();
        let after = slot.end(entered, false);
        assert!(after.refused);
        // The flag is read once and cleared by the next begin.
        let entered = slot.begin(1000);
        assert!(!slot.end(entered, false).refused);
    }

    #[test]
    fn inside_a_call_on_the_mac_what_quickjs_gained_since_the_start_counts_in_the_book_check() {
        // The share is 100,000 bytes; the call keeps 99,000 of its own, then asks for a step: the
        // books are 0 and the share's count at the call's start 0, so only what QuickJS gained
        // since (`gained`) can refuse it.
        let step = limits::MAX_BOOK_STEP;
        let (shared, slot) = slot_in(10_000_000, 100_000);
        let context = rquickjs::Context::full(&shared.rt).unwrap();
        let entered = slot.begin(1000);
        context.with(|ctx| {
            assert!(slot.book_fits(step, Some(&ctx)), "nothing gained yet");
            ctx.eval::<(), _>("globalThis.kept = 'x'.repeat(99000);")
                .unwrap();
            assert!(
                !slot.book_fits(step, Some(&ctx)),
                "99,000 bytes gained in this call leave the share less than a step"
            );
        });
        slot.end(entered, false);
    }
}
