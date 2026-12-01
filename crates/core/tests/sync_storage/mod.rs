//! The engine's files in memory, shareable between threads (spec 083): the box's `saver` thread
//! writes while the engine's loop runs. Each write can take a set time and tells a channel when it
//! starts; failures on demand.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use solite_core::engine::Storage;

#[derive(Default)]
struct Inner {
    files: Mutex<BTreeMap<String, String>>,
    attempts: AtomicUsize,
    finished: AtomicUsize,
    fail_writes: AtomicBool,
    delay_ms: AtomicU64,
    started: Mutex<Option<Sender<String>>>,
}

/// A `Storage` that clones share: `Send + Sync`, unlike `MemStorage`.
#[derive(Default, Clone)]
pub struct SyncStorage(Arc<Inner>);

impl SyncStorage {
    /// Every write waits this long before it reads its content.
    pub fn set_delay(&self, delay: Duration) {
        let ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        self.0.delay_ms.store(ms, Ordering::SeqCst);
    }

    pub fn set_fail(&self, fail: bool) {
        self.0.fail_writes.store(fail, Ordering::SeqCst);
    }

    /// The name of each file is sent to `to` as its write starts.
    pub fn notify(&self, to: Sender<String>) {
        *self.0.started.lock().unwrap() = Some(to);
    }

    /// Writes attempted, failed ones included.
    pub fn attempts(&self) -> usize {
        self.0.attempts.load(Ordering::SeqCst)
    }

    /// Writes that ended, succeeded or not.
    pub fn finished(&self) -> usize {
        self.0.finished.load(Ordering::SeqCst)
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.0.files.lock().unwrap().get(name).cloned()
    }

    pub fn names(&self) -> Vec<String> {
        self.0.files.lock().unwrap().keys().cloned().collect()
    }
}

impl Storage for SyncStorage {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.text(name))
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> io::Result<Option<String>>,
    ) -> Result<(), String> {
        self.0.attempts.fetch_add(1, Ordering::SeqCst);
        if let Some(to) = self.0.started.lock().unwrap().as_ref() {
            let _ = to.send(name.to_string());
        }
        std::thread::sleep(Duration::from_millis(
            self.0.delay_ms.load(Ordering::SeqCst),
        ));
        let what = name.trim_end_matches(".json");
        let mut text = String::new();
        let mut result = Ok(());
        loop {
            match next() {
                Ok(Some(chunk)) => text.push_str(&chunk),
                Ok(None) => break,
                Err(e) => {
                    result = Err(format!("{what}: cannot write: {e}"));
                    break;
                }
            }
        }
        if result.is_ok() && self.0.fail_writes.load(Ordering::SeqCst) {
            result = Err(format!("{what}: memory://{name}: cannot write: full"));
        }
        if result.is_ok() {
            self.0.files.lock().unwrap().insert(name.to_string(), text);
        }
        self.0.finished.fetch_add(1, Ordering::SeqCst);
        result
    }

    fn locate(&self, name: &str) -> String {
        format!("memory://{name}")
    }
}
