//! The history's ring in memory, for the tests (spec 116): a `Storage` that keeps the ring as
//! bytes, counts the `ring_write` calls (each is a flash write on the box), the sectors they
//! wrote and the bytes each `ring_read` call returned, and fails or tears on demand. It is
//! `Send + Sync` (the home hands it to a route's ticket) and cheap to clone (a shared state).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use solite_core::engine::{RING_MISSING, Storage};
use solite_core::history::ring::{MAX_RING_READ_BYTES, SECTOR};

#[derive(Default)]
struct State {
    ring: Option<Vec<u8>>,
    files: BTreeMap<String, String>,
    /// Offsets of the sectors of each successful `ring_write` call.
    writes: Vec<Vec<u64>>,
    /// Whether each successful call made the file.
    makes: usize,
    /// Bytes returned by each `ring_read` call.
    reads: Vec<usize>,
    removals: usize,
    /// `remove` calls tried, failed ones included.
    remove_attempts: usize,
    /// The next call's piece `.0` is written only up to `.1` bytes (a sector torn by a cut).
    tear: Option<(usize, usize)>,
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    fail_writes: AtomicBool,
    fail_reads: AtomicBool,
    fail_make: AtomicBool,
    fail_removal: AtomicBool,
    /// Free bytes the partition reports; 0: not known.
    free: Mutex<Option<u64>>,
    attempts: AtomicUsize,
    probe: Mutex<Option<Arc<Mutex<solite_core::home::Home>>>>,
    probe_free: AtomicUsize,
    probe_busy: AtomicUsize,
    /// Reads that fail once, then work (a transient I/O error).
    fail_next_read: AtomicBool,
    /// What a making leaves in the sectors it does not write (a file extended without its data
    /// written, as the box does: whatever the partition held); zeros when `None`.
    stale: Mutex<Option<Vec<u8>>>,
    /// Called at the start of every `ring_write`, before the state is taken (a test that acts
    /// while the saver writes).
    on_write: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

#[derive(Clone, Default)]
pub struct RingMem(Arc<Inner>);

impl RingMem {
    pub fn new() -> RingMem {
        RingMem::default()
    }

    /// A deep copy: what a power cut leaves, for a box that starts again.
    pub fn fork(&self) -> RingMem {
        let state = self.0.state.lock().unwrap();
        let copy = RingMem::new();
        {
            let mut other = copy.0.state.lock().unwrap();
            other.ring = state.ring.clone();
            other.files = state.files.clone();
        }
        copy
    }

    pub fn ring(&self) -> Option<Vec<u8>> {
        self.0.state.lock().unwrap().ring.clone()
    }

    pub fn put_ring(&self, bytes: Option<Vec<u8>>) {
        self.0.state.lock().unwrap().ring = bytes;
    }

    /// `ring_write` calls that succeeded.
    pub fn ring_writes(&self) -> usize {
        self.0.state.lock().unwrap().writes.len()
    }

    /// Sectors written by each successful call.
    pub fn sectors(&self) -> Vec<Vec<u64>> {
        self.0.state.lock().unwrap().writes.clone()
    }

    /// Successful calls that made the file.
    pub fn makes(&self) -> usize {
        self.0.state.lock().unwrap().makes
    }

    /// `ring_write` calls tried, failed ones included.
    pub fn attempts(&self) -> usize {
        self.0.attempts.load(Ordering::SeqCst)
    }

    pub fn read_calls(&self) -> Vec<usize> {
        self.0.state.lock().unwrap().reads.clone()
    }

    pub fn clear_reads(&self) {
        self.0.state.lock().unwrap().reads.clear();
    }

    pub fn removals(&self) -> usize {
        self.0.state.lock().unwrap().removals
    }

    pub fn remove_attempts(&self) -> usize {
        self.0.state.lock().unwrap().remove_attempts
    }

    pub fn fail_writes(&self, on: bool) {
        self.0.fail_writes.store(on, Ordering::SeqCst);
    }

    pub fn fail_reads(&self, on: bool) {
        self.0.fail_reads.store(on, Ordering::SeqCst);
    }

    /// The next makings leave `bytes` (the size of the file) in the sectors they do not write.
    pub fn make_over_stale(&self, bytes: Option<Vec<u8>>) {
        *self.0.stale.lock().unwrap() = bytes;
    }

    pub fn fail_make(&self, on: bool) {
        self.0.fail_make.store(on, Ordering::SeqCst);
    }

    pub fn fail_removal(&self, on: bool) {
        self.0.fail_removal.store(on, Ordering::SeqCst);
    }

    pub fn fail_next_read(&self) {
        self.0.fail_next_read.store(true, Ordering::SeqCst);
    }

    pub fn set_free(&self, bytes: Option<u64>) {
        *self.0.free.lock().unwrap() = bytes;
    }

    /// The next `ring_write`'s piece `piece` is torn after `bytes` bytes.
    pub fn tear_next(&self, piece: usize, bytes: usize) {
        self.0.state.lock().unwrap().tear = Some((piece, bytes));
    }

    /// Every `ring_read` asserts that this home's lock is free (a route reads with it let go).
    pub fn probe_home(&self, home: Arc<Mutex<solite_core::home::Home>>) {
        *self.0.probe.lock().unwrap() = Some(home);
    }

    pub fn on_write(&self, hook: impl Fn() + Send + Sync + 'static) {
        *self.0.on_write.lock().unwrap() = Some(Arc::new(hook));
    }

    pub fn clear_probe(&self) {
        *self.0.probe.lock().unwrap() = None;
    }

    pub fn probe_counts(&self) -> (usize, usize) {
        (
            self.0.probe_free.load(Ordering::SeqCst),
            self.0.probe_busy.load(Ordering::SeqCst),
        )
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.0.state.lock().unwrap().files.get(name).cloned()
    }
}

impl Storage for RingMem {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.text(name))
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> io::Result<Option<String>>,
    ) -> Result<(), String> {
        let mut text = String::new();
        while let Some(chunk) = next().map_err(|e| format!("{name}: cannot write: {e}"))? {
            text.push_str(&chunk);
        }
        self.0
            .state
            .lock()
            .unwrap()
            .files
            .insert(name.to_string(), text);
        Ok(())
    }

    fn locate(&self, name: &str) -> String {
        format!("memory://{name}")
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        self.0.state.lock().unwrap().remove_attempts += 1;
        if self.0.fail_removal.load(Ordering::SeqCst) {
            return Err(format!("{name}: cannot remove: boom"));
        }
        let mut state = self.0.state.lock().unwrap();
        state.removals += 1;
        if name == solite_core::engine::HISTORY_RING_FILE {
            state.ring = None;
        } else {
            state.files.remove(name);
        }
        Ok(())
    }

    fn usage(&self) -> Result<(u64, Option<u64>), String> {
        Ok(match *self.0.free.lock().unwrap() {
            Some(free) => (0, Some(free)),
            None => (0, None),
        })
    }

    fn ring_size(&self, _name: &str) -> Result<Option<u64>, String> {
        Ok(self
            .0
            .state
            .lock()
            .unwrap()
            .ring
            .as_ref()
            .map(|r| r.len() as u64))
    }

    fn ring_read(&self, _name: &str, ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String> {
        if let Some(home) = self.0.probe.lock().unwrap().as_ref() {
            if home.try_lock().is_ok() {
                self.0.probe_free.fetch_add(1, Ordering::SeqCst);
            } else {
                self.0.probe_busy.fetch_add(1, Ordering::SeqCst);
            }
        }
        if self.0.fail_reads.load(Ordering::SeqCst)
            || self.0.fail_next_read.swap(false, Ordering::SeqCst)
        {
            return Err("ring: cannot read: boom".to_string());
        }
        let total: usize = ranges.iter().map(|r| r.1 as usize).sum();
        if total > MAX_RING_READ_BYTES {
            return Err(format!("ring: {total} bytes in one call"));
        }
        let mut state = self.0.state.lock().unwrap();
        state.reads.push(total);
        let Some(ring) = state.ring.as_ref() else {
            return Ok(None);
        };
        let mut out = Vec::with_capacity(total);
        for (offset, length) in ranges {
            let (start, end) = (*offset as usize, *offset as usize + *length as usize);
            if end > ring.len() {
                return Err("ring: a range is past the end".to_string());
            }
            out.extend_from_slice(&ring[start..end]);
        }
        Ok(Some(out))
    }

    fn ring_write(
        &self,
        _name: &str,
        size: u64,
        sectors: &[(u64, &[u8])],
        make: bool,
    ) -> Result<(), String> {
        let hook = self.0.on_write.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook();
        }
        self.0.attempts.fetch_add(1, Ordering::SeqCst);
        if self.0.fail_writes.load(Ordering::SeqCst)
            || (make && self.0.fail_make.load(Ordering::SeqCst))
        {
            return Err("ring: cannot write: full".to_string());
        }
        if sectors
            .iter()
            .any(|(o, b)| b.len() != SECTOR || o % SECTOR as u64 != 0)
        {
            return Err("ring: a piece is not a whole aligned sector".to_string());
        }
        let mut state = self.0.state.lock().unwrap();
        if make {
            if state.ring.is_some() {
                return Err("ring: exists".to_string());
            }
            let stale = self.0.stale.lock().unwrap().clone();
            state.ring = Some(stale.unwrap_or_else(|| vec![0; size as usize]));
            state.makes += 1;
        } else if state.ring.is_none() {
            return Err(RING_MISSING.to_string());
        }
        let tear = state.tear.take();
        let ring = state.ring.as_mut().unwrap();
        let mut offsets = Vec::new();
        for (index, (offset, bytes)) in sectors.iter().enumerate() {
            let start = *offset as usize;
            if start + SECTOR > ring.len() {
                return Err("ring: a sector is past the end".to_string());
            }
            let length = match tear {
                Some((piece, bytes)) if piece == index => bytes,
                _ => SECTOR,
            };
            ring[start..start + length].copy_from_slice(&bytes[..length]);
            offsets.push(*offset);
        }
        state.writes.push(offsets);
        Ok(())
    }
}
