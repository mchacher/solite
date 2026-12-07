//! The slot files of the data partition (spec 089, 096): `state.slots` holds the readings and the
//! recipes' state in two slots each (the core's `engine::slots` owns the format and every
//! decision), `energy.slots` the energy counters' (spec 096), `health.slots` the health days'
//! (spec 112), `probe.slots` the probe's. This file gives the core a medium, a `std::fs::File` kept
//! open and never synced, and keeps the state of each slot file in a `static` behind a mutex.
//!
//! Why never synced nor closed: FatFS updates a file's directory entry only on a sync or a close,
//! and its writes of whole sectors aligned on the file's clusters (`allocation_unit_size` 0: one
//! cluster is one 4 KB sector) go straight to the partition. A save then rewrites data sectors
//! only, never the directory or the allocation table. The file is made once, whole, so it never
//! grows: a handle that is dropped while a slot file is in use would write its directory entry.
//!
//! Lock order: `STATE` may be held while taking the home lock (a streamed save calls the saver's
//! `next()`, which locks the home per chunk), never the reverse. The one path that runs under the
//! home lock (the factory reset's `remove`) therefore never waits for `STATE`: when a save holds
//! it, the removal is left as a pending invalidation that the holder honours once it is done.
//!
//! Every flash call of this file is reached through `storage.rs`, which starts each with
//! `flash_allowed()` (the probe's functions start with it themselves).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Instant;

use solite_core::engine::slots::OldFiles;
use solite_core::engine::{
    ENERGY_REGIONS, ENERGY_SLOTS_FILE, HEALTH_REGIONS, HEALTH_SLOTS_FILE, PROBE_REGIONS,
    PROBE_SLOTS_FILE, Region, SLOT_SECTOR, STATE_REGIONS, STATE_SLOTS_FILE, SlotMedium, Slots,
    complete_name, file_bytes, read_slotted, remove_slotted, save_slotted_from, temporary_name,
};

use crate::storage::{BASE, FatStorage, counted, flash_allowed};

const SECTOR: usize = SLOT_SECTOR as usize;

/// The make feeds the task watchdog every this many sectors (a 4 KB erase can take a second).
const FEED_EVERY_SECTORS: u64 = 4;

/// Feeds the calling thread's task watchdog (the radio image has one; nothing elsewhere).
fn feed_watchdog() {
    #[cfg(feature = "radio")]
    crate::supervisor::feed();
}

/// The slot file's medium: a file kept open for the whole run. Never synced, never dropped while
/// in use (see the module's comment); the core hands it whole sectors at sector-aligned offsets.
struct FatMedium {
    file: File,
    /// Set when a read or a write of the file failed: FatFS then refuses every later operation on
    /// this handle, which must be reopened. Other errors (a cap refusal, a failed removal of an
    /// old file) leave the handle good.
    failed: bool,
}

impl FatMedium {
    fn new(file: File) -> Self {
        FatMedium {
            file,
            failed: false,
        }
    }
}

impl SlotMedium for FatMedium {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let result = self
            .file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| self.file.read_exact(buf));
        self.failed |= result.is_err();
        result
    }

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let result = self
            .file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| self.file.write_all(bytes));
        self.failed |= result.is_err();
        result
    }
}

/// The old JSON files of the slotted names, in `/data` (R2): `<name>`, recovered from `<name>.new`
/// when a cut save of an older release left only that (as `FatStorage::read` does), and `.tmp`.
struct DataFiles;

fn old_paths(name: &str) -> [PathBuf; 3] {
    let base = Path::new(BASE);
    [
        base.join(name),
        base.join(complete_name(name)),
        base.join(temporary_name(name)),
    ]
}

impl OldFiles for DataFiles {
    fn read_old(&mut self, name: &str) -> Result<Option<String>, String> {
        FatStorage::new().read_plain(name)
    }

    fn old_exists(&mut self, name: &str) -> Result<bool, String> {
        Ok(old_paths(name).iter().any(|path| path.exists()))
    }

    fn remove_old(&mut self, name: &str) -> Result<(), String> {
        let mut first_error = None;
        for path in old_paths(name) {
            if !path.exists() {
                continue;
            }
            // Each actual removal is a write of the partition (R3.4).
            if let Err(e) = counted(fs::remove_file(&path)) {
                first_error.get_or_insert(format!("{}: cannot remove: {e}", path.display()));
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}

enum State {
    /// Not opened yet: opened at the first access that needs it.
    Unopened,
    /// Opened, kept for the run (the probe's is closed at its end).
    Open(Slots<FatMedium>),
    /// Cannot be made: the names are saved as files, for the run (R3.3).
    Files,
}

struct Inner {
    state: State,
    /// The regions whose first access was logged (R3.6).
    announced: Vec<&'static str>,
}

/// One slot file and the state of its handle.
struct Kept {
    file: &'static str,
    regions: &'static [Region],
    /// Whether the first access of a region logs `slots: <describe>` (R3.6).
    announce: bool,
    /// Per region (in the order of `regions`): a removal asked while the lock was held, to honour
    /// when it is released. Written by `remove`, which never waits for the lock (see the top).
    pending: [AtomicBool; STATE_REGIONS.len()],
    inner: Mutex<Inner>,
}

/// `state.slots`: the readings and the recipes' state.
static STATE: Kept = Kept::new(STATE_SLOTS_FILE, &STATE_REGIONS, true);
/// `energy.slots`: the energy counters (spec 096), made at the first save and kept open.
static ENERGY: Kept = Kept::new(ENERGY_SLOTS_FILE, &ENERGY_REGIONS, true);
/// `health.slots`: the health days (spec 112), made at the first save (the first day's close) and
/// kept open, written once a day.
static HEALTH: Kept = Kept::new(HEALTH_SLOTS_FILE, &HEALTH_REGIONS, true);
/// `probe.slots`: the probe's, opened when it writes and closed at its end.
#[cfg_attr(
    not(any(feature = "radio", feature = "power-cut-probe")),
    allow(dead_code)
)]
static PROBE: Kept = Kept::new(PROBE_SLOTS_FILE, &PROBE_REGIONS, false);

impl Kept {
    const fn new(file: &'static str, regions: &'static [Region], announce: bool) -> Self {
        Kept {
            file,
            regions,
            announce,
            pending: [AtomicBool::new(false), AtomicBool::new(false)],
            inner: Mutex::new(Inner {
                state: State::Unopened,
                announced: Vec::new(),
            }),
        }
    }

    fn path(&self) -> PathBuf {
        Path::new(BASE).join(self.file)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // The target aborts on a panic: a poisoned lock is never seen, but never a second panic.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes the file (R3.3): created, written whole with zeros (no reliance on how ESP-IDF
    /// extends a file, no stale content of freed clusters), synced, closed. The one time a slot
    /// file rewrites metadata. A failed make removes what it made.
    ///
    /// It runs on the saver's thread and lasts many seconds (132 sectors of 4 KB erases): the
    /// task watchdog is fed every few sectors, on the images that have one.
    fn make(&self, path: &Path, bytes: u64) -> Result<(), String> {
        let started = Instant::now();
        let written = (|| -> io::Result<()> {
            let mut file = File::create(path)?;
            let zeros = vec![0u8; SECTOR];
            for sector in 0..bytes / SLOT_SECTOR {
                if sector % FEED_EVERY_SECTORS == 0 {
                    feed_watchdog();
                }
                file.write_all(&zeros)?;
            }
            feed_watchdog();
            file.sync_all()
        })();
        counted(());
        written
            .map(|()| {
                log::info!(
                    "slots: {} made in {} ms",
                    self.file,
                    started.elapsed().as_millis()
                );
            })
            .map_err(|e| {
                let _ = fs::remove_file(path);
                format!("{}: cannot make it: {e}", self.file)
            })
    }

    /// Opens the slot file read and write, never truncated. `Ok(None)` when it is not there (or
    /// has another size) and `create` is false. When it is missing or has another size and
    /// `create` is true it is (re)made first (R3.3).
    fn open(&self, create: bool) -> Result<Option<Slots<FatMedium>>, String> {
        let path = self.path();
        let want = file_bytes(self.regions);
        match fs::metadata(&path) {
            Ok(meta) if meta.len() == want => {}
            Ok(meta) => {
                if !create {
                    return Ok(None);
                }
                log::info!("slots: {} of {} bytes, remade", self.file, meta.len());
                counted(fs::remove_file(&path))
                    .map_err(|e| format!("{}: cannot remove it: {e}", self.file))?;
                self.make(&path, want)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !create {
                    return Ok(None);
                }
                self.make(&path, want)?;
            }
            Err(e) => return Err(format!("{}: {e}", self.file)),
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("{}: cannot open it: {e}", self.file))?;
        Ok(Some(Slots::new(FatMedium::new(file), self.regions)))
    }

    /// Runs `job` on the slots of this file, opening them first when needed (`create`: making the
    /// file when it is missing; without it `job` gets `None` for a file that is not there). `None`
    /// when the slots cannot be made: the caller saves as files (R3.3). The region's first access
    /// is logged once (R3.6). When the medium failed during the job the handle is dropped (closed:
    /// one directory write, acceptable after an error) and the file is opened again at the next
    /// access: FatFS refuses every later operation on a handle that hit a disk error. Removals
    /// asked meanwhile (see `remove`) are honoured before and after the job.
    fn run<T>(
        &self,
        name: &str,
        create: bool,
        job: impl FnOnce(Option<&mut Slots<FatMedium>>) -> Result<T, String>,
    ) -> Option<Result<T, String>> {
        let result = self.run_locked(self.lock(), name, create, job);
        self.settle();
        result
    }

    fn run_locked<T>(
        &self,
        mut guard: MutexGuard<'_, Inner>,
        name: &str,
        create: bool,
        job: impl FnOnce(Option<&mut Slots<FatMedium>>) -> Result<T, String>,
    ) -> Option<Result<T, String>> {
        self.honour_pending(&mut guard);
        let Inner { state, announced } = &mut *guard;
        if matches!(state, State::Unopened) {
            match self.open(create) {
                Ok(Some(slots)) => *state = State::Open(slots),
                Ok(None) => return Some(job(None)),
                Err(reason) => {
                    log::warn!("slots: {reason}, saving as files");
                    *state = State::Files;
                }
            }
        }
        let result = match state {
            State::Open(slots) => {
                if self.announce
                    && let Some(region) = self.regions.iter().find(|r| r.name == name)
                    && !announced.contains(&region.name)
                {
                    announced.push(region.name);
                    log::info!("slots: {}", slots.describe(name));
                }
                let result = job(Some(slots));
                if slots.medium().failed {
                    *state = State::Unopened;
                }
                Some(result)
            }
            State::Files | State::Unopened => None,
        };
        // A removal asked during the job wins over what the job saved.
        self.honour_pending(&mut guard);
        result
    }

    /// Empties the regions whose removal was asked while the lock was held, then clears the flag
    /// (put back when the removal fails, so the next access retries it).
    fn honour_pending(&self, guard: &mut MutexGuard<'_, Inner>) {
        for (index, region) in self.regions.iter().enumerate() {
            if !self.pending[index].swap(false, Ordering::SeqCst) {
                continue;
            }
            let name = region.name;
            let Inner { state, .. } = &mut **guard;
            if matches!(state, State::Unopened) {
                match self.open(false) {
                    Ok(Some(slots)) => *state = State::Open(slots),
                    Ok(None) => {}
                    Err(reason) => log::warn!("slots: {reason}"),
                }
            }
            let result = match state {
                State::Open(slots) => {
                    let result = counted(remove_slotted(slots, &mut DataFiles, name));
                    if slots.medium().failed {
                        *state = State::Unopened;
                    }
                    result
                }
                State::Files | State::Unopened => DataFiles.remove_old(name),
            };
            if let Err(e) = result {
                log::warn!("slots: {name}: pending removal failed: {e}");
                self.pending[index].store(true, Ordering::SeqCst);
            }
        }
    }

    /// After the lock was released: honours a removal asked in the meantime when nobody else holds
    /// the lock (whoever holds it honours it at the start of its access).
    fn settle(&self) {
        if self.pending.iter().any(|flag| flag.load(Ordering::SeqCst))
            && let Ok(mut guard) = self.inner.try_lock()
        {
            self.honour_pending(&mut guard);
        }
    }

    /// R2.3 without ever waiting: it runs under the home lock (the factory reset), while a save
    /// can hold this lock and wait for the home's. Lock free: the removal is done now. Lock held
    /// (a save, the make): the removal is flagged and the holder does it when it is done.
    fn remove_now_or_later(&self, name: &str) -> Option<Result<(), String>> {
        let job = |slots: Option<&mut Slots<FatMedium>>| match slots {
            Some(slots) => counted(remove_slotted(slots, &mut DataFiles, name)),
            None => DataFiles.remove_old(name),
        };
        let guard = match self.inner.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                if let Some(index) = self.regions.iter().position(|r| r.name == name) {
                    // Flag first, then look again: a holder that is about to release sees the flag
                    // in its `settle`, one that released already is caught by this second try.
                    self.pending[index].store(true, Ordering::SeqCst);
                    log::info!("slots: {name}: emptied after the save in progress");
                    self.settle();
                }
                return Some(Ok(()));
            }
        };
        let result = self.run_locked(guard, name, false, job);
        self.settle();
        result
    }

    /// Closes the handle (the probe's, at its end: one directory write for its file only).
    #[cfg_attr(
        not(any(feature = "radio", feature = "power-cut-probe")),
        allow(dead_code)
    )]
    fn close(&self) {
        self.lock().state = State::Unopened;
    }
}

/// The kept slot file whose regions hold `name`: `state.slots`, `energy.slots` or `health.slots`.
fn kept_of(name: &str) -> Option<&'static Kept> {
    [&STATE, &ENERGY, &HEALTH]
        .into_iter()
        .find(|kept| kept.regions.iter().any(|r| r.name == name))
}

/// Whether `name` is kept in `state.slots`, `energy.slots` or `health.slots`.
pub fn is_slotted(name: &str) -> bool {
    kept_of(name).is_some()
}

/// R2.1: the old file's text, else the current slot's payload. `None`: the slots cannot be made,
/// the caller reads the file. A missing `state.slots` is not made by a read (the first save makes
/// it, on the saver's thread): only the old file can hold content then.
pub fn read(name: &str) -> Option<Result<Option<String>, String>> {
    kept_of(name)?.run(name, false, |slots| match slots {
        Some(slots) => read_slotted(slots, &mut DataFiles, name),
        None => DataFiles.read_old(name),
    })
}

/// R2.2: saves the payload, streamed chunk by chunk, to the slots, then removes the old file.
/// `None`: the slots cannot be made (nothing was read from `next`), the caller saves a file.
pub fn write(
    name: &str,
    next: &mut dyn FnMut() -> io::Result<Option<String>>,
) -> Option<Result<(), String>> {
    kept_of(name)?.run(name, true, |slots| match slots {
        Some(slots) => save_slotted_from(slots, &mut DataFiles, name, next),
        None => Err(format!("{name}: its slots are not there")),
    })
}

/// R2.3: invalidates the region and removes the old file. Without a `state.slots` (never made)
/// only the old file goes. `None`: the slots cannot be made, the caller removes the file. Never
/// waits for a save in progress (see the top): the removal is then done when the save ends.
pub fn remove(name: &str) -> Option<Result<(), String>> {
    kept_of(name)?.remove_now_or_later(name)
}

// ---------------------------------------------------------------------------------------------
// The probe (R4)
// ---------------------------------------------------------------------------------------------

/// The probe's files, counted and summed: every file of `/data` but the slot files (R4.2).
fn count_files(dir: &Path, top: bool) -> (u64, u64) {
    let (mut count, mut bytes) = (0, 0);
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            let (c, b) = count_files(&entry.path(), false);
            count += c;
            bytes += b;
        } else {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if top
                && (name == STATE_SLOTS_FILE
                    || name == ENERGY_SLOTS_FILE
                    || name == HEALTH_SLOTS_FILE
                    || name == PROBE_SLOTS_FILE)
            {
                continue;
            }
            count += 1;
            bytes += meta.len();
        }
    }
    (count, bytes)
}

/// R4.2, at every start after the mount: when `probe.slots` exists, what the last probe left and
/// what `/data` holds. The file is read through a handle of its own, closed at once.
pub fn probe_report() {
    if flash_allowed().is_err() {
        return;
    }
    let path = Path::new(BASE).join(PROBE_SLOTS_FILE);
    let Ok(meta) = fs::metadata(&path) else {
        return;
    };
    if meta.len() == file_bytes(&PROBE_REGIONS) {
        match File::open(&path) {
            Ok(file) => {
                let mut slots = Slots::new(FatMedium::new(file), &PROBE_REGIONS);
                let line = slots.describe(PROBE_REGIONS[0].name);
                // The core's `describe` says `seq <n> in slot A`; the probe's line says `valid`.
                log::info!("{}", line.replacen(" in slot", " valid in slot", 1));
            }
            Err(e) => log::warn!("probe: cannot open {PROBE_SLOTS_FILE}: {e}"),
        }
    } else {
        log::warn!(
            "probe: {PROBE_SLOTS_FILE} of {} bytes, not read",
            meta.len()
        );
    }
    let (count, bytes) = count_files(Path::new(BASE), true);
    log::info!("probe: files {count}, {bytes} bytes");
}

#[cfg(any(feature = "radio", feature = "power-cut-probe"))]
mod run {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::{PROBE, PROBE_REGIONS, counted, flash_allowed};
    use crate::job_thread::{self, StackPlace};

    /// The probe's payload: a counter and a fixed pattern, 8 KB (R4.1).
    const PAYLOAD_BYTES: usize = 8 * 1024;
    /// How long it writes.
    const DURATION: Duration = Duration::from_secs(60);
    /// A pause between two writes, so the idle task and the watchdog get their turn.
    const PAUSE: Duration = Duration::from_millis(10);
    /// The probe's thread: its stack in internal RAM, it touches the flash (D59).
    const STACK_BYTES: usize = 10 * 1024;

    static RUNNING: AtomicBool = AtomicBool::new(false);

    fn write_loop() {
        let name = PROBE_REGIONS[0].name;
        let mut payload: Vec<u8> = (0..PAYLOAD_BYTES).map(|i| (i % 251) as u8).collect();
        let started = Instant::now();
        let mut writes = 0u32;
        while started.elapsed() < DURATION {
            writes += 1;
            payload[..4].copy_from_slice(&writes.to_le_bytes());
            let write = Instant::now();
            let saved = flash_allowed().and_then(|()| {
                PROBE
                    .run(name, true, |slots| match slots {
                        Some(slots) => slots
                            .save(name, &payload)
                            .and_then(|()| slots.current_sequence(name)),
                        None => Err("its slots are not there".to_string()),
                    })
                    .unwrap_or_else(|| Err("cannot make probe.slots".to_string()))
            });
            counted(());
            match saved {
                Ok(Some(seq)) => log::info!(
                    "probe: wrote seq {seq} in {} ms",
                    write.elapsed().as_millis()
                ),
                Ok(None) => {
                    log::error!("probe: no sequence after a write, stopped");
                    break;
                }
                Err(e) => {
                    log::error!("probe: {e}, stopped");
                    break;
                }
            }
            std::thread::sleep(PAUSE);
        }
        // Closed at the end: the one directory write, for the probe's file only.
        PROBE.close();
        log::info!("probe: done, {writes} writes");
    }

    /// Starts the probe on a thread of its own, unless one runs (`probe: already running`).
    /// `before`: what the thread does first (the start at boot waits and says so).
    fn start(before: impl FnOnce() + Send + 'static) -> Result<(), String> {
        if RUNNING.swap(true, Ordering::SeqCst) {
            log::info!("probe: already running");
            return Ok(());
        }
        job_thread::spawn(
            c"probe",
            STACK_BYTES,
            StackPlace::Internal,
            job_thread::Placement::CORE_0,
            move || {
                before();
                write_loop();
                RUNNING.store(false, Ordering::SeqCst);
            },
        )
        .inspect_err(|_| RUNNING.store(false, Ordering::SeqCst))
    }

    /// The console's `saves probe`.
    #[cfg(feature = "radio")]
    pub fn probe_start() -> Result<(), String> {
        if RUNNING.load(Ordering::SeqCst) {
            log::info!("probe: already running");
            return Ok(());
        }
        log::info!("probe: writing for 60 s");
        start(|| {})
    }

    /// The image of the QEMU power-cut run: the probe starts 5 seconds after the storage line.
    #[cfg(feature = "power-cut-probe")]
    pub fn probe_after_boot() -> Result<(), String> {
        start(|| {
            std::thread::sleep(Duration::from_secs(5));
            log::info!("probe: started at boot");
        })
    }
}

#[cfg(feature = "radio")]
pub use run::probe_start;

#[cfg(feature = "power-cut-probe")]
pub use run::probe_after_boot;
