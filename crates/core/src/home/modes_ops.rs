//! The modes on the home (spec 061): their change flag for the saver, their live events
//! (Sowel's `mode.*`), the file's cursor.

use super::{Home, ListCursor, new_id};
use crate::devices::{Id, Random};
use crate::failure::Outcome;
use crate::live::{EngineEvent, Topic};
use crate::modes::{Mode, ModeUpdate, Modes, NewMode};

impl Home {
    pub fn modes(&self) -> &Modes {
        &self.modes
    }

    /// The modes read from `modes.json`; `repaired`: something was dropped, so the file is to be
    /// written again.
    pub fn load_modes(&mut self, modes: Modes, repaired: bool) {
        self.modes = modes;
        self.modes_changed |= repaired;
    }

    pub fn create_mode(&mut self, input: NewMode, now: u64, random: Random) -> Outcome<Mode> {
        let id = new_id(random)?;
        let mode = self.modes.create(input, now, id)?;
        self.modes_changed = true;
        self.live.emit(Topic::Modes, || EngineEvent::ModeCreated {
            mode: mode.clone(),
        });
        Ok(mode)
    }

    pub fn update_mode(&mut self, id: &str, input: ModeUpdate, now: u64) -> Outcome<Mode> {
        let (mode, off) = self.modes.update(id, input, now)?;
        self.modes_changed = true;
        for other in off {
            self.live
                .emit(Topic::Modes, || EngineEvent::ModeDeactivated {
                    mode_id: other.id,
                    mode_name: other.name,
                });
        }
        self.live.emit(Topic::Modes, || EngineEvent::ModeUpdated {
            mode: mode.clone(),
        });
        Ok(mode)
    }

    pub fn delete_mode(&mut self, id: &str) -> Outcome<()> {
        let mode = self.modes.delete(id)?;
        self.modes_changed = true;
        self.drop_impacts(|i| i.mode_id == mode.id);
        self.live.emit(Topic::Modes, || EngineEvent::ModeRemoved {
            mode_id: mode.id,
            mode_name: mode.name,
        });
        Ok(())
    }

    /// Activates or deactivates a mode (Sowel's `activateMode` and `deactivateMode`): the events
    /// are sent, and the file marked, only when the state changed. Activating a grouped mode
    /// sends one `mode.deactivated` for each other active mode of its group first (nothing of
    /// theirs runs), then runs the mode's impacts, then sends `mode.activated` (Sowel's order).
    /// Turning a mode off runs nothing. The call sites that turn a mode on: this method, called by
    /// `POST /modes/:id/activate` only (`apply_mode_to_zone` runs one impact without turning a
    /// mode on).
    pub fn set_mode_active(&mut self, id: &str, active: bool, now: u64) -> Outcome<()> {
        let changes = self.modes.set_active(id, active, now)?;
        if !changes.is_empty() {
            self.modes_changed = true;
        }
        for (mode, on) in changes {
            if on {
                let count = self.run_mode_impacts(&mode, now);
                log::info!("mode {} activated, {count} impacts run", mode.name);
            }
            self.live.emit(Topic::Modes, || {
                if on {
                    EngineEvent::ModeActivated {
                        mode_id: mode.id,
                        mode_name: mode.name,
                    }
                } else {
                    EngineEvent::ModeDeactivated {
                        mode_id: mode.id,
                        mode_name: mode.name,
                    }
                }
            });
        }
        Ok(())
    }

    /// Every mode deleted, each with its event (the factory reset).
    pub(super) fn delete_all_modes(&mut self) {
        let ids: Vec<Id> = self.modes.list().iter().map(|m| m.id).collect();
        for id in ids {
            if let Err(e) = self.delete_mode(&id.to_string()) {
                log::warn!("factory reset: mode {id}: {}", e.message);
            }
        }
        self.remove_impacts_file();
    }

    /// True when the modes changed since they were last taken.
    pub fn modes_changed(&self) -> bool {
        self.modes_changed
    }

    /// `modes.json` as a cursor if the modes changed, and the flag cleared.
    pub fn take_modes_cursor(&mut self) -> Option<ListCursor> {
        if !self.modes_changed {
            return None;
        }
        self.modes_changed = false;
        Some(ListCursor::saved_modes(self))
    }

    pub fn mark_modes_changed(&mut self) {
        self.modes_changed = true;
    }
}
