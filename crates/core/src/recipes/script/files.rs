//! Where an installed script's source is read again (spec 058): the engine keeps no copy of it in
//! RAM, a rebuild after a failure and an update's rollback read `scripts/<id>.srs` again.

use std::sync::{Arc, Mutex, PoisonError};

use ed25519_dalek::VerifyingKey;

use super::super::install::file;
use crate::engine::{Storage, script_file};
use crate::update::Version;

/// The signed files of the installed scripts, as a program keeps them (the box's data partition,
/// the Mac's data folder).
pub trait ScriptFiles: Send + Sync {
    /// The bytes of the file of the script `id`, `None` when it is missing.
    fn read(&self, id: &str) -> Result<Option<Vec<u8>>, String>;
}

/// `ScriptFiles` over the engine's own storage.
pub struct StorageFiles<S>(pub S);

impl<S: Storage + Send + Sync> ScriptFiles for StorageFiles<S> {
    fn read(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
        self.0.read_bytes(&script_file(id))
    }
}

/// What a rebuild needs to read an installed script again: where its file is, and the recipe key
/// that checks it. Shared by the engine and the rebuilds it made (the key is set after the files).
#[derive(Default)]
pub struct Trust {
    pub files: Option<Arc<dyn ScriptFiles>>,
    pub key: Option<VerifyingKey>,
}

pub(crate) type SharedTrust = Arc<Mutex<Trust>>;

/// The source of an installed script, read again from its file and checked as at the boot load: the
/// signature with the recipe key, then the version the header declares, which must be the one
/// that was loaded (a file replaced by another, or by an update's `.new` promoted after a failed
/// write, is not the script that ran).
pub(super) fn installed_source(
    trust: &SharedTrust,
    id: &str,
    expected: Version,
) -> Result<String, String> {
    let (files, key) = {
        let trust = trust.lock().unwrap_or_else(PoisonError::into_inner);
        (trust.files.clone(), trust.key)
    };
    let files = files.ok_or_else(|| "no place to read the script's file".to_string())?;
    let bytes = files
        .read(id)?
        .ok_or_else(|| "the script's file is gone".to_string())?;
    let key = key.ok_or_else(|| "no recipe key to check the script's file".to_string())?;
    let signed = file::check(&bytes, &key).map_err(|e| format!("the script's file: {e}"))?;
    if signed.version != expected {
        return Err(format!(
            "the script's file is version {}, not {expected}",
            signed.version
        ));
    }
    Ok(signed.source)
}
