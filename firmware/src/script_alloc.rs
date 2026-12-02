//! The allocator of the script recipes' QuickJS runtimes (feature `scripts`, spec 041 R3.4, D74)
//! and the firmware's `ScriptRuntimes`: every QuickJS block goes to PSRAM (`heap_caps_*` with
//! `MALLOC_CAP_SPIRAM`), where ESP-IDF's default `malloc` would keep every block of 512 bytes or less
//! (`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL`) in the internal RAM, the tight resource.
//!
//! ESP-IDF's libc has no `malloc_usable_size`, so QuickJS's own accounting (what its memory limit
//! counts) would see every block as 0 bytes: the allocator reports `heap_caps_get_allocated_size`,
//! the size the heap really gave. QuickJS is given no limit of its own (`quickjs_limit` is 0): the
//! allocator holds the engine's one runtime to `SHARED_MEMORY_LIMIT` (the instances' books, which
//! the core charges to the owners, are inside it) and each recipe to its share
//! (`SCRIPT_MEMORY_LIMIT`) itself, and every refusal, whether the
//! script caught the out-of-memory error or not, sets the runtime's own flag (one per runtime),
//! which the engine reads after each call and clears before each call and each load (R3.5).
//!
//! The owner of each block (spec 098): every block QuickJS asks of this allocator begins with
//! QuickJS's own 8-byte `JSMallocBlockHeader`, whose first three bytes the vendored build leaves
//! to the allocator (`vendor/rquickjs-sys/SOLITE.md`: QuickJS never reads nor writes them with
//! its small-object arena off, and the `JSRuntime` block has the header too). The owner's number
//! (24 bits, little-endian) is written there: the block QuickJS gets is the heap's own block, with
//! no prefix of ours. A block is counted for what the heap really holds, its allocated size and
//! the heap's own header, `HEAP_BLOCK_OVERHEAD`.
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

/// What the heap holds for a block beyond the size `heap_caps_get_allocated_size` reports: its own
/// block header (the allocator is ESP-IDF's TLSF: a size word in front of each block). Measured in
/// QEMU at spec 098's plan step 1: the PSRAM free drop of a next context of the shim, 41,180 B,
/// less what the allocator counted, 39,228 B, over its 488 blocks, is 4.0 bytes a block (a multiple
/// of 4, at least 4). QEMU's engine study checks the count against the drop at each run
/// (`engine study: next context heap drop`).
pub const HEAP_BLOCK_OVERHEAD: usize = 4;

/// The bytes of a block's start the owner's number takes (24 bits).
const OWNER_BYTES: usize = 3;

/// Blocks freed under an owner nobody was ever given (a corrupt header): counted for the QEMU
/// phase, which fails when there is one. Legitimate frees (the runtime's own blocks, a block that
/// outlived its recipe) are not counted.
static FOREIGN_OWNER_FREES: AtomicUsize = AtomicUsize::new(0);

/// How many blocks were freed under an owner nobody was ever given.
#[cfg(feature = "sim")]
pub fn foreign_owner_frees() -> usize {
    FOREIGN_OWNER_FREES.load(Ordering::Relaxed)
}

/// One runtime's allocator: PSRAM blocks, counted with their real size and the heap's header, each
/// charged to the recipe that was running when it was allocated (`Owners::current`), refused above
/// `limit` for the runtime (the books of the instances counted in it) or above the recipe's share
/// (its books counted in it). The counts are shared with the engine, which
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

    /// True when `total` more bytes (the heap's header included) fit the runtime, the books of the
    /// instances counted, and the current recipe's share.
    fn fits(&self, total: usize) -> bool {
        self.owners.runtime_fits(self.used(), total, self.limit)
            && self.owners.fits(self.owners.current(), total)
    }

    /// A block the heap just gave (null checked by the caller): the owner is written in the first
    /// three bytes of QuickJS's header, its real size is charged to the owner and the runtime.
    ///
    /// # Safety
    ///
    /// `base` is a live non-null block of at least `OWNER_BYTES` bytes, from the heap_caps
    /// functions (QuickJS asks for at least its 8-byte header).
    #[allow(unsafe_code)]
    unsafe fn charge(&self, base: *mut u8) {
        let owner = self.owners.current();
        let bytes = (owner as u32).to_le_bytes();
        // SAFETY: the caller's contract: `base` is live and holds at least three bytes; they are
        // written one by one (the fourth byte of the header is QuickJS's own bitfield).
        unsafe {
            for (i, byte) in bytes.iter().take(OWNER_BYTES).enumerate() {
                base.add(i).write(*byte);
            }
        }
        // SAFETY: as above.
        let size = unsafe { block_size(base) } + HEAP_BLOCK_OVERHEAD;
        self.set_used(self.used() + size);
        self.owners.add(owner, size);
    }

    /// The owner a block names.
    ///
    /// # Safety
    ///
    /// `base` is a live block of this allocator, whose first three bytes `charge` wrote.
    #[allow(unsafe_code)]
    unsafe fn owner_of(base: *const u8) -> usize {
        // SAFETY: the caller's contract: three readable bytes.
        let (a, b, c) = unsafe { (base.read(), base.add(1).read(), base.add(2).read()) };
        usize::from(a) | (usize::from(b) << 8) | (usize::from(c) << 16)
    }

    /// Gives back what a block was charged, to the owner it names.
    ///
    /// # Safety
    ///
    /// `base` is a live block of this allocator.
    #[allow(unsafe_code)]
    unsafe fn credit(&self, base: *mut u8) -> usize {
        // SAFETY: the caller's contract: the first bytes hold the owner, written by `charge`.
        let owner = unsafe { Self::owner_of(base) };
        if self.owners.never_claimed(owner) {
            FOREIGN_OWNER_FREES.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: as above, a live block.
        let size = unsafe { block_size(base) } + HEAP_BLOCK_OVERHEAD;
        self.set_used(self.used().saturating_sub(size));
        self.owners.sub(owner, size);
        size
    }
}

// SAFETY: every block comes from `heap_caps_malloc`/`heap_caps_calloc`/`heap_caps_realloc` and goes
// back through `free`, which ESP-IDF's heap accepts for any of them; the pointer QuickJS holds is
// the heap's own block (the owner lives in its first three bytes, QuickJS's header, with no prefix
// of ours), and every function below gives the heap back that same address; those return null or
// a block of at least the size asked; `usable_size` is the heap's own size of the block, which is
// the memory available in it (QuickJS takes its own header off).
// Alignment: `heap_caps_malloc` aligns to 4 bytes, not the 8 of QuickJS's 64-bit values (its NaN
// boxing, on for 32-bit builds, makes a `JSValue` a `uint64_t`); harmless on Xtensa: it has no
// 64-bit load or store instruction, the compiler reads and writes such a value as two 32-bit
// accesses, which need 4-byte alignment only; the heap's own blocks keep exactly that guarantee.
// (`heap_caps_aligned_alloc` has no `realloc` twin: moving to it would copy every grown block by
// hand, for nothing.)
#[allow(unsafe_code)]
unsafe impl Allocator for PsramAllocator {
    fn alloc(&mut self, size: usize) -> *mut u8 {
        let total = size.saturating_add(HEAP_BLOCK_OVERHEAD);
        if !self.fits(total) {
            self.refuse();
            return std::ptr::null_mut();
        }
        // SAFETY: plain allocation call; the result is checked for null before use.
        let base = unsafe { heap_caps_malloc(size, CAPS) }.cast::<u8>();
        if base.is_null() {
            self.refuse();
            return base;
        }
        // SAFETY: `base` is the live non-null block `heap_caps_malloc` just returned; QuickJS asks
        // for blocks of at least its 8-byte header.
        unsafe { self.charge(base) };
        base
    }

    fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
        let bytes = count.saturating_mul(size);
        let total = bytes.saturating_add(HEAP_BLOCK_OVERHEAD);
        if !self.fits(total) {
            self.refuse();
            return std::ptr::null_mut();
        }
        // SAFETY: plain allocation call; the result is checked for null before use. The owner's
        // bytes are zeroed too, and written by `charge`.
        let base = unsafe { heap_caps_calloc(1, bytes, CAPS) }.cast::<u8>();
        if base.is_null() {
            self.refuse();
            return base;
        }
        // SAFETY: `base` is the live non-null block `heap_caps_calloc` just returned.
        unsafe { self.charge(base) };
        base
    }

    unsafe fn dealloc(&mut self, ptr: *mut u8) {
        if ptr.is_null() {
            return;
        }
        // SAFETY: the trait's contract: `ptr` is a live block of this allocator, the heap's block.
        unsafe { self.credit(ptr) };
        // SAFETY: freed once, with the address the heap gave.
        unsafe { free(ptr.cast()) };
    }

    unsafe fn realloc(&mut self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        if ptr.is_null() {
            return self.alloc(new_size);
        }
        // SAFETY: the trait's contract: `ptr` is a live block of this allocator.
        let old = unsafe { block_size(ptr) } + HEAP_BLOCK_OVERHEAD;
        let total = new_size.saturating_add(HEAP_BLOCK_OVERHEAD);
        // SAFETY: `ptr` is a live block with the owner in its first bytes.
        let owner = unsafe { Self::owner_of(ptr) };
        if total > old {
            // A block keeps the owner that allocated it, whoever grows it (a table of the runtime
            // grown in another recipe's call stays the first one's): the growth is charged to that
            // owner, and refused against its share only while it is the recipe that runs.
            let fits = self
                .owners
                .runtime_fits(self.used().saturating_sub(old), total, self.limit)
                && (owner != self.owners.current()
                    || self.owners.fits(owner, total.saturating_sub(old)));
            if !fits {
                // The old block stays as it is, as `realloc` does when it fails.
                self.refuse();
                return std::ptr::null_mut();
            }
        }
        // SAFETY: `ptr` is a block of this allocator; on a null result the old block is
        // untouched, which is handled below.
        let next = unsafe { heap_caps_realloc(ptr.cast(), new_size, CAPS) }.cast::<u8>();
        if next.is_null() {
            self.refuse();
            return next;
        }
        // The heap kept the block's first bytes: the owner stays, and is charged the new size.
        // SAFETY: `next` is the live block `heap_caps_realloc` returned.
        let size = unsafe { block_size(next) } + HEAP_BLOCK_OVERHEAD;
        self.set_used(self.used().saturating_sub(old) + size);
        self.owners.sub(owner, old);
        self.owners.add(owner, size);
        next
    }

    unsafe fn usable_size(ptr: *mut u8) -> usize {
        // SAFETY: the trait's contract: `ptr` is a live block of an allocator of this kind, the
        // heap's block.
        unsafe { block_size(ptr) }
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
