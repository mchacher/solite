//! The box's three yes/no facts kept outside the data partition (the ESP32's NVS), so that writing
//! them never rewrites the FAT directory sector that names every file of the home: the boot
//! marker, the witness that the box holds a home, and the verdict that it lost one. The firmware implements `Flags`; the
//! decisions are here, tested on the Mac.

use std::sync::Arc;

use crate::engine::{AUTH_FILE, DEVICES_FILE, Storage};
use crate::home::Home;
use crate::radio::serial::{BootPairing, ResetReason, pairing_at_boot};

/// The marker file older releases kept in the data partition.
pub const MARKER_FILE: &str = "booting";

/// What is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// A boot less than 10 minutes of running old.
    Booting,
    /// The box holds a home (an account or a device).
    Home,
    /// A start found the home lost, and no account was made since.
    Lost,
}

/// Where the flags are kept. `set` writes the flash.
pub trait Flags: std::fmt::Debug + Send + Sync {
    /// False for a flag never set.
    fn get(&self, flag: Flag) -> Result<bool, String>;
    fn set(&self, flag: Flag, on: bool) -> Result<(), String>;
}

/// Sets a flag, written only when it changes.
pub fn put(flags: &dyn Flags, flag: Flag, on: bool) -> Result<(), String> {
    if flags.get(flag)? == on {
        return Ok(());
    }
    flags.set(flag, on)
}

/// Writes a flag about the home if it changed; a failure is logged, the next save tries again.
pub(crate) fn keep(flags: &dyn Flags, flag: Flag, on: bool) {
    if let Err(e) = put(flags, flag, on) {
        log::warn!("storage: cannot keep a flag of the home: {e}");
    }
}

/// Marks the boot and decides whether pairing opens: the mark of a boot less than 10 minutes of
/// running old, or a reset that is not a power-on, says no; so do flags that cannot be read or
/// written (the safe side). An older release's marker file is removed, whatever it says.
pub fn boot_pairing(flags: &dyn Flags, storage: &dyn Storage, reason: ResetReason) -> BootPairing {
    if let Err(e) = storage.remove(MARKER_FILE) {
        log::warn!("boot: cannot remove the old marker file: {e}");
    }
    let marked = flags
        .get(Flag::Booting)
        .and_then(|present| put(flags, Flag::Booting, true).map(|()| present));
    match marked {
        Ok(present) => pairing_at_boot(present, reason),
        Err(e) => {
            log::warn!("boot: cannot keep the marker: {e}");
            BootPairing::NotOpened("the boot marker cannot be kept".to_string())
        }
    }
}

/// Looks at the witness once the home is loaded: the witness set with neither `auth.json` nor
/// `devices.json` there means the home was lost (said in the log and by `/auth/status`). That
/// verdict is kept until an account is made, whatever devices come back meanwhile. The witness is
/// brought up to date otherwise. The home keeps the flags: the saver updates them after a write.
pub fn check_home(storage: &dyn Storage, home: &mut Home, flags: Arc<dyn Flags>) {
    let read = |flag| {
        flags.get(flag).unwrap_or_else(|e| {
            log::warn!("storage: cannot read a flag of the home: {e}");
            false
        })
    };
    // The files are read again only for an empty home: then they are tiny or absent.
    let gone = |name: &str| matches!(storage.read(name), Ok(None));
    let found = !home.holds_home() && read(Flag::Home) && gone(AUTH_FILE) && gone(DEVICES_FILE);
    let lost = home.setup_required() && (found || read(Flag::Lost));
    if lost {
        keep(&*flags, Flag::Lost, true);
        log::error!(
            "storage: the home was lost: this box had one and its files are gone. Create the account again, then restore a backup"
        );
    }
    home.set_witness(flags, lost);
    home.keep_witness();
}
