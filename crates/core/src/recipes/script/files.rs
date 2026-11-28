//! Where an installed script's source is read again (spec 058): the engine keeps no copy of it in
//! RAM, a rebuild after a failure and an update's rollback read `scripts/<id>.srs` again.

use crate::engine::{Storage, script_file};
use crate::update::HEADER_BYTES;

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

/// The source of an installed script: its file without the signed header.
pub(super) fn installed_source(
    files: Option<&dyn ScriptFiles>,
    id: &str,
) -> Result<String, String> {
    let files = files.ok_or_else(|| "no place to read the script's file".to_string())?;
    let bytes = files
        .read(id)?
        .ok_or_else(|| "the script's file is gone".to_string())?;
    let body = bytes
        .get(HEADER_BYTES..)
        .ok_or_else(|| "the script's file is cut short".to_string())?;
    String::from_utf8(body.to_vec()).map_err(|_| "the script's file is not text".to_string())
}
