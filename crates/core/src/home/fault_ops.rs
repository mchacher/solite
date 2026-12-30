//! What went wrong with the home's files, told by `GET /system/resources` and kept in RAM only:
//! the saves that fail (until that file is written again) and the files a start set aside.

use super::Home;
use crate::devices::format_iso;
use crate::engine::{SET_ASIDE_FILES, set_aside_name};
use crate::memory::SaveFailure;

#[derive(Debug, Default)]
pub(super) struct Faults {
    /// The files whose last write failed, each with the time of the first failure in a row. Bound: one entry per file the
    /// engine writes (12 names).
    failed: Vec<(&'static str, u64)>,
    /// Bound: the names of `SET_ASIDE_FILES`.
    set_aside: Vec<&'static str>,
}

impl Home {
    pub(crate) fn save_failed(&mut self, file: &'static str, at: u64) {
        if !self.faults.failed.iter().any(|(name, _)| *name == file) {
            self.faults.failed.push((file, at));
        }
    }

    pub(crate) fn save_succeeded(&mut self, file: &str) {
        self.faults.failed.retain(|(name, _)| *name != file);
        // A new file is there: the home no longer runs without it.
        self.faults.set_aside.retain(|name| *name != file);
    }

    /// The file that has not been written for the longest, and since when.
    pub(super) fn save_failure(&self) -> Option<SaveFailure> {
        let (file, at) = self.faults.failed.iter().min_by_key(|(_, at)| *at)?;
        Some(SaveFailure {
            file,
            at: format_iso(*at),
        })
    }

    pub(crate) fn note_set_aside(&mut self, files: Vec<&'static str>) {
        self.faults.set_aside = files;
    }

    pub(super) fn set_aside_files(&self) -> Vec<&'static str> {
        self.faults.set_aside.clone()
    }

    /// A factory reset keeps none of the home: the copies go with the saver's next turn.
    pub(super) fn remove_set_aside_files(&mut self) {
        self.faults.set_aside.clear();
        self.restore_removals(SET_ASIDE_FILES.map(set_aside_name).to_vec());
    }
}
