//! What the supervisor's watch reads (spec 081 R2): for each long-lived thread, a count of the
//! jobs it finished (its beat) and a count of the callers waiting for it. The core's `Watch`
//! decides from them; this file only holds the numbers. Plain atomics, a fixed handful: nothing
//! here grows.
//!
//! With the feature `watch-hooks` (a test build, never a release one), a hang flag per watched
//! thread lets `POST /api/v1/test/hang/<thread>` park it, to prove the watch on the box.

use std::sync::atomic::{AtomicU32, Ordering};
#[cfg(feature = "watch-hooks")]
use std::time::Duration;

use solite_core::supervisor::{Snapshot, Watched};

/// Index of a watched thread in the tables below: `Script`, `Recipe`, `Live`, `Workers`, the
/// order of `Watch::check`. `Server` has no table: the health call watches it.
fn index(watched: Watched) -> Option<usize> {
    match watched {
        Watched::Script => Some(0),
        Watched::Recipe => Some(1),
        Watched::Live => Some(2),
        Watched::Workers => Some(3),
        Watched::Server => None,
    }
}

/// Jobs finished (turns made) by each thread; wraps, which the watch tolerates.
static BEATS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
/// Callers waiting for the script and recipe threads (the workers' and the live thread's are read
/// where they live: the core's slots, the sessions).
static WAITING: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// Says that `watched` finished a job or made a turn.
pub fn beat(watched: Watched) {
    if let Some(i) = index(watched) {
        BEATS[i].fetch_add(1, Ordering::Relaxed);
    }
}

/// A caller waiting for the `script` or `recipe` thread, counted from before it takes the
/// thread's lock until its answer came or its send failed (the drop).
#[must_use = "the caller counts as waiting only while this guard lives"]
pub struct Waiting(usize);

/// Counts a caller as waiting for `watched` (`Script` or `Recipe`; another thread counts nothing).
pub fn waiting(watched: Watched) -> Waiting {
    let slot = index(watched).filter(|i| *i < WAITING.len());
    if let Some(i) = slot {
        WAITING[i].fetch_add(1, Ordering::SeqCst);
    }
    Waiting(slot.unwrap_or(usize::MAX))
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(cell) = WAITING.get(self.0) {
            // Saturating, in case a count is ever read before its increment is seen.
            let _ = cell.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                Some(n.saturating_sub(1))
            });
        }
    }
}

/// The four snapshots the watch takes each second, in its order.
pub fn snapshot() -> [Snapshot; 4] {
    let beats = |i: usize| BEATS[i].load(Ordering::Relaxed);
    let waiting = |i: usize| WAITING[i].load(Ordering::SeqCst);
    [
        Snapshot {
            beats: beats(0),
            waiting: waiting(0),
        },
        Snapshot {
            beats: beats(1),
            waiting: waiting(1),
        },
        Snapshot {
            beats: beats(2),
            waiting: crate::live_ws::clients(),
        },
        Snapshot {
            beats: beats(3),
            waiting: crate::http_server::workers_taken(),
        },
    ]
}

#[cfg(feature = "watch-hooks")]
static HANG: [std::sync::atomic::AtomicBool; 5] =
    [const { std::sync::atomic::AtomicBool::new(false) }; 5];

/// The test hook: `watched` hangs at its next job (the server: its health call goes to a closed
/// port). Only the build with `watch-hooks` has it.
#[cfg(feature = "watch-hooks")]
pub fn hang(watched: Watched) {
    let slot = index(watched).unwrap_or(4);
    HANG[slot].store(true, Ordering::SeqCst);
}

/// True when the hook asked `watched` to hang.
#[cfg(feature = "watch-hooks")]
pub fn hung(watched: Watched) -> bool {
    HANG[index(watched).unwrap_or(4)].load(Ordering::SeqCst)
}

/// Without the hook nothing is ever asked to hang.
#[cfg(not(feature = "watch-hooks"))]
pub fn hung(_watched: Watched) -> bool {
    false
}

/// Parks the calling thread for good when the hook asked `watched` to hang (it never returns
/// then); does nothing otherwise, and always in a build without `watch-hooks`.
pub fn park_if_hung(watched: Watched) {
    #[cfg(feature = "watch-hooks")]
    if hung(watched) {
        log::warn!("watch-hooks: {} parks", watched.name());
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
    #[cfg(not(feature = "watch-hooks"))]
    let _ = watched;
}
