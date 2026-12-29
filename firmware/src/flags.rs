//! The box's flags (`solite_core::flags`) in the NVS partition: the boot marker and the witness
//! that a home exists, so that neither touches the FAT of the home. Nothing else of this image
//! keeps anything there: the Wi-Fi driver is started without it (`wifi.rs`) and the radio's
//! calibration is not stored (`sdkconfig.defaults`). Every call checks its stack is not in PSRAM.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use esp_idf_svc::nvs::{EspDefaultNvs, EspDefaultNvsPartition};
use esp_idf_svc::sys::{
    ESP_ERR_NVS_NEW_VERSION_FOUND, ESP_ERR_NVS_NO_FREE_PAGES, EspError, nvs_flash_erase,
};
use solite_core::flags::{Flag, Flags};

use crate::storage::flash_allowed;

const NAMESPACE: &str = "solite";

fn key(flag: Flag) -> &'static str {
    match flag {
        Flag::Booting => "booting",
        Flag::Home => "home",
        Flag::Lost => "lost",
    }
}

/// The namespace opened, or why it could not be: every call is then that error.
struct NvsFlags(Result<Mutex<EspDefaultNvs>, String>);

impl std::fmt::Debug for NvsFlags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NvsFlags")
    }
}

/// Opens the namespace. The partition is erased only when ESP-IDF says it cannot be used as it is
/// (no free page, or a newer format: data of another firmware, at a first flash): it holds nothing
/// that cannot be made again, and left so no boot would ever open the pairing window. The boot
/// marker is then set, what the earlier boots left being unknown.
#[allow(unsafe_code)]
fn open() -> Result<EspDefaultNvs, String> {
    flash_allowed()?;
    let fail = |e: EspError| format!("nvs: {e}");
    let mut erased = false;
    let partition = match EspDefaultNvsPartition::take_with(false) {
        Err(e)
            if [ESP_ERR_NVS_NO_FREE_PAGES, ESP_ERR_NVS_NEW_VERSION_FOUND].contains(&e.code()) =>
        {
            log::warn!("nvs: the partition cannot be used ({e}), erased");
            // SAFETY: erases the default NVS partition, which is not initialised (the take failed)
            // and which no handle of this program has open.
            EspError::convert(unsafe { nvs_flash_erase() }).map_err(fail)?;
            erased = true;
            EspDefaultNvsPartition::take_with(false).map_err(fail)?
        }
        taken => taken.map_err(fail)?,
    };
    let nvs = EspDefaultNvs::new(partition, NAMESPACE, true).map_err(fail)?;
    if erased {
        nvs.set_u8(key(Flag::Booting), 1).map_err(fail)?;
    }
    Ok(nvs)
}

impl Flags for NvsFlags {
    fn get(&self, flag: Flag) -> Result<bool, String> {
        flash_allowed()?;
        let nvs = self.0.as_ref().map_err(Clone::clone)?;
        let nvs = nvs.lock().unwrap_or_else(PoisonError::into_inner);
        let value = nvs.get_u8(key(flag)).map_err(|e| format!("nvs: {e}"))?;
        Ok(value == Some(1))
    }

    fn set(&self, flag: Flag, on: bool) -> Result<(), String> {
        flash_allowed()?;
        let nvs = self.0.as_ref().map_err(Clone::clone)?;
        let nvs = nvs.lock().unwrap_or_else(PoisonError::into_inner);
        nvs.set_u8(key(flag), u8::from(on))
            .map_err(|e| format!("nvs: {e}"))
    }
}

/// The flags, opened at the first call (from a stack in internal RAM).
pub fn flags() -> Arc<dyn Flags> {
    static FLAGS: OnceLock<Arc<NvsFlags>> = OnceLock::new();
    FLAGS
        .get_or_init(|| Arc::new(NvsFlags(open().map(Mutex::new))))
        .clone()
}
