//! The history in the home (spec 116): the reading hook's rule, the aliases that have a place, the
//! hand-over of an hour to the saver (taken with the lock, written without it), the plan of a
//! query, and the factory reset's removal of `history.ring`.

use super::Home;
use crate::devices::Id;
use crate::engine::{HISTORY_RING_FILE, Storage};
use crate::history::ring::{
    Directory, FILE_BYTES, MAX_SERIES, Means, SECTOR, decode_directory, dir_offset, pick_directory,
};
use crate::history::{Plan, Taken, hash_series};

impl Home {
    /// The aliases of an equipment that have a place in the history: from RAM, no storage call.
    pub fn history_aliases(&self, equipment: &Id) -> Vec<String> {
        self.equipments
            .get_by_id(equipment)
            .map(|item| {
                item.data_bindings
                    .iter()
                    .filter(|b| self.history.place_of(equipment, &b.alias).is_some())
                    .map(|b| b.alias.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What a query of (`equipment`, `alias`) needs, copied: the route lets the home go, then
    /// reads the ring through the plan.
    pub fn history_plan(&self, equipment: &Id, alias: &str, now: u64) -> Plan {
        self.history
            .plan(equipment, alias, now, self.impact_storage())
    }

    /// The directory the saver read at the start (`None`: no ring, or none valid).
    pub fn history_set_directory(&mut self, directory: Option<&Directory>) {
        self.history.set_directory(directory);
    }

    /// Reads the ring's directory once, for a home with no saver (the safe mode, which starts no
    /// engine): the places and the file id are set, so that the three routes serve what the file
    /// holds. Nothing is recorded and nothing is written; a missing file, one of another size, a
    /// read error or no valid directory leaves the history without a file (logged). Runs on a
    /// thread allowed to touch the flash.
    pub fn history_read_directory(&mut self, store: &dyn Storage) {
        let directory = match read_directory(store) {
            Ok(directory) => directory,
            Err(reason) => {
                log::warn!("history: directory not read: {reason}");
                None
            }
        };
        self.history.set_directory(directory.as_ref());
    }

    /// The history is ready: the clock set, the directory read, the hour in progress loaded back.
    pub fn history_set_ready(&mut self, now: u64, loaded: Option<&[Option<Means>; MAX_SERIES]>) {
        self.history.set_ready(now, loaded);
    }

    pub fn history_ready(&self) -> bool {
        self.history.is_ready()
    }

    /// True when there is an hour to take at `now` (`forced`: a stop or a flush).
    pub fn history_due(&self, now: u64, forced: bool) -> bool {
        self.history.due(now, forced)
    }

    /// Takes an hour for the saver, with the names of the places added since the directory was
    /// written found among the equipments' bindings.
    pub fn take_history(&mut self, now: u64, forced: bool) -> Option<Taken> {
        let Home {
            history,
            equipments,
            ..
        } = self;
        history.take(now, forced, &|hash, check| {
            equipments.list().iter().find_map(|item| {
                item.data_bindings
                    .iter()
                    .find(|b| hash_series(&item.equipment.id, &b.alias) == (hash, check))
                    .map(|b| (item.equipment.id, b.alias.to_string()))
            })
        })
    }

    /// An hour that could not be written, given back to wait for the next try.
    pub fn give_back_history(&mut self, taken: Taken, reason: &str) {
        self.history.give_back(taken, reason);
    }

    /// The ring was made with this file id; false (nothing changed) when a factory reset happened
    /// since the hour was taken.
    pub fn history_adopt_file(&mut self, generation: u32, file_id: u32) -> bool {
        if self.history.generation() != generation {
            return false;
        }
        self.history.adopt_file(file_id);
        true
    }

    /// The ring is unusable (gone, or no valid directory where one was read): the places emptied
    /// and the file forgotten, so the next write makes it again.
    /// Nothing when a factory reset came since `generation` (the places are the new home's).
    pub fn history_restart_ring(&mut self, generation: u32) {
        if self.history.generation() == generation {
            self.history.restart_ring();
        }
    }

    /// The hour each place started, `None` for a free place.
    pub fn history_sinces(&self) -> [Option<u32>; MAX_SERIES] {
        self.history.sinces()
    }

    /// The factory reset empties the places, raises the generation (an hour the saver took before
    /// is dropped) and removes `history.ring`. A removal that fails is logged: the saver, seeing
    /// the ring without a file id, removes it before it makes a new one. A restore never touches
    /// the file.
    pub(super) fn reset_history(&mut self) {
        self.history.reset();
        let Some(storage) = self.impact_storage() else {
            return;
        };
        remove_ring(&*storage);
    }
}

fn remove_ring(storage: &(dyn Storage + Send + Sync)) {
    if let Err(reason) = storage.remove(HISTORY_RING_FILE) {
        log::warn!("history: ring not deleted: {reason}");
    }
}

/// The directory of `history.ring`; `None` when the file is missing, not of `FILE_BYTES` or has no
/// valid copy.
fn read_directory(storage: &dyn Storage) -> Result<Option<Directory>, String> {
    if storage.ring_size(HISTORY_RING_FILE)? != Some(FILE_BYTES) {
        return Ok(None);
    }
    let ranges = [
        (dir_offset(0), SECTOR as u32),
        (dir_offset(1), SECTOR as u32),
    ];
    let Some(bytes) = storage.ring_read(HISTORY_RING_FILE, &ranges)? else {
        return Ok(None);
    };
    Ok(pick_directory(
        decode_directory(&bytes[..SECTOR]),
        decode_directory(&bytes[SECTOR..]),
    )
    .map(|(directory, _)| directory))
}
