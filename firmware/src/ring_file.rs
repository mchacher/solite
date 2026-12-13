//! The history ring file of the data partition (spec 116, D145): `history.ring`, one file of
//! `FILE_BYTES` bytes written in place, whole 4 KB sectors aligned on the file's clusters
//! (`allocation_unit_size` 0), once an hour. Like the slot files (`slot_files.rs`) it is a
//! `std::fs::File` kept open for the run and never synced: a write of whole aligned sectors goes
//! straight to the partition and never touches the directory or the allocation table. The core
//! owns the format and every decision; this file gives it a medium.
//!
//! The file is made once, extended by a seek past its end (no data written, so the making takes
//! milliseconds, never the stop's 15 s wait for the saver), synced and closed, then opened read
//! and write. It is never remade for an I/O error: a handle that failed is
//! dropped and the file opened again at the next call (FatFS refuses every later operation on a
//! handle that hit a disk error); only a missing file or the core's `make` flag creates it.
//!
//! Lock order, as for the slot files: `STATE` may be held while the core's closures run nowhere
//! (each call is plain I/O), and the one path that runs under the home lock (the factory reset's
//! `remove`) never waits for `STATE`: when a call holds it the removal is left pending and the
//! holder honours it when it is done.
//!
//! Every flash call of this file is reached through `storage.rs`, which starts each with
//! `flash_allowed()`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Instant;

use solite_core::engine::{HISTORY_RING_FILE, RING_MISSING};
use solite_core::history::ring::{MAX_RING_READ_BYTES, SECTOR};

use crate::storage::{BASE, counted};

/// Feeds the calling thread's task watchdog (the radio image has one; nothing elsewhere).
fn feed_watchdog() {
    #[cfg(feature = "radio")]
    crate::supervisor::feed();
}

struct Ring {
    /// The open handle; `None` until the first call that needs it, and after a failed call.
    file: Option<File>,
}

static STATE: Mutex<Ring> = Mutex::new(Ring { file: None });
/// A removal asked while `STATE` was held, to honour when it is released.
static PENDING_REMOVE: AtomicBool = AtomicBool::new(false);

fn path() -> PathBuf {
    PathBuf::from(BASE).join(HISTORY_RING_FILE)
}

fn lock() -> MutexGuard<'static, Ring> {
    // The target aborts on a panic: a poisoned lock is never seen, but never a second panic.
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Removes the file now when a removal is pending (the handle is closed first).
fn honour_pending(ring: &mut Ring) {
    if !PENDING_REMOVE.swap(false, Ordering::SeqCst) {
        return;
    }
    ring.file = None;
    if let Err(e) = remove_file() {
        log::warn!("history: pending removal failed: {e}");
        PENDING_REMOVE.store(true, Ordering::SeqCst);
    }
}

fn remove_file() -> Result<(), String> {
    match counted(fs::remove_file(path())) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{HISTORY_RING_FILE}: cannot remove it: {e}")),
    }
}

/// The size of the file; `None` when it is missing.
pub fn size() -> Result<Option<u64>, String> {
    let mut ring = lock();
    honour_pending(&mut ring);
    drop(ring);
    match fs::metadata(path()) {
        Ok(meta) => Ok(Some(meta.len())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{HISTORY_RING_FILE}: {e}")),
    }
}

/// Makes the file: created empty, then extended to `bytes` by a seek past its end, synced and
/// closed. No data is written: ESP-IDF's `lseek` (`vfs_fat_lseek`, `f_lseek` in write mode)
/// stretches the file's cluster chain and its size and writes none of its sectors (its
/// `ftruncate`, by contrast, writes zeros: `f_write_zero_mem`, which took tens of seconds on the
/// saver's thread). The sectors read as whatever the partition held: the core's file id and CRCs
/// make such a sector no data (spec 116 R2.2), and writes the whole sectors only. The size is
/// checked after the seek (a disk full clips it without an error from `lseek`). A failed make
/// removes what it made.
fn make(bytes: u64) -> Result<(), String> {
    let started = Instant::now();
    let written = (|| -> io::Result<()> {
        let mut file = File::create(path())?;
        feed_watchdog();
        file.seek(SeekFrom::Start(bytes))?;
        if file.metadata()?.len() != bytes {
            return Err(io::Error::other(
                "the file could not be extended to its size",
            ));
        }
        feed_watchdog();
        file.sync_all()
    })();
    counted(());
    written
        .map(|()| {
            log::info!(
                "history: {HISTORY_RING_FILE} made in {} ms",
                started.elapsed().as_millis()
            );
        })
        .map_err(|e| {
            let _ = fs::remove_file(path());
            format!("{HISTORY_RING_FILE}: cannot make it: {e}")
        })
}

fn open() -> Result<Option<File>, String> {
    match OpenOptions::new().read(true).write(true).open(path()) {
        Ok(file) => Ok(Some(file)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{HISTORY_RING_FILE}: cannot open it: {e}")),
    }
}

/// Runs `job` on the open handle, opening it first; `None` when the file is missing. The handle is
/// dropped when the job failed, so that the next call opens it again.
fn with_file<T>(
    ring: &mut Ring,
    job: impl FnOnce(&mut File) -> io::Result<T>,
) -> Result<Option<T>, String> {
    if ring.file.is_none() {
        ring.file = open()?;
    }
    let Some(file) = ring.file.as_mut() else {
        return Ok(None);
    };
    match job(file) {
        Ok(value) => Ok(Some(value)),
        Err(e) => {
            ring.file = None;
            Err(format!("{HISTORY_RING_FILE}: {e}"))
        }
    }
}

/// The bytes of the ranges, concatenated; `None` when the file is missing.
pub fn read(ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String> {
    let total: u64 = ranges.iter().map(|&(_, length)| u64::from(length)).sum();
    if total > MAX_RING_READ_BYTES as u64 {
        return Err(format!("{HISTORY_RING_FILE}: {total} bytes in one read"));
    }
    let mut ring = lock();
    honour_pending(&mut ring);
    let result = with_file(&mut ring, |file| {
        let mut out = Vec::with_capacity(total as usize);
        for &(offset, length) in ranges {
            let start = out.len();
            out.resize(start + length as usize, 0);
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(&mut out[start..])?;
        }
        Ok(out)
    });
    honour_pending(&mut ring);
    result
}

/// Writes whole sectors in order; `make` makes the file first (refused when it exists).
pub fn write(size: u64, sectors: &[(u64, &[u8])], make_it: bool) -> Result<(), String> {
    for &(offset, bytes) in sectors {
        if bytes.len() != SECTOR || offset % SECTOR as u64 != 0 || offset + SECTOR as u64 > size {
            return Err(format!(
                "{HISTORY_RING_FILE}: not a whole sector at {offset}"
            ));
        }
    }
    let mut ring = lock();
    honour_pending(&mut ring);
    if make_it {
        if path().exists() {
            return Err(format!("{HISTORY_RING_FILE}: already there"));
        }
        ring.file = None;
        make(size)?;
    }
    let result = with_file(&mut ring, |file| {
        for &(offset, bytes) in sectors {
            file.seek(SeekFrom::Start(offset))?;
            file.write_all(bytes)?;
        }
        Ok(())
    });
    counted(());
    honour_pending(&mut ring);
    match result? {
        Some(()) => Ok(()),
        None => Err(RING_MISSING.to_string()),
    }
}

/// Removes the file (the factory reset, under the home lock): never waits for a call in progress,
/// which honours the removal when it is done.
pub fn remove() -> Result<(), String> {
    match STATE.try_lock() {
        Ok(mut ring) => {
            ring.file = None;
            remove_file()
        }
        Err(TryLockError::Poisoned(poisoned)) => {
            let mut ring = poisoned.into_inner();
            ring.file = None;
            remove_file()
        }
        Err(TryLockError::WouldBlock) => {
            PENDING_REMOVE.store(true, Ordering::SeqCst);
            Ok(())
        }
    }
}
