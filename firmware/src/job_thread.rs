//! The threads a heavy request runs on (D59, D60): started for the job, their stack in internal
//! RAM, or in PSRAM where the caller says so (`StackPlace`: the `script` and `api` threads, D83),
//! pinned to core 0 with the API workers (a permanent thread says its core and priority:
//! `Placement`, the recipes' `script` thread runs on core 1 below the engine, spec 099), ended
//! with the job. The worker that took the request
//! lends it and waits. A thread started and joined loses 160 to 176 bytes of internal RAM for
//! good on ESP-IDF (D128): a job that runs more than about once a day goes to a permanent thread. An API worker's stack is 12 KB in PSRAM: a job that touches the flash (the
//! backup's) or that needs more stack than a worker has left (the update's signature check) runs
//! here. Each thread logs `<name>: thread stack <n> of <m> bytes never used` at its end.

use std::ffi::CStr;

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use esp_idf_svc::sys::uxTaskGetStackHighWaterMark2;

/// The stack of the thread a backup's export or restore runs on, taken for the job only (spec
/// 035, D59): 10 KB, the worker's size when it was set (12 KB since spec 095), for the same code.
#[cfg(feature = "radio")]
pub const BACKUP_STACK_BYTES: usize = 10 * 1024;

/// The stack of a restore's thread: the export's, and room for the check that reads the home's
/// files with the types a start reads them with (serde's frames), not measured on the box.
#[cfg(feature = "radio")]
pub const RESTORE_STACK_BYTES: usize = 16 * 1024;

/// The stack of the thread an update's installation runs on, taken for the job only (spec 032,
/// D60). The core's whole installation (the header's Ed25519 signature check, which builds two
/// lookup tables of 1280 bytes on the stack, and the streamed SHA-256) uses 9.8 KB of an Xtensa
/// stack, measured in QEMU on 2026-11-25 (a bare thread uses 0.76 KB of it); the box adds the
/// request's frames (the body reader, the answer), which never nest under the signature check.
/// 16 KB leaves about 6 KB (5940 bytes unused in the QEMU run's check, `update_check.rs`), which
/// fails below 2 KB.
#[cfg_attr(not(any(feature = "radio", feature = "sim")), allow(dead_code))]
pub const UPDATE_STACK_BYTES: usize = 16 * 1024;

/// The stack of the thread a release check or pull runs on (`update-check`, `update-pull`; spec
/// 039 R8, D68). By reasoning, to be read on the box: ESP-IDF's `esp-tls` runs mbedTLS in the
/// calling task, and ESP-IDF's HTTPS examples give such a task 8 KB, the handshake (an ECDHE key
/// exchange, a chain check against the bundle) being its deepest part; the installation's Ed25519
/// check takes 9.2 KB (D60) and runs after the handshake returned, never nested in it; 20 KB
/// covers the larger of the two plus the request's frames and a margin. QEMU measures the pull's
/// core part on this size (`update_check.rs`); the handshake's share is read on the box from the
/// `thread stack` line.
#[cfg_attr(not(any(feature = "radio", feature = "sim")), allow(dead_code))]
pub const FETCH_STACK_BYTES: usize = 20 * 1024;

// The core's admission rule counts the recipe job's thread at this size (spec 042 R4.2).
#[cfg(feature = "scripts")]
const _: () = assert!(FETCH_STACK_BYTES == solite_core::recipes::install::FETCH_STACK_BYTES);

/// The calling task's unused stack, in bytes.
#[allow(unsafe_code)]
pub fn stack_unused() -> usize {
    // SAFETY: a null handle means the calling task; only reads its high-water mark.
    unsafe { uxTaskGetStackHighWaterMark2(std::ptr::null_mut()) as usize }
}

/// Where a job thread's stack lives. PSRAM only for a thread that never touches the flash, a read
/// neither (D59: a flash access turns the caches off, and ESP-IDF stops the chip when the caller's
/// stack is in PSRAM; `storage.rs` refuses such a call).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StackPlace {
    Internal,
    /// Only the images with `scripts` make a thread with it (the `script` thread).
    #[cfg_attr(not(feature = "scripts"), allow(dead_code))]
    Psram,
}

/// Where a permanent thread runs (spec 099): its core and its FreeRTOS priority (`None`: ESP-IDF's
/// default for a thread, 5). The jobs' threads are on core 0 at the default priority.
#[derive(Clone, Copy)]
#[cfg_attr(not(any(feature = "radio", feature = "sim")), allow(dead_code))]
pub struct Placement {
    pub core: Core,
    pub priority: Option<u8>,
}

impl Placement {
    /// Core 0, the default priority: where the API workers run.
    #[cfg_attr(
        not(any(feature = "radio", feature = "sim", feature = "power-cut-probe")),
        allow(dead_code)
    )]
    pub const CORE_0: Placement = Placement {
        core: Core::Core0,
        priority: None,
    };
}

/// Runs `job` on a thread named `name` whose stack (`stack_bytes`) is in `place`, on core 0,
/// and waits for it. `Err` when the thread cannot start (no free block of that size there):
/// `job` did not run. `Ok(None)` when `job` panicked.
/// Out of line (spec 095): fat LTO otherwise merges the thread's start and join into the API
/// worker's own frame, which every request then carries on its stack.
#[cfg_attr(not(any(feature = "radio", feature = "sim")), allow(dead_code))]
#[inline(never)]
pub fn run<T: Send>(
    name: &'static CStr,
    stack_bytes: usize,
    place: StackPlace,
    job: impl FnOnce() -> T + Send,
) -> Result<Option<T>, String> {
    let label = name.to_str().unwrap_or("job");
    let configured = ThreadSpawnConfiguration {
        name: Some(name),
        stack_size: stack_bytes,
        pin_to_core: Some(Core::Core0),
        stack_alloc_caps: match place {
            StackPlace::Internal => MallocCap::Internal | MallocCap::Cap8bit,
            StackPlace::Psram => MallocCap::Spiram | MallocCap::Cap8bit,
        },
        ..Default::default()
    }
    .set();
    if let Err(e) = configured {
        return Err(format!("{label}: cannot configure its job thread: {e}"));
    }
    let result = std::thread::scope(|scope| {
        let spawned = std::thread::Builder::new()
            .name(label.into())
            .stack_size(stack_bytes)
            .spawn_scoped(scope, move || {
                let result = job();
                log::info!(
                    "{label}: thread stack {} of {stack_bytes} bytes never used",
                    stack_unused()
                );
                result
            });
        match spawned {
            Ok(handle) => Ok(handle.join().ok()),
            Err(e) => Err(format!("{label}: cannot start its job thread: {e}")),
        }
    });
    // Threads this caller starts later get the default configuration again.
    let _ = ThreadSpawnConfiguration::default().set();
    result
}

/// Runs a closure the caller borrows on a thread named `name` whose stack is in `place`, and
/// waits for it (the `script` step of a recipe job in the image QEMU runs, spec 042). `Err` when
/// the thread cannot start: `job` did not run.
#[cfg(all(feature = "sim", feature = "scripts"))]
#[allow(unsafe_code)]
pub fn run_borrowed(
    name: &'static CStr,
    stack_bytes: usize,
    place: StackPlace,
    job: &mut dyn FnMut(),
) -> Result<Option<()>, String> {
    /// The closure's address, for the thread that runs it.
    struct Call(*mut (dyn FnMut() + 'static));

    // SAFETY: the pointer is used by the one thread `run` starts, which `run` joins before it
    // returns: the borrow the pointer stands for outlives every use of it.
    unsafe impl Send for Call {}

    impl Call {
        /// Calls the closure (a method, so that a closure moves the whole `Call`, not its field).
        #[allow(unsafe_code)]
        fn invoke(self) {
            // SAFETY: see above; the closure is called once, by one thread.
            unsafe { (*self.0)() }
        }
    }

    // SAFETY: only the lifetime of the trait object is erased; `run` joins the thread before the
    // borrow ends.
    let pointer =
        unsafe { std::mem::transmute::<&mut dyn FnMut(), *mut (dyn FnMut() + 'static)>(job) };
    let call = Call(pointer);
    run(name, stack_bytes, place, move || call.invoke())
}

/// Starts `job` on a thread named `name` (stack in `place`, core 0) and does not wait for it
/// (the automatic check, spec 039 R6; the permanent `script`, `recipe`, `impacts` and `health`
/// threads): it logs the same `thread stack` line at its end. `Err`
/// when the thread cannot start: `job` did not run (and is dropped, with what it holds).
#[cfg(any(feature = "radio", feature = "sim", feature = "power-cut-probe"))]
pub fn spawn(
    name: &'static CStr,
    stack_bytes: usize,
    place: StackPlace,
    placement: Placement,
    job: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    let label = name.to_str().unwrap_or("job");
    let mut configuration = ThreadSpawnConfiguration {
        name: Some(name),
        stack_size: stack_bytes,
        pin_to_core: Some(placement.core),
        stack_alloc_caps: match place {
            StackPlace::Internal => MallocCap::Internal | MallocCap::Cap8bit,
            StackPlace::Psram => MallocCap::Spiram | MallocCap::Cap8bit,
        },
        ..Default::default()
    };
    if let Some(priority) = placement.priority {
        configuration.priority = priority;
    }
    let configured = configuration.set();
    if let Err(e) = configured {
        return Err(format!("{label}: cannot configure its job thread: {e}"));
    }
    let spawned = std::thread::Builder::new()
        .name(label.into())
        .stack_size(stack_bytes)
        .spawn(move || {
            job();
            log::info!(
                "{label}: thread stack {} of {stack_bytes} bytes never used",
                stack_unused()
            );
        });
    // Threads this caller starts later get the default configuration again.
    let _ = ThreadSpawnConfiguration::default().set();
    spawned
        .map(|_| ())
        .map_err(|e| format!("{label}: cannot start its job thread: {e}"))
}
