//! The home on disk, in the data folder: `devices.json` (a JSON list of Sowel's
//! `DeviceWithDetails`), `zones.json` (`Zone`s), `equipments.json` (equipments with their
//! bindings), `recipes.json` (the recipe instances) and `settings.json` (the home's settings), each
//! readable by its owner only. Written under a temporary name, then renamed, so
//! a stop in the middle never leaves half a file. Only the radio loop writes (`Saver`, in the
//! core's `engine`); this file is the Mac's `Storage`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use solite_core::devices::{DeviceStore, DeviceWithDetails};
use solite_core::engine::{self, Storage};
use solite_core::history::ring::{MAX_RING_READ_BYTES, SECTOR as RING_SECTOR};
use solite_core::home::Home;
#[cfg(test)]
use solite_core::recipes::RecipeInstance;

const FILE_NAME: &str = engine::DEVICES_FILE;
#[cfg(test)]
const ZONES_FILE_NAME: &str = engine::ZONES_FILE;
#[cfg(test)]
const EQUIPMENTS_FILE_NAME: &str = engine::EQUIPMENTS_FILE;
#[cfg(test)]
const RECIPES_FILE_NAME: &str = engine::RECIPES_FILE;

/// Where a write failure of the saver is shown: the standard error, as always.
pub fn show_on_stderr(message: &str) {
    eprintln!("{message}");
}

/// The files of a data folder.
pub struct FileStore {
    dir: PathBuf,
}

/// Reads a file; a missing file is `None` (first run), one that cannot be read is the error.
fn read(path: &Path, what: &str) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{what}: {}: cannot read: {e}", path.display())),
    }
}

/// Writes a file under a temporary name, then renames it.
pub(crate) fn write(path: &Path, text: &str, what: &str) -> Result<(), String> {
    let temporary = path.with_extension("json.tmp");
    (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        // The mode of a file that already existed is not changed by `open`.
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })()
    .map_err(|e| format!("{what}: {}: cannot write: {e}", path.display()))
}

/// Writes a file from a cursor, one chunk at a time under a temporary name, then renames it.
/// `next` takes what the cursor gives (and so the home, for as long as one chunk is built, never
/// while writing).
fn write_chunks(
    path: &Path,
    mut next: impl FnMut() -> std::io::Result<Option<String>>,
    what: &str,
) -> Result<(), String> {
    let temporary = path.with_extension("json.tmp");
    (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        while let Some(chunk) = next()? {
            file.write_all(chunk.as_bytes())?;
        }
        file.sync_all()?;
        fs::rename(&temporary, path)
    })()
    .map_err(|e| format!("{what}: {}: cannot write: {e}", path.display()))
}

impl FileStore {
    pub fn new(dir: &Path) -> Self {
        FileStore {
            dir: dir.to_path_buf(),
        }
    }

    #[cfg(test)]
    pub fn save_zones(&self, text: &str) -> Result<(), String> {
        write(&self.dir.join(ZONES_FILE_NAME), text, "zones")
    }

    #[cfg(test)]
    pub fn save_equipments(&self, text: &str) -> Result<(), String> {
        write(&self.dir.join(EQUIPMENTS_FILE_NAME), text, "equipments")
    }

    /// The recipe instances; none when there is no file. A file that cannot be read or parsed is
    /// an error, and the file is left as it is.
    #[cfg(test)]
    pub fn load_recipes(&self) -> Result<Vec<RecipeInstance>, String> {
        engine::load_recipes(self)
    }

    #[cfg(test)]
    pub fn save_recipes(&self, text: &str) -> Result<(), String> {
        write(&self.dir.join(RECIPES_FILE_NAME), text, "recipes")
    }

    /// The whole home, made consistent; a file that cannot be read stops everything, but the modes,
    /// the settings and the recipes, set aside when damaged. The recipe
    /// instances are loaded, not started: the caller starts them (`Home::start_recipes`).
    pub fn load_home(&self, now: u64) -> Result<Home, String> {
        engine::load_home(self, now)
    }
}

impl Storage for FileStore {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        read(&self.dir.join(name), name.trim_end_matches(".json"))
    }

    fn read_capped(&self, name: &str, max: usize) -> Result<Option<String>, String> {
        let path = self.dir.join(name);
        recover(&path)?;
        // The size first: a file over the cap is never read whole.
        if let Ok(meta) = fs::metadata(&path)
            && meta.len() > max as u64
        {
            engine::warn_over_cap_once(&path.display().to_string(), meta.len(), max);
            return Ok(None);
        }
        self.read(name)
    }

    fn over_cap(&self, name: &str, max: usize) -> Result<bool, String> {
        Ok(fs::metadata(self.dir.join(name)).is_ok_and(|meta| meta.len() > max as u64))
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> std::io::Result<Option<String>>,
    ) -> Result<(), String> {
        write_chunks(&self.dir.join(name), next, name.trim_end_matches(".json"))
    }

    fn locate(&self, name: &str) -> String {
        self.dir.join(name).display().to_string()
    }

    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let path = self.dir.join(name);
        recover(&path)?;
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: cannot read: {e}", path.display())),
        }
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.dir.join(name);
        let cannot = |e: std::io::Error| format!("{}: cannot write: {e}", path.display());
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(cannot)?;
        }
        let temporary = with_suffix(&path, ".tmp");
        (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&temporary)?;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::rename(&temporary, &path)
        })()
        .map_err(cannot)
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        let path = self.dir.join(name);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{}: cannot remove: {e}", path.display())),
        }
    }

    fn list(&self, folder: &str) -> Result<Vec<String>, String> {
        let path = self.dir.join(folder);
        // A lone `<name>.new` is a save a power cut interrupted: promoted to `<name>` first.
        for name in file_names(&path)? {
            if let Some(base) = name.strip_suffix(".new") {
                recover(&path.join(base))?;
            }
        }
        let mut names = file_names(&path)?;
        names.retain(|name| !name.ends_with(".tmp") && !name.ends_with(".new"));
        names.sort();
        Ok(names)
    }

    fn ring_size(&self, name: &str) -> Result<Option<u64>, String> {
        let path = self.dir.join(name);
        match fs::metadata(&path) {
            Ok(meta) => Ok(Some(meta.len())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: cannot read: {e}", path.display())),
        }
    }

    fn ring_read(&self, name: &str, ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String> {
        use std::io::{Read, Seek, SeekFrom};
        let path = self.dir.join(name);
        let total: u64 = ranges.iter().map(|r| u64::from(r.1)).sum();
        if total > MAX_RING_READ_BYTES as u64 {
            return Err(format!(
                "{}: {total} bytes asked, over {MAX_RING_READ_BYTES}",
                path.display()
            ));
        }
        let mut file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: cannot read: {e}", path.display())),
        };
        let cannot = |e: std::io::Error| format!("{}: cannot read: {e}", path.display());
        let mut out = Vec::with_capacity(total as usize);
        for (offset, length) in ranges {
            file.seek(SeekFrom::Start(*offset)).map_err(cannot)?;
            let at = out.len();
            out.resize(at + *length as usize, 0);
            file.read_exact(&mut out[at..]).map_err(cannot)?;
        }
        Ok(Some(out))
    }

    fn ring_write(
        &self,
        name: &str,
        size: u64,
        sectors: &[(u64, &[u8])],
        make: bool,
    ) -> Result<(), String> {
        use std::io::{Seek, SeekFrom};
        let path = self.dir.join(name);
        let cannot = |e: std::io::Error| format!("{}: cannot write: {e}", path.display());
        if sectors
            .iter()
            .any(|(offset, bytes)| bytes.len() != RING_SECTOR || offset % RING_SECTOR as u64 != 0)
        {
            return Err(format!(
                "{}: a piece is not a whole aligned sector",
                path.display()
            ));
        }
        let mut file = if make {
            // Refused when it exists; its size is set, the data reads as zeros.
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .map_err(cannot)?;
            file.set_len(size).map_err(cannot)?;
            file
        } else {
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(engine::RING_MISSING.to_string());
                }
                Err(e) => return Err(cannot(e)),
            }
        };
        let end = file.metadata().map_err(cannot)?.len();
        for (offset, bytes) in sectors {
            if offset + bytes.len() as u64 > end {
                return Err(format!("{}: a sector is past the end", path.display()));
            }
            file.seek(SeekFrom::Start(*offset)).map_err(cannot)?;
            file.write_all(bytes).map_err(cannot)?;
        }
        Ok(())
    }

    fn usage(&self) -> Result<(u64, Option<u64>), String> {
        // The Mac's folder has no size of its own: what its files use.
        let mut used = 0u64;
        let mut folders = vec![self.dir.clone()];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                match entry.metadata() {
                    Ok(meta) if meta.is_dir() => folders.push(entry.path()),
                    Ok(meta) => used += meta.len(),
                    Err(_) => {}
                }
            }
        }
        Ok((used, None))
    }
}

/// The names of the entries of a folder; a folder that does not exist has none.
fn file_names(path: &Path) -> Result<Vec<String>, String> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: cannot list: {e}", path.display())),
    };
    Ok(entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect())
}

/// `path` and `suffix`: `a.srs` and `.tmp` make `a.srs.tmp`.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Finishes a save a power cut interrupted (see `recover_interrupted_save`).
fn recover(path: &Path) -> Result<(), String> {
    engine::recover_interrupted_save(
        path,
        &with_suffix(path, ".new"),
        &with_suffix(path, ".tmp"),
        Path::exists,
        |from, to| fs::rename(from, to),
        |file| fs::remove_file(file),
    )
    .map(|_| ())
    .map_err(|e| format!("{}: cannot recover: {e}", path.display()))
}

impl DeviceStore for FileStore {
    /// A missing file is an empty list (first run); a file that cannot be read or parsed is an
    /// error, and the file is left as it is.
    fn load(&self) -> Result<Vec<DeviceWithDetails>, String> {
        engine::load_devices(self)
    }

    fn save(&self, text: &str) -> Result<(), String> {
        write(&self.dir.join(FILE_NAME), text, "devices")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solite_core::devices::{Devices, lock};
    use solite_core::engine::{RETRY_MS, Saver};

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("solite-store-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn json() -> String {
        Devices::from_list(devices()).to_json().unwrap()
    }

    fn devices() -> Vec<DeviceWithDetails> {
        let mut devices = Devices::new();
        let mut n = 0u8;
        let mut random = move |buffer: &mut [u8]| {
            n += 1;
            buffer.fill(n);
            Ok(())
        };
        let eui = [0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, 0x78];
        devices
            .identified(
                eui,
                Some("eWeLink"),
                Some("TH01"),
                1_795_252_323_120,
                &mut random,
            )
            .unwrap();
        devices
            .reporting_configured(eui, &[0x0402, 0x0006], 1_795_252_323_120, &mut random)
            .unwrap();
        devices.snapshot()
    }

    fn home_with_garage() -> Home {
        let mut random = {
            let mut n = 0u8;
            move |buffer: &mut [u8]| {
                n += 1;
                buffer.fill(n);
                Ok(())
            }
        };
        let mut home = Home::from_devices(Devices::from_list(devices()), 1_795_252_323_120);
        let zone = home
            .create_zone(
                solite_core::zones::NewZone {
                    name: "Garage".into(),
                    ..Default::default()
                },
                1_795_252_323_120,
                &mut random,
            )
            .unwrap();
        home.create_equipment(
            solite_core::home::NewEquipment {
                name: "Climate".into(),
                kind: "sensor".into(),
                zone_id: zone.id.to_string(),
                device_ids: vec![home.devices.list()[0].device.id.to_string()],
                ..Default::default()
            },
            1_795_252_323_120,
            &mut random,
        )
        .unwrap();
        home
    }

    #[test]
    fn zones_and_equipments_are_saved_and_loaded_the_same() {
        let dir = dir("home-roundtrip");
        let store = FileStore::new(&dir);
        let mut home = home_with_garage();
        let home_before = (
            home.zones().list().to_vec(),
            home.equipments().list().to_vec(),
        );
        // No file yet: the root zone is made, nothing else.
        let first = store.load_home(1).unwrap();
        assert_eq!(first.zones().list().len(), 1);
        assert!(first.equipments().list().is_empty());
        store.save(&home.devices.to_json().unwrap()).unwrap();
        store.save_zones(&home.take_zones_json().unwrap()).unwrap();
        store
            .save_equipments(&home.take_equipments_json().unwrap())
            .unwrap();
        let loaded = store.load_home(2).unwrap();
        assert_eq!(loaded.zones().list(), home_before.0.as_slice());
        assert_eq!(loaded.equipments().list(), home_before.1.as_slice());
        assert_eq!(loaded.devices.list(), home.devices.list());
        assert_eq!(loaded.changes(), (false, false), "nothing to repair");
    }

    #[test]
    fn a_zones_or_equipments_file_that_does_not_parse_is_the_error_and_stays_as_it_is() {
        for (name, what) in [("zones.json", "zones"), ("equipments.json", "equipments")] {
            let dir = dir(&format!("garbage-{what}"));
            let file = dir.join(name);
            fs::write(&file, "[ not json").unwrap();
            let message = FileStore::new(&dir).load_home(1).expect_err("an error");
            assert!(
                message.starts_with(&format!("{what}: {}: cannot read: ", file.display())),
                "{message}"
            );
            assert_eq!(fs::read_to_string(&file).unwrap(), "[ not json");
        }
        // A file of the wrong shape is refused too.
        let dir = dir("wrong-shape");
        fs::write(dir.join("zones.json"), r#"[{"id":"x"}]"#).unwrap();
        assert!(FileStore::new(&dir).load_home(1).is_err());
    }

    #[test]
    fn zones_and_equipments_are_readable_by_their_owner_only() {
        let dir = dir("home-mode");
        let store = FileStore::new(&dir);
        let mut home = home_with_garage();
        store.save_zones(&home.take_zones_json().unwrap()).unwrap();
        store
            .save_equipments(&home.take_equipments_json().unwrap())
            .unwrap();
        for name in ["zones.json", "equipments.json"] {
            let file = dir.join(name);
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        }
        store.save_zones(&home.zones().to_json().unwrap()).unwrap();
        store
            .save_equipments(&home.equipments().to_json().unwrap())
            .unwrap();
        for name in ["zones.json", "equipments.json"] {
            let mode = fs::metadata(dir.join(name)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{name}");
            assert!(!dir.join(name.replace(".json", ".json.tmp")).exists());
        }
    }

    fn instance(n: u8) -> RecipeInstance {
        RecipeInstance {
            id: solite_core::devices::Id::from_random([n; 16]),
            recipe_id: "motion-light".into(),
            params: serde_json::json!({"zone": "z", "timeout": "20s"})
                .to_string()
                .into(),
            enabled: n % 2 == 1,
            created_at: 1_795_252_323_120,
        }
    }

    #[test]
    fn recipes_are_saved_and_loaded_the_same_with_the_owner_only_mode() {
        let dir = dir("recipes-roundtrip");
        let store = FileStore::new(&dir);
        // No file: no instance.
        assert!(store.load_recipes().unwrap().is_empty());
        let list = vec![instance(1), instance(2)];
        store
            .save_recipes(&serde_json::to_string(&list).unwrap())
            .unwrap();
        assert_eq!(store.load_recipes().unwrap(), list);
        let mode = fs::metadata(dir.join("recipes.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert!(!dir.join("recipes.json.tmp").exists());
        // The instances reach the home, not started.
        let home = store.load_home(1).unwrap();
        assert_eq!(home.recipes().len(), 2);
    }

    #[test]
    fn a_recipes_file_that_does_not_parse_is_set_aside_and_the_home_loads() {
        let dir = dir("recipes-garbage");
        let file = dir.join("recipes.json");
        fs::write(&file, "[ not json").unwrap();
        let home = FileStore::new(&dir).load_home(1).expect("loads");
        assert!(home.recipes().is_empty());
        assert!(!file.exists());
        let aside = dir.join("recipes.json.bad");
        assert_eq!(fs::read_to_string(&aside).unwrap(), "[ not json");
        let mode = fs::metadata(&aside).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // Bytes that are not text are set aside too.
        fs::write(&file, [0xff, 0xfe]).unwrap();
        FileStore::new(&dir).load_home(1).expect("loads");
        assert_eq!(fs::read(&aside).unwrap(), [0xff, 0xfe]);
        assert!(!file.exists());
    }

    #[test]
    fn the_saver_writes_recipes_at_once_when_they_changed() {
        let dir = dir("saver-recipes");
        let home = std::sync::Mutex::new(home_with_garage());
        let mut saver = Saver::new(FileStore::new(&dir), 0);
        saver.tick(&home, 1, true).unwrap();
        assert!(!dir.join("recipes.json").exists(), "nothing to write yet");
        lock(&home).mark_recipes_changed();
        saver.tick(&home, 2, false).unwrap();
        assert!(dir.join("recipes.json").exists());
        assert_eq!(fs::read_to_string(dir.join("recipes.json")).unwrap(), "[]");
    }

    #[test]
    fn the_saver_writes_zones_and_equipments_at_once_and_devices_only_for_pair() {
        let dir = dir("saver");
        let home = std::sync::Mutex::new(home_with_garage());
        let mut saver = Saver::new(FileStore::new(&dir), 0);
        lock(&home).devices.mark_states_changed();
        saver.tick(&home, 1, true).unwrap();
        // The readings go to their own file (spec 082); no definition is unsaved here.
        for name in ["device-values.json", "zones.json", "equipments.json"] {
            assert!(dir.join(name).exists(), "{name}");
        }
        assert!(!dir.join("devices.json").exists(), "no definition to write");
        // Nothing changed: the files are not rewritten.
        fs::remove_file(dir.join("zones.json")).unwrap();
        saver.tick(&home, 2, false).unwrap();
        assert!(!dir.join("zones.json").exists());
        // A change is written at the next tick, not 10 minutes later.
        lock(&home).mark_zones_changed();
        saver.tick(&home, 3, false).unwrap();
        assert!(dir.join("zones.json").exists());

        // `--pair` writes the devices only.
        let dir = self::dir("saver-pair");
        let home = std::sync::Mutex::new(home_with_garage());
        let mut saver = Saver::devices_only(FileStore::new(&dir), 0);
        lock(&home).devices.mark_states_changed();
        saver.tick(&home, 1, true).unwrap();
        assert!(dir.join("device-values.json").exists());
        assert!(!dir.join("zones.json").exists() && !dir.join("equipments.json").exists());
        assert_eq!(lock(&home).changes(), (true, true), "left for --serve");
    }

    #[test]
    fn a_failed_zones_write_is_tried_again_a_minute_later_not_in_a_loop() {
        let dir = dir("saver-retry");
        let home = std::sync::Mutex::new(home_with_garage());
        let mut saver = Saver::new(FileStore::new(&dir), 0);
        // A directory where the file should be: the rename fails.
        fs::create_dir_all(dir.join("zones.json")).unwrap();
        saver.tick(&home, 1000, false).unwrap();
        assert!(lock(&home).changes().0, "due again");
        fs::remove_dir_all(dir.join("zones.json")).unwrap();
        saver.tick(&home, 2000, false).unwrap();
        assert!(!dir.join("zones.json").exists(), "not before a minute");
        saver.tick(&home, 1000 + RETRY_MS, false).unwrap();
        assert!(dir.join("zones.json").exists());
        // On stop, a failure is the error.
        fs::remove_file(dir.join("zones.json")).unwrap();
        fs::create_dir_all(dir.join("zones.json")).unwrap();
        lock(&home).mark_zones_changed();
        assert!(saver.tick(&home, 5, true).is_err());
    }

    #[test]
    fn a_chunk_that_cannot_be_built_leaves_the_file_as_it_was_and_is_never_renamed() {
        let dir = dir("chunk-error");
        let file = dir.join("zones.json");
        // No file yet: a failure after a first chunk leaves none.
        let mut chunks = vec![
            Ok(Some("[{".to_string())),
            Err(std::io::Error::other("boom")),
        ]
        .into_iter();
        let result = write_chunks(&file, || chunks.next().unwrap(), "zones");
        assert!(result.unwrap_err().starts_with("zones: "));
        assert!(!file.exists(), "a truncated file is never put in place");
        // A file that existed is kept as it was.
        fs::write(&file, "[1]").unwrap();
        let mut chunks = vec![
            Ok(Some("[2,".to_string())),
            Err(std::io::Error::other("boom")),
        ]
        .into_iter();
        assert!(write_chunks(&file, || chunks.next().unwrap(), "zones").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "[1]");
        // A complete list replaces it.
        let mut chunks = vec![
            Ok(Some("[2,".to_string())),
            Ok(Some("3]".to_string())),
            Ok(None),
        ]
        .into_iter();
        write_chunks(&file, || chunks.next().unwrap(), "zones").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "[2,3]");
    }

    #[test]
    fn save_then_load_gives_the_same_devices() {
        let dir = dir("roundtrip");
        let store = FileStore::new(&dir);
        assert_eq!(store.load().unwrap(), Vec::new(), "no file: no device");
        store.save(&json()).unwrap();
        assert_eq!(store.load().unwrap(), devices());
    }

    #[test]
    fn a_file_that_does_not_parse_is_the_error_and_stays_as_it_is() {
        let dir = dir("garbage");
        let file = dir.join("devices.json");
        fs::write(&file, "{ not json").unwrap();
        let message = FileStore::new(&dir).load().unwrap_err();
        assert!(
            message.starts_with(&format!("devices: {}: cannot read: ", file.display())),
            "{message}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
    }

    #[test]
    fn the_file_is_readable_by_its_owner_only() {
        let dir = dir("mode");
        let store = FileStore::new(&dir);
        store.save(&json()).unwrap();
        // Also when the file existed with another mode.
        let file = dir.join("devices.json");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        store.save(&json()).unwrap();
        let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    const SECTOR: usize = 4096;
    const RING: &str = "history.ring";

    #[test]
    fn the_ring_calls_work_on_a_plain_file() {
        let dir = dir("ring");
        let store = FileStore::new(&dir);
        // Missing: no size, no bytes; a write without `make` is refused as missing.
        assert_eq!(store.ring_size(RING).unwrap(), None);
        assert_eq!(store.ring_read(RING, &[(0, 4)]).unwrap(), None);
        let sector = vec![7u8; SECTOR];
        assert_eq!(
            store.ring_write(RING, 3 * SECTOR as u64, &[(0, &sector)], false),
            Err(engine::RING_MISSING.to_string())
        );
        // Made: of the size asked, zeros, the pieces written.
        store
            .ring_write(RING, 3 * SECTOR as u64, &[(SECTOR as u64, &sector)], true)
            .unwrap();
        assert_eq!(store.ring_size(RING).unwrap(), Some(3 * SECTOR as u64));
        let read = store
            .ring_read(RING, &[(SECTOR as u64 + 1, 3), (0, 2)])
            .unwrap()
            .unwrap();
        assert_eq!(read, [7, 7, 7, 0, 0], "bytes in the order of the ranges");
        // Making a file that exists is refused.
        assert!(
            store
                .ring_write(RING, 3 * SECTOR as u64, &[(0, &sector)], true)
                .is_err()
        );
        // A piece that is not a whole aligned sector is refused.
        assert!(
            store
                .ring_write(RING, 0, &[(0, &sector[..100])], false)
                .is_err()
        );
        assert!(store.ring_write(RING, 0, &[(100, &sector)], false).is_err());
        // A range past the end, and a call over 8 KiB, are errors.
        assert!(
            store
                .ring_read(RING, &[(3 * SECTOR as u64 - 2, 8)])
                .is_err()
        );
        assert!(store.ring_read(RING, &[(0, 8193)]).is_err());
        assert!(
            store
                .ring_write(RING, 0, &[(3 * SECTOR as u64, &sector)], false)
                .is_err()
        );
    }
}
