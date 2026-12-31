//! Where the engine's files live. The Mac keeps them in a folder, the box in its data partition;
//! the engine reads and writes them by name through this trait and never touches a file itself.

use std::io;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::auth::{Account, SowelLink};
use crate::devices::{Devices, parse_list, parse_values};
use crate::equipments::{self, StoredEquipment};
use crate::home::Home;
use crate::modes::{self, Modes};
use crate::recipes::RecipeInstance;
use crate::settings::Settings;
use crate::zones::{self, Zone};

/// The devices, as Sowel's `DeviceWithDetails` list.
pub const DEVICES_FILE: &str = "devices.json";
/// The devices' readings (spec 082): status, `lastSeen` and each data's value and times, a JSON
/// object of at most `MAX_VALUES_FILE_BYTES`, rewritten 10 minutes after a state changes and every
/// 60 minutes for measures (spec 085); on the box kept in the A/B slots of `state.slots` (spec 089).
/// Not in the backup; a restore empties it.
pub const DEVICE_VALUES_FILE: &str = "device-values.json";
/// The most `device-values.json` is read at, in bytes: 64 devices of 8 data at their longest
/// values take about 44 KB (measured by `memory_worst_case.rs`); a longer file is not one this build wrote and is ignored.
pub const MAX_VALUES_FILE_BYTES: usize = 128 * 1024;
/// The energy meters' counters (spec 096), a JSON object of at most `MAX_ENERGY_FILE_BYTES`, written
/// at most every 30 minutes; on the box kept in the A/B slots of `energy.slots`. In the backup (spec 108).
pub const ENERGY_FILE: &str = "energy.json";
/// The box's health over time (spec 112): at most `MAX_HEALTH_DAYS` day summaries in compact rows,
/// at most `MAX_HEALTH_FILE_BYTES`, written once a day (and at a stop that saves); on the box kept
/// in the A/B slots of `health.slots`. Not in the backup; a factory reset keeps it.
pub const HEALTH_FILE: &str = "health.json";
/// The history's ring (spec 116, D145): a file of `solite_core::history::ring::FILE_BYTES` bytes
/// written in place, whole 4 KiB sectors, once an hour. Not a text file: the storage's `ring_*`
/// calls, never `read` or `write`. Not in the backup; a restore leaves it; the factory reset
/// removes it.
pub const HISTORY_RING_FILE: &str = "history.ring";
/// The error `ring_write` gives for a file that is missing (and not asked to be made): the core
/// makes the file again.
pub const RING_MISSING: &str = "ring file missing";
/// The zones.
pub const ZONES_FILE: &str = "zones.json";
/// The equipments with their bindings.
pub const EQUIPMENTS_FILE: &str = "equipments.json";
/// The recipe instances.
pub const RECIPES_FILE: &str = "recipes.json";
/// The modes (spec 061), a JSON array of at most `MAX_MODES`.
pub const MODES_FILE: &str = "modes.json";
/// What the modes do in each zone (spec 071), a JSON array of at most `MAX_IMPACTS`, never held in
/// RAM: read when a route or an activation needs it.
pub const MODE_IMPACTS_FILE: &str = "mode-impacts.json";
/// The dashboard's widgets (spec 075), a JSON array of at most `MAX_WIDGETS`, never held in RAM:
/// read when a route needs it.
pub const DASHBOARD_FILE: &str = "dashboard-widgets.json";
/// The home's settings (spec 026), a JSON object of at most six strings.
pub const SETTINGS_FILE: &str = "settings.json";
/// The home's account and its password hash (spec 029), or `{"version":1}` for none.
pub const AUTH_FILE: &str = "auth.json";
/// The link with Sowel (spec 064), apart from `auth.json` so that an older build never reads it.
pub const SOWEL_FILE: &str = "sowel.json";
/// The accounts besides the first (spec 077), at most `MAX_USERS_FILE_BYTES`, never held in RAM:
/// read when a login or a route needs it. In the backup, encrypted, restored on request (spec 108).
pub const USERS_FILE: &str = "users.json";

/// The writes of a storage to its medium since boot (spec 025 R2): a 32-bit count that stops at
/// its maximum instead of wrapping, so nothing grows with the writes. The firmware keeps one in a
/// `static` and logs `flash_line` after each write.
#[derive(Debug, Default)]
pub struct WriteCounter(AtomicU32);

impl WriteCounter {
    pub const fn new() -> Self {
        WriteCounter(AtomicU32::new(0))
    }

    /// A counter that starts at `count` (to test its bound).
    pub const fn starting_at(count: u32) -> Self {
        WriteCounter(AtomicU32::new(count))
    }

    /// One write more; the count after it.
    pub fn record(&self) -> u32 {
        let mut current = self.0.load(Ordering::SeqCst);
        loop {
            if current == u32::MAX {
                return u32::MAX;
            }
            match self.0.compare_exchange_weak(
                current,
                current + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return current + 1,
                Err(seen) => current = seen,
            }
        }
    }

    pub fn count(&self) -> u32 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The line logged after each write: `flash: <n> writes since boot`.
pub fn flash_line(count: u32) -> String {
    format!("flash: {count} writes since boot")
}

/// Files already reported as over their cap, so a read repeated at every request logs once.
/// Bound: a handful of file names (the engine's files), 16 at most.
static OVER_CAP_LOGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Logs, once per file, that `name` is `bytes` long, over `max`, and ignored. A storage calls it
/// when `read_capped` refuses a file by its size (the dashboard's, the impacts').
pub fn warn_over_cap_once(name: &str, bytes: u64, max: usize) {
    let mut logged = OVER_CAP_LOGGED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if logged.iter().any(|n| n == name) || logged.len() >= 16 {
        return;
    }
    logged.push(name.to_string());
    log::warn!("{name}: {bytes} bytes, over {max}: ignored");
}

/// The engine's named files.
pub trait Storage {
    /// The text of a file; a missing file is `None` (first run); one that cannot be read is the
    /// error, a full line naming the file (`devices: <where>: cannot read: <reason>`).
    fn read(&self, name: &str) -> Result<Option<String>, String>;

    /// As `read`, but a file longer than `max` bytes is `None`, and a storage that can says so
    /// before reading it whole (a file system's size). The default reads, then refuses.
    fn read_capped(&self, name: &str, max: usize) -> Result<Option<String>, String> {
        Ok(self.read(name)?.filter(|text| text.len() <= max))
    }

    /// Whether a file is longer than `max` bytes: what tells a file `read_capped` refuses for its
    /// size from a missing one (both are `None`). A storage that can answers from the size, as
    /// `read_capped` does; the default reads the file.
    fn over_cap(&self, name: &str, max: usize) -> Result<bool, String> {
        Ok(self.read(name)?.is_some_and(|text| text.len() > max))
    }

    /// Replaces a file with what `next` gives, chunk by chunk until it gives `None` (D15): a
    /// partial file is never put in place, and one that existed is kept when `next` fails. The
    /// error is a full line naming the file (`zones: <where>: cannot write: <reason>`).
    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> io::Result<Option<String>>,
    ) -> Result<(), String>;

    /// Where a file is, for the messages (a path on the Mac).
    fn locate(&self, name: &str) -> String;

    // The binary files of the installed script recipes (spec 042): `scripts/<id>.srs`. A storage
    // that keeps none (the defaults) refuses them.

    /// The bytes of a file, `None` when it is missing; as `read`, a lone `<name>.new` left by a
    /// cut save is promoted first.
    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let _ = name;
        Err("this storage keeps no binary file".to_string())
    }

    /// Replaces a file with `bytes` by the same atomic save as `write` (D15).
    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let _ = (name, bytes);
        Err("this storage keeps no binary file".to_string())
    }

    /// Removes a file; a file already missing is removed too.
    fn remove(&self, name: &str) -> Result<(), String> {
        let _ = name;
        Err("this storage keeps no binary file".to_string())
    }

    /// The names of the files in a folder, sorted (a `.tmp` is ignored, a lone `.new` promoted to
    /// its name first, see `recover_interrupted_save`); no such folder is no file.
    fn list(&self, folder: &str) -> Result<Vec<String>, String> {
        let _ = folder;
        Ok(Vec::new())
    }

    // The history's ring (spec 116): a fixed-size file read by byte ranges and written by whole
    // sectors. A storage that keeps none (the defaults) refuses.

    /// The size of a ring file; `None` when it is missing.
    fn ring_size(&self, name: &str) -> Result<Option<u64>, String> {
        let _ = name;
        Err("this storage keeps no ring file".to_string())
    }

    /// The bytes of several `(offset, length)` ranges of a ring file, concatenated in order, at
    /// most `MAX_RING_READ_BYTES` in all; `None` when the file is missing; a range past the end is
    /// an error. On the box this runs on a thread whose stack is in internal RAM (D59).
    fn ring_read(&self, name: &str, ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String> {
        let _ = (name, ranges);
        Err("this storage keeps no ring file".to_string())
    }

    /// Writes whole sectors (each piece is 4096 bytes at an offset that is a multiple of it), in
    /// order. `make`: makes the file of `size` bytes first (refused when it exists); otherwise a
    /// missing file is refused with `RING_MISSING`. The file is never remade for an I/O error.
    fn ring_write(
        &self,
        name: &str,
        size: u64,
        sectors: &[(u64, &[u8])],
        make: bool,
    ) -> Result<(), String> {
        let _ = (name, size, sectors, make);
        Err("this storage keeps no ring file".to_string())
    }

    /// What the files use and, when the platform knows it, the partition's size, in bytes.
    fn usage(&self) -> Result<(u64, Option<u64>), String> {
        Ok((0, None))
    }
}

/// The folder of the installed script recipes, under the data folder.
pub const SCRIPTS_DIR: &str = "scripts";
/// The extension of a signed script file.
pub const SCRIPT_EXTENSION: &str = ".srs";

/// `scripts/<id>.srs`.
pub fn script_file(id: &str) -> String {
    format!("{SCRIPTS_DIR}/{id}{SCRIPT_EXTENSION}")
}

/// The name a file is written under while its content is being written: `name` and `.tmp`. A
/// file with this name may be cut short, so it is never trusted.
pub fn temporary_name(name: &str) -> String {
    format!("{name}.tmp")
}

/// The name a complete file waits under until it replaces `name`: `name` and `.new`. A save writes
/// `.tmp`, syncs it, renames it to `.new`, deletes the old file, then renames `.new` to `name`.
pub fn complete_name(name: &str) -> String {
    format!("{name}.new")
}

/// Finishes a save that a power cut interrupted. FatFS refuses a rename onto an existing file, so
/// a save deletes the old file, then renames the complete `.new` file. A `.tmp` file is a write
/// that did not end (it may be empty or cut short): it is deleted and never promoted. When `path`
/// is missing and `complete` exists, `complete` is renamed to `path` and a line is logged;
/// `Ok(true)` then. A `complete` file next to an existing `path` is deleted (the existing file is
/// the good one; `Ok(false)`). `P` is a path (`std::path::Path`) or any name the caller's
/// `exists`, `rename` and `remove` understand.
pub fn recover_interrupted_save<P: ?Sized + std::fmt::Debug>(
    path: &P,
    complete: &P,
    temporary: &P,
    exists: impl Fn(&P) -> bool,
    rename: impl Fn(&P, &P) -> io::Result<()>,
    remove: impl Fn(&P) -> io::Result<()>,
) -> io::Result<bool> {
    if exists(temporary) {
        remove(temporary)?;
    }
    if !exists(complete) {
        return Ok(false);
    }
    if exists(path) {
        remove(complete)?;
        return Ok(false);
    }
    rename(complete, path)?;
    log::warn!("{path:?} was missing: recovered from {complete:?} (a save was interrupted)");
    Ok(true)
}

fn cannot_read(
    storage: &dyn Storage,
    what: &str,
    name: &str,
    reason: impl std::fmt::Display,
) -> String {
    format!("{what}: {}: cannot read: {reason}", storage.locate(name))
}

/// The zones; the root alone when there is no file. A file that cannot be read or parsed is an
/// error, and the file is left as it is.
pub fn load_zones(storage: &dyn Storage) -> Result<Vec<Zone>, String> {
    let Some(text) = storage.read(ZONES_FILE)? else {
        return Ok(Vec::new());
    };
    zones::parse_list(&text).map_err(|e| cannot_read(storage, "zones", ZONES_FILE, e))
}

/// The equipments; none when there is no file.
pub fn load_equipments(storage: &dyn Storage) -> Result<Vec<StoredEquipment>, String> {
    let Some(text) = storage.read(EQUIPMENTS_FILE)? else {
        return Ok(Vec::new());
    };
    equipments::parse_list(&text)
        .map_err(|e| cannot_read(storage, "equipments", EQUIPMENTS_FILE, e))
}

/// The recipe instances; none when there is no file.
pub fn load_recipes(storage: &dyn Storage) -> Result<Vec<RecipeInstance>, String> {
    let Some(text) = storage.read(RECIPES_FILE)? else {
        return Ok(Vec::new());
    };
    serde_json::from_str(&text).map_err(|e| cannot_read(storage, "recipes", RECIPES_FILE, e))
}

/// The devices; none when there is no file.
pub fn load_devices(
    storage: &dyn Storage,
) -> Result<Vec<crate::devices::DeviceWithDetails>, String> {
    let Some(text) = storage.read(DEVICES_FILE)? else {
        return Ok(Vec::new());
    };
    parse_list(&text).map_err(|e| cannot_read(storage, "devices", DEVICES_FILE, e))
}

/// Applies `device-values.json` over the devices (spec 082 R3). Never an error: a missing file
/// changes nothing; one that cannot be read, is not JSON or has another version is logged once
/// and ignored, `devices.json`'s readings standing; entries of a device or a key that is gone are
/// counted in one line.
pub fn apply_device_values(storage: &dyn Storage, devices: &mut Devices) {
    let text = match storage.read_capped(DEVICE_VALUES_FILE, MAX_VALUES_FILE_BYTES) {
        Ok(Some(text)) => text,
        Ok(None) => return,
        Err(e) => {
            log::warn!("devices: values file ignored: {e}");
            return;
        }
    };
    match parse_values(&text) {
        Ok(file) => {
            let skipped = devices.apply_values(file);
            if skipped > 0 {
                log::warn!(
                    "devices: values file: {skipped} entries skipped (device or key not found)"
                );
            }
        }
        Err(e) => log::warn!("devices: values file ignored: {e}"),
    }
}

/// The modes, and true when one was dropped (a duplicate, or past the bound); none when there is
/// no file. A file that cannot be read or parsed is an error.
pub fn load_modes(storage: &dyn Storage) -> Result<(Modes, bool), String> {
    let Some(text) = storage.read(MODES_FILE)? else {
        return Ok((Modes::new(), false));
    };
    let list =
        modes::parse_list(&text).map_err(|e| cannot_read(storage, "modes", MODES_FILE, e))?;
    Ok(Modes::from_list(list))
}

/// The settings, and true when an entry was dropped (spec 026 R1.4); none when there is no file. A
/// file that is not a JSON object of strings is an error.
pub fn load_settings(storage: &dyn Storage) -> Result<(Settings, bool), String> {
    let Some(text) = storage.read(SETTINGS_FILE)? else {
        return Ok((Settings::default(), false));
    };
    Settings::parse_file(&text).map_err(|e| cannot_read(storage, "settings", SETTINGS_FILE, e))
}

/// The account; none when there is no file or the file says none (`{"version":1}`). A file that
/// cannot be read or parsed is an error, never "no account": that would open the setup to anyone.
pub fn load_auth(storage: &dyn Storage) -> Result<Option<Account>, String> {
    let Some(text) = storage.read(AUTH_FILE)? else {
        return Ok(None);
    };
    crate::auth::parse_file(&text).map_err(|e| cannot_read(storage, "auth", AUTH_FILE, e))
}

/// Whether the box is already installed: `auth.json` holds an account. Read before the network's
/// link is chosen, long before the home is loaded. A doubt (a file that cannot be read or
/// understood) counts as installed: the box then keeps its link, and never opens a first install.
pub fn home_installed(storage: &dyn Storage) -> bool {
    !matches!(load_auth(storage), Ok(None))
}

/// The text of `energy.json` (spec 096); none when there is no file, and none, logged, when it
/// cannot be read or is over its cap: every meter starts at 0, the box is never stopped by it.
pub fn load_energy(storage: &dyn Storage) -> Option<String> {
    let max = crate::energy::MAX_ENERGY_FILE_BYTES;
    match storage.read_capped(ENERGY_FILE, max) {
        Ok(Some(text)) => Some(text),
        Ok(None) => {
            if storage.over_cap(ENERGY_FILE, max).unwrap_or(false) {
                log::warn!("energy: file ignored: over {max} bytes");
            }
            None
        }
        Err(e) => {
            log::warn!("energy: file ignored: {e}");
            None
        }
    }
}

/// The text of `health.json` (spec 112); none when there is no file, and none, logged, when it
/// cannot be read or is over its cap: the history starts empty, the box is never stopped by it.
pub fn load_health(storage: &dyn Storage) -> Option<String> {
    let max = crate::trends::MAX_HEALTH_FILE_BYTES;
    match storage.read_capped(HEALTH_FILE, max) {
        Ok(Some(text)) => Some(text),
        Ok(None) => {
            if storage.over_cap(HEALTH_FILE, max).unwrap_or(false) {
                log::warn!("health: file ignored: over {max} bytes");
            }
            None
        }
        Err(e) => {
            log::warn!("health: file ignored: {e}");
            None
        }
    }
}

/// The state and logs of the recipe instances (spec 066), a file an older release never reads.
pub const RECIPE_STATE_FILE: &str = "recipe-state.json";

/// The text of `recipe-state.json`; none when there is no file, and none, logged, when it cannot
/// be read: the instances start with no kept state, the box is never stopped by it.
pub fn load_recipe_state(storage: &dyn Storage) -> Option<String> {
    match storage.read_capped(RECIPE_STATE_FILE, crate::recipes::MAX_KEPT_FILE_BYTES) {
        Ok(text) => text,
        Err(e) => {
            log::warn!("recipes: no kept state, the file cannot be read: {e}");
            None
        }
    }
}

/// The link with Sowel kept in `sowel.json`; none when there is no file, and none, logged, when
/// the file cannot be read or is not a whole valid link: a box is detached, never stopped, by it.
pub fn load_sowel_link(storage: &dyn Storage) -> Option<SowelLink> {
    let text = match storage.read(SOWEL_FILE) {
        Ok(Some(text)) => text,
        Ok(None) => return None,
        Err(e) => {
            log::warn!("sowel: not attached, the file cannot be read: {e}");
            return None;
        }
    };
    match crate::auth::parse_link_file(&text) {
        Ok(link) => link,
        Err(e) => {
            log::warn!(
                "sowel: not attached, {} is not valid: {e}",
                storage.locate(SOWEL_FILE)
            );
            None
        }
    }
}

/// One writer of `sowel.json` at a time: the saver and `save_sowel_link` both write it, under the
/// same fixed `.tmp` and `.new` names. Held from the taking of the cursor to the rename, so a
/// request that finds the change already taken by the saver waits for the saver's write to end.
static SOWEL_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The lock of `sowel.json`'s write (`SOWEL_WRITE`). Taken before the home's, never under it.
pub(crate) fn sowel_write_lock() -> std::sync::MutexGuard<'static, ()> {
    crate::devices::lock(&SOWEL_WRITE)
}

/// Writes `sowel.json` now if the link changed since it was last taken, outside the saver: the
/// pairing and the detach write it before they answer, in every mode (D129), so a box switched
/// off right after keeps what Sowel was told (the saver would write it seconds later, and the
/// safe mode runs none). `Ok(true)` when the file was written, `Ok(false)` when nothing changed or
/// an export reads the files (the change stays marked: the saver writes it after); on a failure
/// the change stays marked for the next try. The home's lock is taken for the cursor and let go
/// while the file is written, as the saver does; a write of the saver in progress is waited for.
pub fn save_sowel_link(
    storage: &dyn Storage,
    home: &std::sync::Mutex<Home>,
) -> Result<bool, String> {
    let _sowel = sowel_write_lock();
    let state = crate::devices::lock(home).backup_state();
    let Some(_writing) = state.try_write() else {
        return Ok(false);
    };
    let cursor = crate::devices::lock(home).take_sowel_cursor();
    let Some(mut cursor) = cursor else {
        return Ok(false);
    };
    let written = storage.write(SOWEL_FILE, &mut || {
        cursor.next_chunk(&crate::devices::lock(home))
    });
    match written {
        Ok(()) => {
            crate::devices::lock(home).save_succeeded(SOWEL_FILE);
            Ok(true)
        }
        Err(e) => {
            crate::devices::lock(home).mark_sowel_changed();
            Err(e)
        }
    }
}

/// Removes `users.json` when it belongs to another first account than the home's (or when there
/// is none): a reset made by a build that does not know the file, then a new setup, must not bring
/// the old accounts back (D91's reasoning, as `sowel.json`). A file that cannot be understood is
/// left as it is (it refuses the writes, only the factory reset removes it), and a failure to
/// remove is logged: the accounts are ignored anyway, their `owner` not being the first account's.
pub fn drop_foreign_users(storage: &dyn Storage, first: Option<&crate::devices::Id>) {
    let text = match storage.read_capped(USERS_FILE, 2 * crate::auth::MAX_USERS_FILE_BYTES) {
        Ok(Some(text)) => text,
        Ok(None) => return,
        Err(e) => {
            log::warn!("users: the file cannot be read: {e}");
            return;
        }
    };
    let Ok(file) = crate::auth::parse_users_file(&text) else {
        return;
    };
    if first == Some(&file.owner) {
        return;
    }
    log::warn!("users: the accounts belong to another first account, dropped");
    if let Err(e) = storage.remove(USERS_FILE) {
        log::warn!("users: file not removed: {e}");
    }
}

/// The files a start sets aside, when damaged, instead of stopping: the home runs without them.
pub const SET_ASIDE_FILES: [&str; 3] = [MODES_FILE, SETTINGS_FILE, RECIPES_FILE];

/// What a start does with a damaged file of `SET_ASIDE_FILES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Damaged {
    /// Kept as `<name>.bad`, and the home runs without it.
    SetAside,
    /// The error stops the start: an update on probation. The file may be sound and this version
    /// at fault; the update is then rolled back and the former version finds the home whole.
    Stop,
}

/// The name a damaged file is kept under, one per name: a later one replaces it.
pub fn set_aside_name(name: &str) -> String {
    format!("{name}.bad")
}

/// One of `SET_ASIDE_FILES`, read by `parse`. A content that cannot be read (not text, or not
/// what `parse` expects) is copied to `<name>.bad`, then the file removed, and the list starts
/// empty; `aside` gets the name, as long as the copy is there and no new file is. A read error of
/// the medium, or a copy that cannot be made, is the error: nothing may write over the file.
/// With `Damaged::Stop` the content that cannot be read is the error too, and nothing is touched.
fn load_or_set_aside<T>(
    storage: &dyn Storage,
    name: &'static str,
    damaged: Damaged,
    aside: &mut Vec<&'static str>,
    parse: impl Fn(&str) -> Result<T, String>,
    empty: impl Fn() -> T,
) -> Result<T, String> {
    let bad = set_aside_name(name);
    let reason = match storage.read(name) {
        Ok(Some(text)) => match parse(&text) {
            Ok(value) => return Ok(value),
            Err(reason) if damaged == Damaged::Stop => {
                return Err(format!("{}: cannot read: {reason}", storage.locate(name)));
            }
            Err(reason) => {
                let mut once = Some(text);
                storage.write(&bad, &mut || Ok(once.take()))?;
                reason
            }
        },
        Ok(None) => {
            if !matches!(storage.read(&bad), Ok(None)) {
                aside.push(name);
            }
            return Ok(empty());
        }
        Err(e) => match storage.read_bytes(name) {
            Ok(Some(bytes))
                if damaged == Damaged::SetAside && std::str::from_utf8(&bytes).is_err() =>
            {
                storage.write_bytes(&bad, &bytes)?;
                "not text".to_string()
            }
            _ => return Err(e),
        },
    };
    storage.remove(name)?;
    log::error!(
        "storage: {name} cannot be read ({reason}): set aside as {}, starting without it",
        storage.locate(&bad)
    );
    aside.push(name);
    Ok(empty())
}

/// The whole home, made consistent; a file that cannot be read stops everything, but the modes,
/// the settings and the recipes, set aside when damaged. The recipe instances are loaded, not
/// started: the caller starts them (`Home::start_recipes`).
pub fn load_home(storage: &dyn Storage, now: u64) -> Result<Home, String> {
    load_home_as(storage, now, Damaged::SetAside)
}

/// As `load_home`, `damaged` saying what a damaged file of `SET_ASIDE_FILES` does.
pub fn load_home_as(storage: &dyn Storage, now: u64, damaged: Damaged) -> Result<Home, String> {
    let mut devices = Devices::from_list(load_devices(storage)?);
    apply_device_values(storage, &mut devices);
    let mut home = Home::from_parts(
        devices,
        load_zones(storage)?,
        load_equipments(storage)?,
        now,
    );
    let mut aside = Vec::new();
    home.load_recipes(load_or_set_aside(
        storage,
        RECIPES_FILE,
        damaged,
        &mut aside,
        |text| serde_json::from_str(text).map_err(|e| e.to_string()),
        Vec::new,
    )?);
    if let Some(text) = load_recipe_state(storage) {
        home.restore_recipe_state(&text);
    }
    let (modes, repaired) = load_or_set_aside(
        storage,
        MODES_FILE,
        damaged,
        &mut aside,
        |text| modes::parse_list(text).map(Modes::from_list),
        || (Modes::new(), false),
    )?;
    home.load_modes(modes, repaired);
    let (settings, repaired) = load_or_set_aside(
        storage,
        SETTINGS_FILE,
        damaged,
        &mut aside,
        Settings::parse_file,
        || (Settings::default(), false),
    )?;
    home.load_settings(settings, repaired);
    home.load_auth(load_auth(storage)?);
    home.load_sowel_link(load_sowel_link(storage));
    home.load_energy(load_energy(storage).as_deref(), now);
    home.load_health(load_health(storage).as_deref());
    drop_foreign_users(storage, home.account().map(|a| &a.id));
    home.note_set_aside(aside);
    Ok(home)
}
