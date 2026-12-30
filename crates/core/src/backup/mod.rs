//! The full backup of the box (spec 035, D56, spec 108): one archive file that holds the home, the
//! Zigbee network's keys, the Wi-Fi settings, the installed script recipes, the energy counters,
//! the accounts and the network link setting, streamed both ways in chunks of 4 KB, the secrets
//! encrypted and the whole file authenticated by a password.
//!
//! - `format`: the archive's bytes (R3): header, entries, manifest, MAC;
//! - `crypto`: the key derivation in slices, ChaCha20, HMAC;
//! - `export`: `ArchiveReader`, the archive as a `Read` (R4);
//! - `restore`: `restore` and `apply_pending` (R5, R6);
//! - `state`: the home's backup state and its ticket (R1, R4);
//! - `guard`: `Guarded`, the box's files reachable only from a stack in internal RAM.
//!
//! The core holds no file, no clock and no sleep of its own: the files come through
//! `BackupFiles`, the clock and the pause through `Pacing`, the random bytes from the caller.

mod check;
mod crypto;
mod export;
mod format;
mod guard;
mod restore;
mod state;

use std::io::{Read, Write};

pub(crate) use check::Each;
pub use export::ArchiveReader;
pub use guard::{Guarded, WRONG_STACK};
pub use restore::apply_pending;
pub use state::{BackupState, BackupTicket, Phase, WriteMark};

use crate::api::{Response, error};

/// An export ends after this long from its first byte, in milliseconds, whatever the client does:
/// a client that stops reading cannot hold the Saver (R4). It is ten times the time the box needs
/// to send the largest archive over a slow link.
pub const MAX_EXPORT_MS: u64 = 120_000;
/// PBKDF2 iterations of a new archive: ten times the account's (D47), for a file that leaves the
/// box and can be attacked offline.
pub const BACKUP_ITERATIONS: u32 = 100_000;
/// The most iterations a restore accepts: four times the export's, whose derivation already takes
/// about 11 to 14 s on the box (estimated: ten times the login's measured 1.1 to 1.4 s); more
/// would hold a backup job for minutes.
pub const MAX_BACKUP_ITERATIONS: u32 = 400_000;
/// The longest archive a restore reads, in bytes: the worst-case home's files (every `MAX_*` of
/// the core reached) fit with room, measured by `tests/full_backup.rs`.
pub const MAX_ARCHIVE_BYTES: usize = 2 * 1024 * 1024;
/// The longest file of an archive, in bytes: the biggest file of the worst-case home
/// (`devices.json`, under 300 KB) with room.
pub const MAX_FILE_BYTES: usize = 1024 * 1024;
/// The most files of an archive: the fourteen names of `ARCHIVE_FILES`, each once, and at most
/// `MAX_SCRIPT_FILES` script recipes (spec 108).
pub const MAX_FILES: usize = FIXED_FILES + MAX_SCRIPT_FILES;
/// The fixed names of an archive: `ARCHIVE_FILES`.
pub const FIXED_FILES: usize = 14;
/// The first files of `ARCHIVE_FILES` are the home's own: only these are removed at a restore
/// when the archive lacks them (spec 108 R5).
pub const HOME_FILES: usize = 8;
/// The most script recipe files of an archive: the engine's own bound.
pub const MAX_SCRIPT_FILES: usize = crate::recipes::MAX_SCRIPT_RECIPES;
/// The longest name of an entry, in bytes: `scripts/` and an id of 32 characters and `.srs` is 44.
pub const MAX_NAME_BYTES: usize = 48;
/// The longest `energy.json` an archive holds, in bytes: the engine's own bound.
pub const MAX_ENERGY_BYTES: usize = crate::energy::MAX_ENERGY_FILE_BYTES;
/// The longest `auth.json` or `users.json` an archive holds, in bytes.
pub const MAX_ACCOUNT_BYTES: usize = crate::auth::MAX_USERS_FILE_BYTES;
/// The longest `link.json` an archive holds, in bytes.
pub const MAX_LINK_BYTES: usize = crate::network::MAX_SETTING_BYTES;
/// Files that are not in an archive and that a restore always removes: the readings of the home
/// replaced must never be applied over the restored one (spec 082). Known by the marker's emitter
/// and by `parse_marker`, which counts them in its step bound.
pub const EXTRA_REMOVALS: [&str; 1] = [crate::engine::DEVICE_VALUES_FILE];
/// The longest manifest, in bytes: 22 entries of about 150 bytes, with room.
pub const MAX_MANIFEST_BYTES: usize = 8192;
/// The size of the one buffer an export or a restore holds, and the longest chunk of a file.
pub const CHUNK_BYTES: usize = 4096;

/// The shortest wait of an export for a file the Saver is writing, in milliseconds: the Saver
/// writes a file in well under this.
pub(crate) const WRITE_WAIT_MS: u64 = 5_000;
/// The key derivation hands the CPU back (the caller's pause) after this many iterations, so that
/// the box's task watchdog (5 s) is fed (R8).
pub const PAUSE_EVERY_ITERATIONS: u32 = 5_000;

/// The archive's name for the Zigbee network's file (the host keeps it as `network.json`).
pub const ZIGBEE_FILE: &str = "zigbee.json";
/// The archive's name for the Wi-Fi settings.
pub const WIFI_FILE: &str = "wifi.json";
/// The archive's name for the network link setting (`/data/network.json` on the box; the host has
/// none, its `network.json` is the Zigbee network's).
pub const LINK_FILE: &str = "link.json";

/// One fixed file of the archive: its name, whether it is stored encrypted, and its bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveFile {
    pub name: &'static str,
    pub encrypted: bool,
    pub max_bytes: usize,
}

/// An entry of an archive: a fixed file or a script recipe file (`scripts/<id>.srs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub name: String,
    pub encrypted: bool,
    pub max_bytes: usize,
}

/// The longest id of an installed script recipe: `recipes::script::MAX_INSTALLED_ID_CHARS`, which
/// is only built with the `script-recipes` feature (a test holds the two equal).
pub const MAX_SCRIPT_ID_CHARS: usize = 32;

/// The id of a script recipe in a file name: 1 to 32 characters among `a-z`, `0-9` and `-`, as
/// the installed recipes' ids.
fn script_id_ok(id: &str) -> bool {
    (1..=MAX_SCRIPT_ID_CHARS).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// True for `scripts/<id>.srs` with a valid id.
pub(crate) fn is_script_name(name: &str) -> bool {
    name.strip_prefix(crate::engine::SCRIPTS_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.strip_suffix(crate::engine::SCRIPT_EXTENSION))
        .is_some_and(script_id_ok)
}

/// The entry of this name, if the archive may hold it.
pub(crate) fn archive_entry(name: &str) -> Option<Entry> {
    if let Some(file) = archive_file(name) {
        return Some(Entry {
            name: file.name.to_string(),
            encrypted: file.encrypted,
            max_bytes: file.max_bytes,
        });
    }
    is_script_name(name).then(|| Entry {
        name: name.to_string(),
        encrypted: false,
        max_bytes: crate::recipes::install::file::MAX_FILE_BYTES,
    })
}

/// The fixed files an archive may hold, in the order they are written (R2): the home's eight
/// first (`HOME_FILES`).
pub const ARCHIVE_FILES: [ArchiveFile; FIXED_FILES] = [
    ArchiveFile {
        name: "devices.json",
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: "zones.json",
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: "equipments.json",
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: "modes.json",
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: "mode-impacts.json",
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: crate::engine::DASHBOARD_FILE,
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: "recipes.json",
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: "settings.json",
        encrypted: false,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: ZIGBEE_FILE,
        encrypted: true,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: WIFI_FILE,
        encrypted: true,
        max_bytes: MAX_FILE_BYTES,
    },
    ArchiveFile {
        name: crate::engine::ENERGY_FILE,
        encrypted: false,
        max_bytes: MAX_ENERGY_BYTES,
    },
    ArchiveFile {
        name: crate::engine::AUTH_FILE,
        encrypted: true,
        max_bytes: MAX_ACCOUNT_BYTES,
    },
    ArchiveFile {
        name: crate::engine::USERS_FILE,
        encrypted: true,
        max_bytes: MAX_ACCOUNT_BYTES,
    },
    ArchiveFile {
        name: LINK_FILE,
        encrypted: false,
        max_bytes: MAX_LINK_BYTES,
    },
];

/// The fixed archive file of this name, if it is one.
pub(crate) fn archive_file(name: &str) -> Option<ArchiveFile> {
    ARCHIVE_FILES.iter().copied().find(|f| f.name == name)
}

/// The clock and the pause the caller gives: the core has neither. The servers answer with the
/// monotonic time and a 10 ms sleep, the tests with a counter.
pub trait Pacing {
    /// A monotonic time, in milliseconds.
    fn now_ms(&mut self) -> u64;
    /// Hands the CPU back for a moment (feeds the watchdog; the wait for the Saver).
    fn pause(&mut self);
    /// Waits this many milliseconds (a download's pause before it resumes, spec 040 R6.4): the
    /// servers sleep, a test's clock advances. No default: every adapter says what a wait is.
    fn wait_ms(&mut self, ms: u64);
}

/// A staged copy of a file, being written: `finish` closes it and syncs it to the medium
/// (`sync_all`), so that the marker is only written once every copy is on the flash.
pub trait StagedFile: Write {
    fn finish(self: Box<Self>) -> Result<(), String>;
}

/// The files of the home and of the radio, behind the platform (R5, R6). Names are the archive's
/// (`ARCHIVE_FILES`): the host maps `zigbee.json` to its `network.json`. Errors are a message.
pub trait BackupFiles {
    /// The ids of the installed script recipe files (`scripts/<id>.srs`), in any order; an empty
    /// list when there are none. The core keeps the valid ones, sorted, up to `MAX_SCRIPT_FILES`.
    fn scripts(&mut self) -> Result<Vec<String>, String>;
    /// True when the box has Wi-Fi settings (the Mac has none: `?wifi=true` is ignored there).
    fn has_wifi(&self) -> bool;
    /// True when the program restarts by itself after a restore (the box), false when the user
    /// restarts it (the Mac host): the answer's message says which.
    fn restarts(&self) -> bool;
    /// Opens the live file for reading; `None` when absent. When the live file is missing and
    /// its `<name>.new` is there (the window of a save, between the removal and the rename), it
    /// reads the `.new`, as `Storage::read` does.
    fn open(&mut self, name: &str) -> Result<Option<Box<dyn Read>>, String>;
    /// Creates (truncates) the staged copy `<name>.restore` and returns its writer; the adapter
    /// makes `scripts/` when a script is staged and the folder is missing.
    fn stage(&mut self, name: &str) -> Result<Box<dyn StagedFile>, String>;
    /// Opens the staged copy for reading; `None` when there is none.
    fn open_staged(&mut self, name: &str) -> Result<Option<Box<dyn Read>>, String>;
    /// Removes every staged copy (`<name>.restore`, the scripts' included) and the marker
    /// `restore.pending`; never the one-shot mark `zigbee.restore`.
    fn discard(&mut self) -> Result<(), String>;
    /// Writes the marker atomically (temporary file, `.new`, rename).
    fn commit(&mut self, marker: &str) -> Result<(), String>;
    /// The marker's text, if any.
    fn pending(&mut self) -> Result<Option<String>, String>;
    /// Replaces the live file by its staged copy (FAT: the live file removed first, then the
    /// rename), and removes the name's leftover `.new` and `.tmp`. No-op when the copy is gone
    /// (an interrupted application finished): the leftovers are removed all the same.
    fn promote(&mut self, name: &str) -> Result<(), String>;
    /// Removes the live file and its leftover `.new` and `.tmp`. Absent: no-op.
    fn remove(&mut self, name: &str) -> Result<(), String>;
    /// Keeps the live `zigbee.json` of another network under a name of its PAN id
    /// (`zigbee-<label>.json`; the host `network-<label>.json`), moving it out of the way.
    fn set_aside(&mut self, name: &str, label: &str) -> Result<(), String>;
    /// Removes the marker.
    fn clear_pending(&mut self) -> Result<(), String>;
    /// True when the one-shot mark `zigbee.restore` is there (R7).
    fn restore_mark(&mut self) -> Result<bool, String>;
    /// Writes the mark `zigbee.restore`.
    fn set_restore_mark(&mut self) -> Result<(), String>;
    /// Removes the mark `zigbee.restore`, once the network is up.
    fn clear_restore_mark(&mut self) -> Result<(), String>;
}

/// The backup password from the header `X-Backup-Password`: percent-encoded UTF-8, used as the
/// bytes received, with no normalisation. `None` when absent, empty, badly encoded or not UTF-8.
pub fn password_from_header(value: Option<&str>) -> Option<String> {
    let bytes = value?.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let pair = bytes.get(i + 1..i + 3)?;
            let high = char::from(pair[0]).to_digit(16)?;
            let low = char::from(pair[1]).to_digit(16)?;
            out.push(u8::try_from(high * 16 + low).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    (!text.is_empty()).then_some(text)
}

/// A refusal: a status and a message, the answer's `{"error": ...}`.
#[derive(Debug)]
pub(crate) struct Refusal {
    pub status: u16,
    pub message: String,
}

impl Refusal {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Refusal {
            status,
            message: message.into(),
        }
    }

    /// 400 `Invalid backup: <reason>`.
    pub fn invalid(reason: impl std::fmt::Display) -> Self {
        Refusal::new(400, format!("Invalid backup: {reason}"))
    }

    pub fn response(&self) -> Response {
        error(self.status, &self.message)
    }
}

pub(crate) fn password_required() -> Refusal {
    Refusal::new(400, "Backup password required")
}
