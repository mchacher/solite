//! The allocator of the script recipes' QuickJS runtimes (feature `scripts`, spec 041 R3.4, D74)
//! and the firmware's `ScriptRuntimes`: every QuickJS block goes to PSRAM (`heap_caps_*` with
//! `MALLOC_CAP_SPIRAM`), where ESP-IDF's default `malloc` would keep every block of 512 bytes or less
//! (`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL`) in the internal RAM, the tight resource.
//!
//! ESP-IDF's libc has no `malloc_usable_size`, so QuickJS's own accounting (what its memory limit
//! counts) would see every block as 0 bytes: the allocator reports `heap_caps_get_allocated_size`,
//! the size the heap really gave. QuickJS is given no limit of its own (`quickjs_limit` is 0): the
//! allocator holds the engine's one runtime to `SHARED_MEMORY_LIMIT` and each recipe to its share
//! (`SCRIPT_MEMORY_LIMIT`) itself, and every refusal, whether the
//! script caught the out-of-memory error or not, sets the runtime's own flag (one per runtime),
//! which the engine reads after each call and clears before each call and each load (R3.5).
//!
//! This is the firmware's only `unsafe` for scripts (D11: none in the core): `unsafe` here is the
//! calls into ESP-IDF's heap and the allocator trait itself, each with its `SAFETY` comment.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use esp_idf_svc::sys::{
    MALLOC_CAP_8BIT, MALLOC_CAP_SPIRAM, free, heap_caps_calloc, heap_caps_get_allocated_size,
    heap_caps_malloc, heap_caps_realloc,
};
use rquickjs::Runtime;
use rquickjs::allocator::Allocator;
use solite_core::recipes::script::{
    HeldCounter, NewRuntime, Owners, SCRIPT_MEMORY_LIMIT, SHARED_MEMORY_LIMIT, ScriptRuntimes,
};

/// The capabilities of every block: PSRAM, byte-addressable.
const CAPS: u32 = MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT;

/// The size of the block `ptr` points to, as the heap gave it (at least what was asked).
///
/// # Safety
///
/// `ptr` is null or a live block from `heap_caps_malloc`, `heap_caps_calloc` or
/// `heap_caps_realloc` below, not yet freed: the heap reads the header in front of the block.
#[allow(unsafe_code)]
unsafe fn block_size(ptr: *mut u8) -> usize {
    if ptr.is_null() {
        return 0;
    }
    // SAFETY: the caller's contract (a live block of this heap, non-null checked above); the
    // function only reads the heap's header of the block.
    unsafe { heap_caps_get_allocated_size(ptr.cast()) }
}

/// The owner's number, written in front of every block (spec 058): a header of 4 bytes, so the
/// block QuickJS gets is 4 bytes in, as aligned as the heap's own blocks (4 bytes, see below). A
/// side table (an address and an owner for each block) would cost 8 bytes or more for each block
/// and a lookup for each allocation and each free; the header costs 4 bytes and none.
const HEADER: usize = 4;

/// One runtime's allocator: PSRAM blocks, counted with their real size (header included), each
/// charged to the recipe that was running when it was allocated (`Owners::current`), refused above
/// `limit` for the runtime or above the recipe's share. The counts are shared with the engine, which
/// reads them after each call (QuickJS's own accounting walks the whole heap, in PSRAM: slow).
pub struct PsramAllocator {
    used: HeldCounter,
    limit: usize,
    refused: Arc<AtomicBool>,
    owners: Arc<Owners>,
}

impl PsramAllocator {
    fn new(limit: usize, refused: Arc<AtomicBool>, used: HeldCounter, owners: Arc<Owners>) -> Self {
        PsramAllocator {
            used,
            limit,
            refused,
            owners,
        }
    }

    fn used(&self) -> usize {
        self.used.load(Ordering::Relaxed)
    }

    fn set_used(&self, bytes: usize) {
        self.used.store(bytes, Ordering::Relaxed);
    }

    /// Records a refusal in the runtime's own flag.
    fn refuse(&self) {
        self.refused.store(true, Ordering::SeqCst);
    }

    /// True when `total` more bytes (header included) fit the runtime and the current recipe's share.
    fn fits(&self, total: usize) -> bool {
        self.used().saturating_add(total) <= self.limit
            && self.owners.fits(self.owners.current(), total)
    }

    /// A block the heap just gave (null checked by the caller): the owner is written in its header,
    /// its real size is charged to the owner and the runtime. The pointer QuickJS gets.
    ///
    /// # Safety
    ///
    /// `base` is a live non-null block of at least `HEADER` bytes, from the heap_caps functions.
    #[allow(unsafe_code)]
    unsafe fn charge(&self, base: *mut u8) -> *mut u8 {
        let owner = self.owners.current();
        // SAFETY: the caller's contract: `base` is live and holds at least the header.
        unsafe {
            base.cast::<u32>().write(owner as u32);
        }
        // SAFETY: as above.
        let size = unsafe { block_size(base) };
        self.set_used(self.used() + size);
        self.owners.add(owner, size);
        // SAFETY: the block is at least `HEADER` bytes long.
        unsafe { base.add(HEADER) }
    }

    /// Gives back what a block (its header's address) was charged, to the owner it names.
    ///
    /// # Safety
    ///
    /// `base` is the header's address of a live block of this allocator.
    #[allow(unsafe_code)]
    unsafe fn credit(&self, base: *mut u8) -> usize {
        // SAFETY: the caller's contract: the header holds the owner, written by `charge`.
        let owner = unsafe { base.cast::<u32>().read() } as usize;
        // SAFETY: as above, a live block.
        let size = unsafe { block_size(base) };
        self.set_used(self.used().saturating_sub(size));
        self.owners.sub(owner, size);
        size
    }
}

// SAFETY: every block comes from `heap_caps_malloc`/`heap_caps_calloc`/`heap_caps_realloc` and goes
// back through `free`, which ESP-IDF's heap accepts for any of them; the pointer QuickJS holds is
// `HEADER` bytes into the block, and every function below gives the heap back the block's own
// address; those return null or a block of at least the size asked plus the header; `usable_size`
// is the heap's own size of the block less the header, which is the memory available after it.
// Alignment: `heap_caps_malloc` aligns to 4 bytes, not the 8 of QuickJS's 64-bit values (its NaN
// boxing, on for 32-bit builds, makes a `JSValue` a `uint64_t`); harmless on Xtensa: it has no
// 64-bit load or store instruction, the compiler reads and writes such a value as two 32-bit
// accesses, which need 4-byte alignment only; a header of 4 bytes keeps exactly that guarantee.
// (`heap_caps_aligned_alloc` has no `realloc` twin: moving to it would copy every grown block by
// hand, for nothing.)
#[allow(unsafe_code)]
unsafe impl Allocator for PsramAllocator {
    fn alloc(&mut self, size: usize) -> *mut u8 {
        let total = size.saturating_add(HEADER);
        if !self.fits(total) {
            self.refuse();
            return std::ptr::null_mut();
        }
        // SAFETY: plain allocation call; the result is checked for null before use.
        let base = unsafe { heap_caps_malloc(total, CAPS) }.cast::<u8>();
        if base.is_null() {
            self.refuse();
            return base;
        }
        // SAFETY: `base` is the live non-null block `heap_caps_malloc` just returned.
        unsafe { self.charge(base) }
    }

    fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
        let total = count.saturating_mul(size).saturating_add(HEADER);
        if !self.fits(total) {
            self.refuse();
            return std::ptr::null_mut();
        }
        // SAFETY: plain allocation call; the result is checked for null before use. The header's
        // bytes are zeroed too, and written by `charge`.
        let base = unsafe { heap_caps_calloc(1, total, CAPS) }.cast::<u8>();
        if base.is_null() {
            self.refuse();
            return base;
        }
        // SAFETY: `base` is the live non-null block `heap_caps_calloc` just returned.
        unsafe { self.charge(base) }
    }

    unsafe fn dealloc(&mut self, ptr: *mut u8) {
        if ptr.is_null() {
            return;
        }
        // SAFETY: the trait's contract: `ptr` is a live block of this allocator, `HEADER` bytes
        // after the heap's block.
        let base = unsafe { ptr.sub(HEADER) };
        // SAFETY: `base` is that live block.
        unsafe { self.credit(base) };
        // SAFETY: freed once, with the address the heap gave.
        unsafe { free(base.cast()) };
    }

    unsafe fn realloc(&mut self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        if ptr.is_null() {
            return self.alloc(new_size);
        }
        // SAFETY: the trait's contract: `ptr` is a live block of this allocator.
        let base = unsafe { ptr.sub(HEADER) };
        // SAFETY: `base` is that live block.
        let old = unsafe { block_size(base) };
        let total = new_size.saturating_add(HEADER);
        // SAFETY: `base` is a live block with its header.
        let owner = unsafe { base.cast::<u32>().read() } as usize;
        if total > old {
            // A block keeps the owner that allocated it, whoever grows it (a table of the runtime
            // grown in another recipe's call stays the first one's): the growth is charged to that
            // owner, and refused against its share only while it is the recipe that runs.
            let fits = self.used().saturating_sub(old).saturating_add(total) <= self.limit
                && (owner != self.owners.current()
                    || self.owners.fits(owner, total.saturating_sub(old)));
            if !fits {
                // The old block stays as it is, as `realloc` does when it fails.
                self.refuse();
                return std::ptr::null_mut();
            }
        }
        // SAFETY: `base` is a block of this allocator; on a null result the old block is
        // untouched, which is handled below.
        let next = unsafe { heap_caps_realloc(base.cast(), total, CAPS) }.cast::<u8>();
        if next.is_null() {
            self.refuse();
            return next;
        }
        // The heap kept the header's bytes: the owner stays, and is charged the new size.
        // SAFETY: `next` is the live block `heap_caps_realloc` returned.
        let size = unsafe { block_size(next) };
        self.set_used(self.used().saturating_sub(old) + size);
        self.owners.sub(owner, old);
        self.owners.add(owner, size);
        // SAFETY: the block is at least `HEADER` bytes long.
        unsafe { next.add(HEADER) }
    }

    unsafe fn usable_size(ptr: *mut u8) -> usize {
        // SAFETY: the trait's contract: `ptr` is a live block of an allocator of this kind, after
        // its header.
        unsafe { block_size(ptr.sub(HEADER)) }.saturating_sub(HEADER)
    }
}

/// The firmware's runtimes: QuickJS over `PsramAllocator`, each with its own refusal flag.
pub struct EspRuntimes;

impl ScriptRuntimes for EspRuntimes {
    fn new_runtime(&self) -> Result<NewRuntime, String> {
        let refused = Arc::new(AtomicBool::new(false));
        let held: HeldCounter = Arc::new(AtomicUsize::new(0));
        let owners = Owners::new(SCRIPT_MEMORY_LIMIT);
        let runtime = Runtime::new_with_alloc(PsramAllocator::new(
            SHARED_MEMORY_LIMIT,
            Arc::clone(&refused),
            Arc::clone(&held),
            Arc::clone(&owners),
        ))
        .map_err(|e| e.to_string())?;
        Ok(NewRuntime {
            runtime,
            refused: Some(refused),
            held: Some(held),
            owners: Some(owners),
        })
    }

    fn memory_limit(&self) -> usize {
        SHARED_MEMORY_LIMIT
    }

    /// QuickJS holds no limit of its own: its count and the allocator's differ by the blocks'
    /// headers, and a request QuickJS refused itself would never reach the allocator, so the flag
    /// would stay unset. The allocator is the one that refuses, and says so.
    fn quickjs_limit(&self) -> usize {
        0
    }
}

/// The runtimes of the engine study (spec 057, the QEMU image only): the same allocator with a
/// limit that holds several recipes in one runtime (the layouts the study measures); never the
/// engine's own, so no recipe is ever held to it.
#[cfg(feature = "sim")]
pub struct StudyRuntimes;

#[cfg(feature = "sim")]
impl ScriptRuntimes for StudyRuntimes {
    fn new_runtime(&self) -> Result<NewRuntime, String> {
        let refused = Arc::new(AtomicBool::new(false));
        let held: HeldCounter = Arc::new(AtomicUsize::new(0));
        let runtime = Runtime::new_with_alloc(PsramAllocator::new(
            1536 * 1024,
            Arc::clone(&refused),
            Arc::clone(&held),
            Owners::new(1536 * 1024),
        ))
        .map_err(|e| e.to_string())?;
        Ok(NewRuntime {
            runtime,
            refused: Some(refused),
            held: Some(held),
            owners: None,
        })
    }

    fn quickjs_limit(&self) -> usize {
        0
    }
}
