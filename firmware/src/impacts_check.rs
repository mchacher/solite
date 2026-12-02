//! The impacts' storage check of the image QEMU runs (feature `sim`, D128): the storage the modes'
//! impacts, the dashboard's widgets and the accounts go through on the box (`JobStorage`, spec
//! 071) is called `CALLS` times, as a day of dashboard loads and zone pages would, and the
//! internal RAM's free figure is read before and after. A thread started and joined for each call
//! lost 160 to 176 bytes of internal RAM for good (Rust's thread record, which ESP-IDF's thread
//! cleanup frees the handle of before Rust's last step drops it): 200 calls lost 35,224 bytes
//! (QEMU, 2026-12-02); on the permanent `impacts` thread they lose none. The
//! line `impacts check: <n> calls, internal <before> -> <after> bytes free, <lost> lost` is read
//! by `scripts/qemu.sh`, which fails above `IMPACTS_LOST_LIMIT` bytes lost.

use solite_core::engine::Storage;

use crate::storage::{self, JobStorage};

/// The calls measured: about two days of a box's dashboard loads and zone pages.
const CALLS: usize = 200;

/// The file the check writes once, reads `CALLS` times and removes: never one of the engine's.
const FILE: &str = "impacts-check.json";

/// Runs the check and logs its line.
pub fn run() {
    if !storage::start_impacts_thread() {
        log::error!("impacts check: the impacts thread did not start");
        return;
    }
    let storage = JobStorage;
    // One write, so the thread's stack figure covers the deepest call, then one read: whatever the
    // first calls set up for good (the file system's caches) is in place before the count.
    let mut once = Some(r#"{"check":true}"#.to_string());
    if let Err(e) = storage.write(FILE, &mut || Ok(once.take())) {
        log::error!("impacts check: {e}");
        return;
    }
    if let Err(e) = storage.read(FILE) {
        log::error!("impacts check: {e}");
        return;
    }
    let before = crate::memory::read().internal_free;
    for _ in 0..CALLS {
        match storage.read(FILE) {
            Ok(Some(_)) => {}
            Ok(None) => {
                log::error!("impacts check: {FILE} is missing");
                return;
            }
            Err(e) => {
                log::error!("impacts check: {e}");
                return;
            }
        }
    }
    let after = crate::memory::read().internal_free;
    if let Err(e) = storage.remove(FILE) {
        log::warn!("impacts check: {e}");
    }
    log::info!(
        "impacts check: {CALLS} calls, internal {before} -> {after} bytes free, {} lost",
        before.saturating_sub(after)
    );
}
