//! The full backup's files on the box (spec 035): `BackupFiles` over `/data` with `std::fs`, and
//! the core's `Pacing` (a monotonic clock and a 10 ms sleep). The archive's names are the files'
//! names. FAT refuses a rename onto an existing file, so the destination goes first; every write
//! is counted in the flash write counter like the engine's.
//!
//! Every access to the flash, a read included, turns the caches off, which ESP-IDF refuses (an
//! assert, then a restart) from a thread whose stack is in PSRAM, as the API workers' are: the
//! files are handed out only behind the core's `Guarded` (`data_files`), which refuses a call
//! from such a thread, and the server runs the backup's jobs on a thread of its own whose stack
//! is in internal RAM (`http_server.rs`).

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
#[cfg(feature = "radio")]
use std::sync::OnceLock;
#[cfg(feature = "radio")]
use std::time::{Duration, Instant};

use esp_idf_svc::sys::{SOC_EXTRAM_DATA_HIGH, SOC_EXTRAM_DATA_LOW};
use solite_core::backup::LINK_FILE;
#[cfg(feature = "radio")]
use solite_core::backup::Pacing;
use solite_core::backup::{ARCHIVE_FILES, BackupFiles, Guarded, StagedFile};
use solite_core::engine::{SCRIPT_EXTENSION, SCRIPTS_DIR, Storage, complete_name, temporary_name};

use crate::slot_files;
use crate::storage::{BASE, FatStorage, counted};

const MARKER: &str = "restore.pending";
const RESTORE_MARK: &str = "zigbee.restore";
/// The most names tried to keep a network aside (`-2` ... `-100`), then an error.
const SET_ASIDE_TRIES: usize = 100;
const STAGED: &str = "restore";
/// The file that holds the archive's `link.json`: the network setting.
const NETWORK_FILE: &str = "network.json";

/// The file of the data partition that holds an archive name (`link.json` is `network.json`; an
/// energy name is read and written through its slots first).
fn file_name(name: &str) -> &str {
    if name == LINK_FILE {
        NETWORK_FILE
    } else {
        name
    }
}

/// True when the calling thread's stack is in internal RAM (not in PSRAM's address range): the
/// rule of ESP-IDF's `esp_task_stack_is_sane_cache_disabled` for a flash access.
pub fn stack_is_internal() -> bool {
    let probe = 0u8;
    let address = std::hint::black_box(std::ptr::addr_of!(probe)) as usize;
    !(SOC_EXTRAM_DATA_LOW as usize..SOC_EXTRAM_DATA_HIGH as usize).contains(&address)
}

/// The data partition's files, behind the guard: the only way the program reaches them.
pub fn data_files() -> Guarded<DataFiles> {
    Guarded::new(DataFiles::new(), stack_is_internal)
}

/// The data partition seen as the archive's files.
pub struct DataFiles {
    dir: PathBuf,
}

impl DataFiles {
    fn new() -> Self {
        DataFiles {
            dir: PathBuf::from(BASE),
        }
    }

    fn live(&self, name: &str) -> PathBuf {
        self.dir.join(file_name(name))
    }

    fn staged(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{}.{STAGED}", file_name(name)))
    }
}

fn failed(path: &Path, e: &io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Removes a file, counted when there was one; absent is fine.
fn remove_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => counted(Ok(())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => counted(Err(failed(path, &e))),
    }
}

fn open_file(path: &Path) -> Result<Option<File>, String> {
    match File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(failed(path, &e)),
    }
}

/// A staged copy being written: closed and synced by `finish`.
struct Staged {
    file: File,
    path: PathBuf,
}

impl Write for Staged {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.file.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl StagedFile for Staged {
    fn finish(self: Box<Self>) -> Result<(), String> {
        self.file.sync_all().map_err(|e| failed(&self.path, &e))
    }
}

impl DataFiles {
    /// Writes the staged text of a slotted name to its slots; false when the slots cannot be
    /// made (nothing was read).
    fn promote_slotted(&self, staged: &Path, name: &str) -> Result<bool, String> {
        let text = fs::read_to_string(staged).map_err(|e| failed(staged, &e))?;
        let mut once = Some(text);
        match slot_files::write(name, &mut || Ok(once.take())) {
            Some(Ok(())) => Ok(true),
            Some(Err(e)) => {
                // The slots refused: the file is promoted as any other, so the restore goes on.
                log::warn!("backup: {name} not written to its slots, kept as a file: {e}");
                Ok(false)
            }
            None => Ok(false),
        }
    }
}

impl BackupFiles for DataFiles {
    fn has_wifi(&self) -> bool {
        cfg!(feature = "radio")
    }

    fn restarts(&self) -> bool {
        true
    }

    fn scripts(&mut self) -> Result<Vec<String>, String> {
        let dir = self.dir.join(SCRIPTS_DIR);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(failed(&dir, &e)),
        };
        Ok(entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                name.strip_suffix(SCRIPT_EXTENSION).map(str::to_string)
            })
            .collect())
    }

    fn open(&mut self, name: &str) -> Result<Option<Box<dyn Read>>, String> {
        // A slotted name (the energy counters, spec 096) lives in its slots, the old file only
        // before the first save: the slots' text, or else the file's.
        if slot_files::is_slotted(name)
            && let Some(result) = slot_files::read(name)
        {
            return result.map(|text| {
                text.map(|text| Box::new(io::Cursor::new(text.into_bytes())) as Box<dyn Read>)
            });
        }
        // A save cut between the removal and the rename leaves only `<name>.new`.
        let file = match open_file(&self.live(name))? {
            Some(file) => Some(file),
            None => open_file(&self.dir.join(complete_name(file_name(name))))?,
        };
        Ok(file.map(|f| Box::new(f) as Box<dyn Read>))
    }

    fn stage(&mut self, name: &str) -> Result<Box<dyn StagedFile>, String> {
        let path = self.staged(name);
        if let Some(parent) = path.parent() {
            counted(fs::create_dir_all(parent)).map_err(|e| failed(parent, &e))?;
        }
        let file = counted(File::create(&path)).map_err(|e| failed(&path, &e))?;
        Ok(Box::new(Staged { file, path }))
    }

    fn open_staged(&mut self, name: &str) -> Result<Option<Box<dyn Read>>, String> {
        Ok(open_file(&self.staged(name))?.map(|f| Box::new(f) as Box<dyn Read>))
    }

    fn discard(&mut self) -> Result<(), String> {
        for file in ARCHIVE_FILES {
            remove_file(&self.staged(file.name))?;
        }
        // The staged scripts: `scripts/<id>.srs.restore`.
        // The names first: nothing is removed while the folder is being read.
        let staged: Vec<PathBuf> = fs::read_dir(self.dir.join(SCRIPTS_DIR))
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| e.file_name().to_string_lossy().ends_with(".restore"))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        for path in staged {
            remove_file(&path)?;
        }
        self.clear_pending()
    }

    fn commit(&mut self, marker: &str) -> Result<(), String> {
        // The engine's own write path: temporary file, `.new`, rename.
        let mut once = Some(marker.to_string());
        FatStorage::new().write(MARKER, &mut || Ok(once.take()))
    }

    fn pending(&mut self) -> Result<Option<String>, String> {
        // `read` also recovers a marker cut between its removal and its rename.
        FatStorage::new().read(MARKER)
    }

    fn promote(&mut self, name: &str) -> Result<(), String> {
        let staged = self.staged(name);
        if staged.exists() {
            // A slotted name goes through its slots; when the slots cannot be made, the file is
            // promoted as any other.
            if slot_files::is_slotted(name) && self.promote_slotted(&staged, name)? {
                remove_file(&staged)?;
                remove_file(&self.live(name))?;
            } else {
                let live = self.live(name);
                remove_file(&live)?;
                counted(fs::rename(&staged, &live)).map_err(|e| failed(&live, &e))?;
            }
        }
        remove_file(&self.dir.join(complete_name(file_name(name))))?;
        remove_file(&self.dir.join(temporary_name(file_name(name))))
    }

    fn remove(&mut self, name: &str) -> Result<(), String> {
        // A slotted name (the readings, spec 089 R3.7): its region is emptied and its old file,
        // `.new` and `.tmp` removed, through the same handle as the saver's.
        if slot_files::is_slotted(name)
            && let Some(result) = slot_files::remove(name)
        {
            return result;
        }
        remove_file(&self.live(name))?;
        remove_file(&self.dir.join(complete_name(name)))?;
        remove_file(&self.dir.join(temporary_name(name)))
    }

    fn set_aside(&mut self, name: &str, label: &str) -> Result<(), String> {
        let live = self.live(name);
        if !live.exists() {
            return Ok(());
        }
        // Never over a file kept earlier: `-2`, `-3`... when the name is taken.
        let aside = (1..=SET_ASIDE_TRIES)
            .map(|n| match n {
                1 => self.dir.join(format!("zigbee-{label}.json")),
                n => self.dir.join(format!("zigbee-{label}-{n}.json")),
            })
            .find(|path| !path.exists())
            .ok_or_else(|| format!("{SET_ASIDE_TRIES} files already kept for this network"))?;
        counted(fs::rename(&live, &aside)).map_err(|e| failed(&live, &e))
    }

    fn clear_pending(&mut self) -> Result<(), String> {
        remove_file(&self.dir.join(MARKER))?;
        remove_file(&self.dir.join(complete_name(MARKER)))?;
        remove_file(&self.dir.join(temporary_name(MARKER)))
    }

    fn restore_mark(&mut self) -> Result<bool, String> {
        Ok(self.dir.join(RESTORE_MARK).exists())
    }

    fn set_restore_mark(&mut self) -> Result<(), String> {
        let path = self.dir.join(RESTORE_MARK);
        counted(fs::write(&path, b"")).map_err(|e| failed(&path, &e))
    }

    fn clear_restore_mark(&mut self) -> Result<(), String> {
        remove_file(&self.dir.join(RESTORE_MARK))
    }
}

/// The monotonic clock, a 10 ms sleep (which lets the idle task feed the watchdog), and the waits
/// of a resumed download.
#[cfg(feature = "radio")]
pub struct BoxPacing;

#[cfg(feature = "radio")]
impl Pacing for BoxPacing {
    fn now_ms(&mut self) -> u64 {
        static START: OnceLock<Instant> = OnceLock::new();
        u64::try_from(START.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn pause(&mut self) {
        std::thread::sleep(Duration::from_millis(10));
    }

    fn wait_ms(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// Finishes a restore the last run left (R6), right after the partition is mounted and before
/// anything reads it. A failure is logged and the start goes on: the marker stays.
pub fn apply_pending() {
    if let Err(e) = solite_core::backup::apply_pending(&mut data_files()) {
        log::error!("backup: cannot finish the restore: {e}");
    }
}
