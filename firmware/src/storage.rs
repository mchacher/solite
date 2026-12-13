//! The data partition: FAT with wear levelling, mounted at `/data`, and the engine's `Storage`
//! on it. Every write to it is counted and logged (`flash: <n> writes since boot`, spec 025).

use std::ffi::{CStr, CString};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use esp_idf_svc::sys::{
    WL_INVALID_HANDLE, esp_err_to_name, esp_partition_find_first, esp_partition_read,
    esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_DATA_FAT,
    esp_partition_type_t_ESP_PARTITION_TYPE_DATA, esp_ptr_external_ram, esp_vfs_fat_info,
    esp_vfs_fat_mount_config_t, esp_vfs_fat_spiflash_mount_rw_wl, wl_handle_t, wl_unmount,
};
use solite_core::engine::{
    HISTORY_RING_FILE, Storage, WriteCounter, complete_name, flash_line, recover_interrupted_save,
    temporary_name,
};
use solite_core::storage_mount::{MountOutcome, PartitionAccess, decide};

use crate::{ring_file, slot_files};

// R3.8 (spec 089): a sync at every write would rewrite the directory at every slot save, the very
// window the slots close. The cfg is the one `esp-idf-sys` makes of CONFIG_FATFS_IMMEDIATE_FSYNC.
// `build.rs` declares the name: it is emitted only when the option is set.
#[cfg(esp_idf_fatfs_immediate_fsync)]
compile_error!(
    "CONFIG_FATFS_IMMEDIATE_FSYNC is set: FatFS would sync, so rewrite the directory, at every write (spec 089)"
);

/// Where the data partition is mounted.
pub const BASE: &str = "/data";
/// The partition's name in `partitions.csv`.
const LABEL: &str = "storage";

/// The writes to `/data` since boot (spec 025 R2): 4 bytes, stops at its maximum.
static WRITES: WriteCounter = WriteCounter::new();

/// Counts one write (attempted, failed or not) and logs `flash: <n> writes since boot`.
pub(crate) fn counted<T>(result: T) -> T {
    log::info!("{}", flash_line(WRITES.record()));
    result
}

/// The writes to `/data` since boot, for the health samples (spec 112).
#[cfg(feature = "radio")]
pub fn writes_since_boot() -> u32 {
    WRITES.count()
}

/// Set once the PSRAM-stack refusal has been logged (once per boot).
static PSRAM_STACK_LOGGED: AtomicBool = AtomicBool::new(false);

/// R2 (spec 045): a flash access, a read too, turns the caches and so the PSRAM off, and ESP-IDF
/// stops the chip when the caller's stack is in PSRAM (D59). Every flash call of this file starts
/// with this check: from such a stack it is an error, logged once per boot, not a crash. A guard
/// for a future route; no path in use reaches it.
#[allow(unsafe_code)]
pub(crate) fn flash_allowed() -> Result<(), String> {
    let local = 0u8;
    // SAFETY: only reads the address of a local, to tell which memory it is in.
    let in_psram = unsafe { esp_ptr_external_ram(std::ptr::from_ref(&local).cast()) };
    if !in_psram {
        return Ok(());
    }
    if !PSRAM_STACK_LOGGED.swap(true, Ordering::Relaxed) {
        log::error!("storage: flash access from a PSRAM stack refused");
    }
    Err("flash access from a PSRAM stack refused".to_string())
}

/// The name of an ESP-IDF error code.
#[allow(unsafe_code)]
fn error_name(code: i32) -> String {
    // SAFETY: `esp_err_to_name` returns a pointer to a static, NUL-terminated string (or to
    // "UNKNOWN ERROR"), valid for the whole run.
    unsafe { CStr::from_ptr(esp_err_to_name(code)) }
        .to_string_lossy()
        .into_owned()
}

#[allow(unsafe_code)]
fn try_mount(format_if_mount_failed: bool) -> Result<(), String> {
    let base = CString::new(BASE).map_err(|e| e.to_string())?;
    let label = CString::new(LABEL).map_err(|e| e.to_string())?;
    let config = esp_vfs_fat_mount_config_t {
        format_if_mount_failed,
        // 9: the kept `state.slots`, `energy.slots` and `health.slots`, the probe's `probe.slots`
        // while it runs (spec 089, 096, 112), the kept `history.ring` (spec 116), and the four of
        // before (a save's `.tmp`, an API read, a backup's staging and its source).
        max_files: 9,
        // 0: one allocation unit is one sector of the wear-levelling layer.
        allocation_unit_size: 0,
        disk_status_check_enable: false,
        use_one_fat: false,
    };
    let mut handle: wl_handle_t = WL_INVALID_HANDLE;
    // SAFETY: `base` and `label` are valid NUL-terminated strings that outlive the call; `config`
    // and `handle` are valid for the call, which only reads the first and writes the second.
    // A mounted handle is kept for the whole run (never unmounted), so it is not stored; a failed
    // mount leaves its wear-levelling instance mounted (at most 8 exist): it is unmounted here.
    let code = unsafe {
        esp_vfs_fat_spiflash_mount_rw_wl(base.as_ptr(), label.as_ptr(), &config, &mut handle)
    };
    if code == 0 {
        Ok(())
    } else {
        if handle != WL_INVALID_HANDLE {
            // SAFETY: `handle` was given by the mount that just failed and is unmounted once.
            unsafe { wl_unmount(handle) };
        }
        Err(error_name(code))
    }
}

/// The data partition on ESP-IDF, for the core's decision (spec 087).
struct Partition;

impl PartitionAccess for Partition {
    fn mount(&mut self, format: bool) -> Result<(), String> {
        try_mount(format)
    }

    #[allow(unsafe_code)]
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), String> {
        flash_allowed()?;
        let label = CString::new(LABEL).map_err(|e| e.to_string())?;
        // SAFETY: `label` is a valid NUL-terminated string for the call; the partition pointer it
        // returns is static (the table is read once and never freed) or null.
        let partition = unsafe {
            esp_partition_find_first(
                esp_partition_type_t_ESP_PARTITION_TYPE_DATA,
                esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_DATA_FAT,
                label.as_ptr(),
            )
        };
        if partition.is_null() {
            return Err(format!("no partition {LABEL}"));
        }
        // SAFETY: `partition` is not null; `buf` is valid for writes of its length.
        let code = unsafe {
            esp_partition_read(
                partition,
                offset as usize,
                buf.as_mut_ptr().cast(),
                buf.len(),
            )
        };
        if code == 0 {
            Ok(())
        } else {
            Err(error_name(code))
        }
    }

    #[allow(unsafe_code)]
    fn size(&self) -> u32 {
        let Ok(label) = CString::new(LABEL) else {
            return 0;
        };
        // SAFETY: as in `read`; the size is read from the static partition entry.
        unsafe {
            let partition = esp_partition_find_first(
                esp_partition_type_t_ESP_PARTITION_TYPE_DATA,
                esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_DATA_FAT,
                label.as_ptr(),
            );
            if partition.is_null() {
                0
            } else {
                (*partition).size
            }
        }
    }
}

/// Mounts the data partition (spec 087): formatted only when its data region is blank, kept as
/// it is when it does not mount and holds data; only a failure of the format is the error.
pub fn mount() -> Result<MountOutcome, String> {
    decide(&mut Partition, BASE, 4096, &mut std::thread::sleep)
}

/// Bytes used and total of the mounted partition.
#[allow(unsafe_code)]
pub fn usage() -> Result<(u64, u64), String> {
    flash_allowed()?;
    let base = CString::new(BASE).map_err(|e| e.to_string())?;
    let (mut total, mut free) = (0u64, 0u64);
    // SAFETY: `base` is a valid NUL-terminated string; `total` and `free` are valid for writes
    // for the duration of the call.
    let code = unsafe { esp_vfs_fat_info(base.as_ptr(), &mut total, &mut free) };
    if code == 0 {
        Ok((total.saturating_sub(free), total))
    } else {
        Err(format!(
            "storage: cannot read the usage: {}",
            error_name(code)
        ))
    }
}

/// The engine's files in `/data`.
pub struct FatStorage {
    dir: PathBuf,
}

impl FatStorage {
    pub fn new() -> Self {
        FatStorage {
            dir: PathBuf::from(BASE),
        }
    }
}

fn what(name: &str) -> &str {
    name.trim_end_matches(".json")
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn put(
    path: &Path,
    temporary: &Path,
    next: &mut dyn FnMut() -> io::Result<Option<String>>,
    steps: &mut SaveSteps,
) -> io::Result<()> {
    let started = Instant::now();
    let mut file = File::create(temporary)?;
    while let Some(chunk) = next()? {
        file.write_all(chunk.as_bytes())?;
    }
    steps.write_ms = elapsed_ms(started);
    let synced = Instant::now();
    file.sync_all()?;
    drop(file);
    steps.sync_ms = elapsed_ms(synced);
    let finished = Instant::now();
    let result = finish_save(path, temporary);
    steps.names_ms = elapsed_ms(finished);
    result
}

/// Where one save's time went (spec 083): the content written, its sync, the renames and removals
/// that give the complete file its name.
#[derive(Default)]
struct SaveSteps {
    write_ms: u128,
    sync_ms: u128,
    names_ms: u128,
}

fn elapsed_ms(since: Instant) -> u128 {
    since.elapsed().as_millis()
}

/// The same save for a whole file of bytes (an installed script recipe, spec 042).
fn put_bytes(path: &Path, temporary: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create(temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    finish_save(path, temporary)
}

/// The tail of a save: the complete file takes its name (see `put`).
fn finish_save(path: &Path, temporary: &Path) -> io::Result<()> {
    // The content is complete and on the partition: it takes the name `.new`, which only a
    // complete file bears. FAT refuses a rename onto an existing file, so the old file goes
    // first. A power cut between the delete and the last rename leaves only `.new`: `read`
    // recovers it. A `.tmp` left by a cut write is never recovered.
    let complete = path.with_file_name(complete_name(&file_name(path)));
    let _ = fs::remove_file(&complete);
    fs::rename(temporary, &complete)?;
    let _ = fs::remove_file(path);
    fs::rename(&complete, path)?;
    Ok(())
}

impl FatStorage {
    /// A file as it is on the partition: `<name>`, or the `<name>.new` a cut save left (recovered).
    /// The old file of a slotted name is read through here (spec 089 R2.1).
    pub(crate) fn read_plain(&self, name: &str) -> Result<Option<String>, String> {
        flash_allowed()?;
        let path = self.dir.join(name);
        // A power cut between the delete and the rename of a save leaves only `<name>.new`.
        let complete = self.dir.join(complete_name(name));
        let temporary = self.dir.join(temporary_name(name));
        recover_interrupted_save(
            path.as_path(),
            complete.as_path(),
            temporary.as_path(),
            Path::exists,
            |from, to| counted(fs::rename(from, to)),
            |file| counted(fs::remove_file(file)),
        )
        .map_err(|e| format!("{}: {}: cannot recover: {e}", what(name), path.display()))?;
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!(
                "{}: {}: cannot read: {e}",
                what(name),
                path.display()
            )),
        }
    }
}

impl FatStorage {
    /// The save of a file: `.tmp`, sync, `.new`, rename, with its `flash:` line.
    fn write_file(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> io::Result<Option<String>>,
    ) -> Result<(), String> {
        let path = self.dir.join(name);
        let temporary = self.dir.join(temporary_name(name));
        // The write's time beside the count (spec 082): what the radio waits for, file by file.
        let started = Instant::now();
        let mut steps = SaveSteps::default();
        let result = put(&path, &temporary, next, &mut steps)
            .map_err(|e| format!("{}: {}: cannot write: {e}", what(name), path.display()));
        log::info!(
            "{} ({name}, {} ms: write {}, sync {}, names {})",
            flash_line(WRITES.record()),
            elapsed_ms(started),
            steps.write_ms,
            steps.sync_ms,
            steps.names_ms
        );
        result
    }
}

impl Storage for FatStorage {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        flash_allowed()?;
        if slot_files::is_slotted(name)
            && let Some(result) = slot_files::read(name)
        {
            return result;
        }
        self.read_plain(name)
    }

    fn read_capped(&self, name: &str, max: usize) -> Result<Option<String>, String> {
        flash_allowed()?;
        // The size first, from the directory entry: a file over the cap is never read whole
        // (a missing file, or a lone `<name>.new` that `read` recovers, goes through `read`).
        if let Ok(meta) = fs::metadata(self.dir.join(name))
            && meta.len() > max as u64
        {
            solite_core::engine::warn_over_cap_once(name, meta.len(), max);
            return Ok(None);
        }
        Ok(self.read(name)?.filter(|text| text.len() <= max))
    }

    fn over_cap(&self, name: &str, max: usize) -> Result<bool, String> {
        flash_allowed()?;
        // A slotted name's slots hold at most its cap (refused over it at the save, R1.6): only
        // its old file, when there is one, can be over it.
        Ok(fs::metadata(self.dir.join(name)).is_ok_and(|meta| meta.len() > max as u64))
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> io::Result<Option<String>>,
    ) -> Result<(), String> {
        flash_allowed()?;
        if slot_files::is_slotted(name) {
            // R1.8: the chunks go straight into the slot's sectors, the payload is never held whole.
            let started = Instant::now();
            if let Some(result) = slot_files::write(name, next) {
                let ms = elapsed_ms(started);
                log::info!(
                    "{} ({name}, {ms} ms: write {ms}, sync 0, names 0)",
                    flash_line(WRITES.record()),
                );
                return result;
            }
            // The slots cannot be made (logged once): today's save of a file, nothing was read.
        }
        self.write_file(name, next)
    }

    fn locate(&self, name: &str) -> String {
        self.dir.join(name).display().to_string()
    }

    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        flash_allowed()?;
        let path = self.dir.join(name);
        recover(&path)?;
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: cannot read: {e}", path.display())),
        }
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        flash_allowed()?;
        let path = self.dir.join(name);
        let temporary = with_suffix(&path, ".tmp");
        counted(
            put_bytes(&path, &temporary, bytes)
                .map_err(|e| format!("{}: cannot write: {e}", path.display())),
        )
    }

    fn ring_size(&self, name: &str) -> Result<Option<u64>, String> {
        flash_allowed()?;
        if name != HISTORY_RING_FILE {
            return Err(format!("{name}: not a ring file"));
        }
        ring_file::size()
    }

    fn ring_read(&self, name: &str, ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String> {
        flash_allowed()?;
        if name != HISTORY_RING_FILE {
            return Err(format!("{name}: not a ring file"));
        }
        ring_file::read(ranges)
    }

    fn ring_write(
        &self,
        name: &str,
        size: u64,
        sectors: &[(u64, &[u8])],
        make: bool,
    ) -> Result<(), String> {
        flash_allowed()?;
        if name != HISTORY_RING_FILE {
            return Err(format!("{name}: not a ring file"));
        }
        ring_file::write(size, sectors, make)
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        flash_allowed()?;
        if name == HISTORY_RING_FILE {
            return ring_file::remove();
        }
        if slot_files::is_slotted(name)
            && let Some(result) = slot_files::remove(name)
        {
            return result;
        }
        let path = self.dir.join(name);
        match fs::remove_file(&path) {
            Ok(()) => counted(Ok(())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => counted(Err(format!("{}: cannot remove: {e}", path.display()))),
        }
    }

    fn list(&self, folder: &str) -> Result<Vec<String>, String> {
        flash_allowed()?;
        let path = self.dir.join(folder);
        let names = |path: &Path| -> Result<Vec<String>, String> {
            match fs::read_dir(path) {
                Ok(entries) => Ok(entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
                Err(e) => Err(format!("{}: cannot list: {e}", path.display())),
            }
        };
        // A lone `<name>.new` is a save a power cut interrupted: promoted first, never a `.tmp`.
        for name in names(&path)? {
            if let Some(base) = name.strip_suffix(".new") {
                recover(&path.join(base))?;
            }
        }
        let mut listed = names(&path)?;
        listed.retain(|name| !name.ends_with(".tmp") && !name.ends_with(".new"));
        solite_core::sort::sort(&mut listed);
        Ok(listed)
    }

    fn usage(&self) -> Result<(u64, Option<u64>), String> {
        flash_allowed()?;
        usage().map(|(used, total)| (used, Some(total)))
    }
}

/// `path` and `suffix`: `a.srs` and `.tmp` make `a.srs.tmp`.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Finishes a save a power cut interrupted (see `recover_interrupted_save`).
fn recover(path: &Path) -> Result<(), String> {
    recover_interrupted_save(
        path,
        &with_suffix(path, ".new"),
        &with_suffix(path, ".tmp"),
        Path::exists,
        |from, to| counted(fs::rename(from, to)),
        |file| counted(fs::remove_file(file)),
    )
    .map(|_| ())
    .map_err(|e| format!("{}: cannot recover: {e}", path.display()))
}

/// Writes a whole file (the seed of the QEMU image, the radio image's Zigbee backup) in chunks of
/// 4 KB, so that no copy of it is made; errors name the file.
#[cfg(any(feature = "sim", feature = "radio"))]
pub fn write_text(name: &str, text: &str) -> Result<(), String> {
    const CHUNK: usize = 4096;
    let mut position = 0;
    FatStorage::new().write(name, &mut || {
        if position >= text.len() {
            return Ok(None);
        }
        let mut end = (position + CHUNK).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let chunk = text[position..end].to_string();
        position = end;
        Ok(Some(chunk))
    })
}

/// Renames a file of the data partition; FAT refuses a rename onto an existing file, so the
/// target goes first.
#[cfg(feature = "radio")]
pub fn rename(from: &str, to: &str) -> Result<(), String> {
    flash_allowed()?;
    let (from_path, to_path) = (Path::new(BASE).join(from), Path::new(BASE).join(to));
    if fs::remove_file(&to_path).is_ok() {
        counted(());
    }
    counted(
        fs::rename(&from_path, &to_path)
            .map_err(|e| format!("{}: cannot rename to {}: {e}", from_path.display(), to)),
    )
}

/// Removes a file of the data partition (the console's `wifi-forget`, the boot marker); a file
/// already absent is removed too, and that is not counted as a write.
#[cfg(feature = "radio")]
pub fn remove(name: &str) -> Result<(), String> {
    flash_allowed()?;
    let path = Path::new(BASE).join(name);
    match fs::remove_file(&path) {
        Ok(()) => counted(Ok(())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => counted(Err(format!("{}: cannot remove: {e}", path.display()))),
    }
}

/// Writes an empty file in the data partition (the boot marker), counted.
#[cfg(feature = "radio")]
pub fn touch(name: &str) -> Result<(), String> {
    flash_allowed()?;
    let path = Path::new(BASE).join(name);
    counted(fs::write(&path, b"").map_err(|e| format!("{}: cannot write: {e}", path.display())))
}

/// The stack of the `impacts` thread (spec 071): the worker's size, for the same code
/// (`FatStorage`'s read or write of a file of at most 8 KiB). QEMU's check leaves 7244 of it unused
/// after a write and 200 reads (`impacts: thread stack` line, 2026-12-02).
#[cfg(any(feature = "radio", feature = "sim"))]
const IMPACTS_STACK_BYTES: usize = 10 * 1024;

/// The storage the modes' impacts, the dashboard's widgets, the accounts and the energy counters
/// use (spec 071): every call runs `FatStorage`'s on the permanent `impacts` thread, its stack in
/// internal RAM (D59). They are read and written from the API workers (their stacks are in PSRAM),
/// from the `script` thread (PSRAM too, D83) and from wherever a mode turns on, none of which may
/// touch the flash. The core asks through `Storage` and does not know where the call runs. A
/// write collects the chunks the core gives (at most 8 KiB in all) before the thread writes them:
/// the chunks come from the core's closure, which cannot cross to the thread.
#[cfg(any(feature = "radio", feature = "sim"))]
pub struct JobStorage;

/// One call handed to the `impacts` thread; it sends its own result back.
#[cfg(any(feature = "radio", feature = "sim"))]
type ImpactsCall = Box<dyn FnOnce() + Send>;

/// The way to the permanent `impacts` thread, set once it runs.
#[cfg(any(feature = "radio", feature = "sim"))]
static IMPACTS_CALLS: std::sync::OnceLock<std::sync::mpsc::SyncSender<ImpactsCall>> =
    std::sync::OnceLock::new();

/// The least unused stack the `impacts` thread has logged: a line only on a new low.
#[cfg(any(feature = "radio", feature = "sim"))]
static IMPACTS_LEAST_UNUSED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);

/// The `impacts` thread's loop: one call at a time, in the order they come. The firmware is built
/// with `panic = "abort"`: no `catch_unwind`; the thread ends only if its channel closes.
#[cfg(any(feature = "radio", feature = "sim"))]
fn impacts_loop(calls: std::sync::mpsc::Receiver<ImpactsCall>) {
    while let Ok(call) = calls.recv() {
        call();
        let unused = crate::job_thread::stack_unused();
        if unused < IMPACTS_LEAST_UNUSED.fetch_min(unused, Ordering::Relaxed) {
            log::info!("impacts: thread stack {unused} of {IMPACTS_STACK_BYTES} bytes never used");
        }
    }
}

/// Starts the `impacts` thread (`IMPACTS_STACK_BYTES`, internal RAM, core 0) once, for the whole
/// run (D128): a Rust thread started and joined on ESP-IDF loses 160 to 176 bytes of internal RAM
/// for good, and this storage is called on every dashboard load, zone page, login and mode turning
/// on. Calling it again does nothing. `false` when it cannot start (logged): every call of
/// `JobStorage` then fails (no impacts, widgets or other accounts; a change answers 500).
#[cfg(any(feature = "radio", feature = "sim"))]
pub fn start_impacts_thread() -> bool {
    use crate::job_thread::{self, StackPlace};
    if IMPACTS_CALLS.get().is_some() {
        return true;
    }
    // A buffer of one call, not a rendezvous (`sync_channel(0)`): std's rendezvous wakes the
    // receiver before the call is written, and the receiver then spins with `yield`, which never
    // lets a caller of lower priority on its core finish the write (the main task, priority 1,
    // against this thread's 5: QEMU hung there for good). With a buffer the receiver wakes only
    // once the call is whole.
    let (calls, wait) = std::sync::mpsc::sync_channel::<ImpactsCall>(1);
    let started = job_thread::spawn(
        c"impacts",
        IMPACTS_STACK_BYTES,
        StackPlace::Internal,
        job_thread::Placement::CORE_0,
        move || impacts_loop(wait),
    );
    match started {
        // Set by a racing start: this thread's channel closes with `calls`, and it ends.
        Ok(()) => {
            let _ = IMPACTS_CALLS.set(calls);
            true
        }
        Err(e) => {
            log::error!("impacts: {e}, the impacts' storage is not usable");
            false
        }
    }
}

/// Runs `job` on the `impacts` thread and waits for its result. Never called from the `impacts`
/// thread itself (it would wait on itself). A caller of lower priority than the thread on core 0
/// is safe because the channel has a buffer (see `start_impacts_thread`); one pre-empted between
/// taking the slot and writing the call would still make the thread spin, which no caller does
/// today (the main task calls it only in the QEMU check, before any other caller runs). `Err` when the thread is not
/// there (it could not start, or it ended): `job` did not run.
#[cfg(any(feature = "radio", feature = "sim"))]
fn on_internal_stack<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let calls = IMPACTS_CALLS
        .get()
        .ok_or_else(|| "impacts: its thread is not running".to_string())?;
    let (reply, answer) = std::sync::mpsc::sync_channel(1);
    let call: ImpactsCall = Box::new(move || {
        // A caller that is gone has dropped its end: nothing to tell.
        let _ = reply.send(job());
    });
    calls
        .send(call)
        .map_err(|_| "impacts: its thread ended".to_string())?;
    answer
        .recv()
        .map_err(|_| "impacts: its thread ended".to_string())?
}

#[cfg(any(feature = "radio", feature = "sim"))]
impl Storage for JobStorage {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        let name = name.to_string();
        on_internal_stack(move || FatStorage::new().read(&name))
    }

    fn read_capped(&self, name: &str, max: usize) -> Result<Option<String>, String> {
        let name = name.to_string();
        on_internal_stack(move || FatStorage::new().read_capped(&name, max))
    }

    fn over_cap(&self, name: &str, max: usize) -> Result<bool, String> {
        let name = name.to_string();
        on_internal_stack(move || FatStorage::new().over_cap(&name, max))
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
        let name = name.to_string();
        on_internal_stack(move || {
            let mut once = Some(text);
            FatStorage::new().write(&name, &mut || Ok(once.take()))
        })
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        let name = name.to_string();
        on_internal_stack(move || FatStorage::new().remove(&name))
    }

    fn ring_size(&self, name: &str) -> Result<Option<u64>, String> {
        let name = name.to_string();
        on_internal_stack(move || FatStorage::new().ring_size(&name))
    }

    fn ring_read(&self, name: &str, ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String> {
        let name = name.to_string();
        let ranges = ranges.to_vec();
        on_internal_stack(move || FatStorage::new().ring_read(&name, &ranges))
    }

    fn ring_write(
        &self,
        name: &str,
        size: u64,
        sectors: &[(u64, &[u8])],
        make: bool,
    ) -> Result<(), String> {
        // The sectors are copied: the closure crosses to the thread (at most a few dozen KB).
        let name = name.to_string();
        let sectors: Vec<(u64, Vec<u8>)> = sectors.iter().map(|&(o, b)| (o, b.to_vec())).collect();
        on_internal_stack(move || {
            let views: Vec<(u64, &[u8])> =
                sectors.iter().map(|(o, b)| (*o, b.as_slice())).collect();
            FatStorage::new().ring_write(&name, size, &views, make)
        })
    }

    fn locate(&self, name: &str) -> String {
        FatStorage::new().locate(name)
    }
}
