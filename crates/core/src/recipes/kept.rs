//! What the instances keep across a restart (spec 066): each instance's state text and its log,
//! written as `recipe-state.json` (on the box in the A/B slots of `state.slots`, spec 089), which a
//! release without this feature never reads (decision D54), and read back tolerantly: an entry that is wrong is dropped, a file that
//! is wrong is no file, and the start never stops for it.

use std::collections::VecDeque;
use std::io::{self, Write};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use solite_recipe_sdk::bounds::MAX_STATE_BYTES;

use super::{
    MAX_LOG_ENTRIES, MAX_LOG_MESSAGE_BYTES, NO_STATE, RecipeEngine, RecipeLogEntry, raw_json,
};
use crate::devices::Id;
use crate::home::events::cut;

/// The largest `recipe-state.json` read. Worst case written: 16 instances of 512 bytes of state
/// and 20 entries of about 330 bytes each (200 of message and the rest of the entry), about
/// 111 KB. A bigger file is not ours and is ignored, so a start never reads more than this.
pub const MAX_KEPT_FILE_BYTES: usize = 128 * 1024;

/// The two keys of a state that a start reads back to act on, so that a change of them is worth an
/// early write (`Saver`): `status` (`running`, as `schedule-on-off` writes while a window runs) and
/// `expiresAt` (the end of a timer, as `state-trigger-light` resumes).
#[derive(Deserialize)]
struct Watched<'a> {
    #[serde(borrow)]
    status: Option<&'a RawValue>,
    #[serde(borrow, rename = "expiresAt")]
    expires_at: Option<&'a RawValue>,
}

fn read_watched(state: &str) -> (bool, Option<&str>) {
    let Ok(watched) = serde_json::from_str::<Watched>(state) else {
        return (false, None);
    };
    let running = watched.status.is_some_and(|s| s.get() == "\"running\"");
    (running, watched.expires_at.map(RawValue::get))
}

pub(super) fn says_running(state: &str) -> bool {
    read_watched(state).0
}

/// A mark of what `Watched` reads of a state: 0 when nothing runs, else one that changes with it
/// (FNV-1a).
pub(super) fn watched(state: &str) -> u32 {
    let (running, expires) = read_watched(state);
    if !running && expires.is_none() {
        return 0;
    }
    let mark = expires
        .unwrap_or("")
        .bytes()
        .chain([u8::from(running)])
        .fold(0x811c_9dc5_u32, |hash, b| {
            (hash ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    mark.max(1)
}

/// One instance as the file writes it.
#[derive(Serialize)]
struct Kept<'a> {
    id: Id,
    #[serde(serialize_with = "raw_json::serialize")]
    state: &'a str,
    log: &'a VecDeque<RecipeLogEntry>,
}

/// One instance as the file is read: every field is checked by hand.
#[derive(Deserialize)]
struct KeptIn {
    id: Id,
    state: Option<Box<RawValue>>,
    log: Option<Vec<Box<RawValue>>>,
}

/// A log entry read: the instance is the entry's own, whatever the file says.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EntryIn {
    id: u64,
    #[serde(with = "crate::devices::iso")]
    timestamp: u64,
    message: Box<str>,
    level: solite_recipe_sdk::Level,
}

impl RecipeEngine {
    /// True when the state or the log of an instance changed, or one was deleted, since the file
    /// was last taken.
    pub fn kept_unsaved(&self) -> bool {
        self.removed_unsaved || self.slots.iter().any(|slot| slot.unsaved)
    }

    /// True when what a start reads back changed since the file was last taken: it is not to wait
    /// for the file's interval.
    pub fn kept_urgent(&self) -> bool {
        self.slots.iter().any(|slot| slot.urgent)
    }

    /// The file is about to be written: what is unsaved is now saved.
    pub fn take_kept(&mut self) {
        self.removed_unsaved = false;
        for slot in &mut self.slots {
            slot.unsaved = false;
            slot.urgent = false;
        }
    }

    /// The write failed: it is due again.
    pub fn mark_kept(&mut self) {
        self.removed_unsaved = true;
    }

    /// The size the file would have, in bytes, as written (escapes counted).
    fn kept_size(&self) -> usize {
        let mut counter = super::Counter(2);
        for slot in &self.slots {
            let _ = self.write_kept(&slot.instance.id, &mut counter);
            counter.0 += 1;
        }
        counter.0
    }

    /// Keeps the file under `MAX_KEPT_FILE_BYTES` as it is written (escapes counted, a line full
    /// of quotes or newlines is twice its length): while it would be over, the oldest log line of
    /// all the instances goes (the log ids grow, so the oldest is the smallest). The file is
    /// never written over the cap, so a start never ignores it for its size.
    pub(crate) fn fit_kept(&mut self) {
        let mut size = self.kept_size();
        while size > MAX_KEPT_FILE_BYTES {
            let oldest = self
                .slots
                .iter()
                .enumerate()
                .filter_map(|(i, slot)| slot.log.front().map(|entry| (entry.id, i)))
                .min();
            let Some((_, index)) = oldest else {
                return;
            };
            self.slots[index].log.pop_front();
            size = self.kept_size();
        }
    }

    /// The ids of the instances, in the order the file lists them.
    pub(crate) fn kept_ids(&self) -> Vec<Id> {
        self.slots.iter().map(|slot| slot.instance.id).collect()
    }

    /// Writes the entry of instance `id`: its state (the running one, else the one restored and
    /// not yet given, else none) and its log. False when the instance is gone.
    pub(crate) fn write_kept<W: Write>(&self, id: &Id, w: &mut W) -> io::Result<bool> {
        let Some(slot) = self.slots.iter().find(|slot| slot.instance.id == *id) else {
            return Ok(false);
        };
        // A running instance's state is asked of its recipe, this one instance at a time (spec 098:
        // the engine keeps no copy, and asking all of them at once would put them back in memory).
        let running = slot
            .running
            .as_ref()
            .and_then(|running| running.source.as_ref())
            .and_then(|source| source());
        let kept = Kept {
            id: *id,
            state: running
                .as_deref()
                .or(slot.restored.as_deref())
                .unwrap_or(NO_STATE),
            log: &slot.log,
        };
        serde_json::to_writer(w, &kept).map_err(io::Error::from)?;
        Ok(true)
    }

    /// Takes the file's text, before the instances start: for each instance of the engine, its
    /// state (a JSON object of at most `MAX_STATE_BYTES`) is kept for its first start and its
    /// last `MAX_LOG_ENTRIES` entries are its log; the log's ids go on after the highest read.
    /// An entry for no instance, or that is not whole, is dropped. The number of instances
    /// restored.
    pub fn restore_kept(&mut self, text: &str) -> usize {
        if text.len() > MAX_KEPT_FILE_BYTES {
            log::warn!("recipes: the kept state is {} bytes, ignored", text.len());
            return 0;
        }
        let items: Vec<Box<RawValue>> = match serde_json::from_str(text) {
            Ok(items) => items,
            Err(e) => {
                log::warn!("recipes: the kept state is not readable, ignored: {e}");
                return 0;
            }
        };
        let mut restored = 0;
        let mut seen: Vec<Id> = Vec::new();
        for item in items {
            let Ok(kept) = serde_json::from_str::<KeptIn>(item.get()) else {
                log::warn!("recipes: an entry of the kept state is not whole, dropped");
                continue;
            };
            let Some(slot) = self.slots.iter_mut().find(|s| s.instance.id == kept.id) else {
                continue;
            };
            // An id seen twice keeps its last entry only, so the bounds of one instance hold.
            if seen.contains(&kept.id) {
                slot.log.clear();
                slot.restored = None;
                slot.watched = 0;
                restored -= 1;
            }
            seen.push(kept.id);
            // A disabled instance has no state, whatever a file written before the disable says: the
            // file is then to be written again.
            let state = kept.state.as_deref().map(RawValue::get);
            slot.unsaved |= !slot.instance.enabled && state.is_some_and(|state| state != NO_STATE);
            if slot.instance.enabled
                && let Some(state) = kept.state.as_deref().map(RawValue::get)
                && state.len() <= MAX_STATE_BYTES
                && state != NO_STATE
                && state.starts_with('{')
                && serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(state).is_ok()
            {
                slot.restored = Some(state.into());
                slot.watched = watched(state);
            }
            let entries: Vec<EntryIn> = kept
                .log
                .unwrap_or_default()
                .iter()
                .filter_map(|raw| serde_json::from_str(raw.get()).ok())
                .collect();
            let skip = entries.len().saturating_sub(MAX_LOG_ENTRIES);
            for entry in entries.into_iter().skip(skip) {
                self.next_log_id = self.next_log_id.max(entry.id.min(u64::from(u32::MAX)));
                slot.log.push_back(RecipeLogEntry {
                    id: entry.id,
                    instance_id: slot.instance.id,
                    timestamp: entry.timestamp,
                    message: cut(&entry.message, MAX_LOG_MESSAGE_BYTES).into(),
                    level: entry.level,
                });
            }
            restored += 1;
        }
        restored
    }
}
