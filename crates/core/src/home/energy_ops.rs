//! The energy counters in the home (spec 096): the meters are checked after every change of the
//! equipments or the devices, credited from each counter report and turned at each turn of the
//! engine; their JSON is what the saver writes to `energy.json`.

use super::Home;
use crate::devices::Id;
use crate::energy::emit_group;
use crate::equipments::ComputedDataEntry;
use crate::home::cursor::ListCursor;

impl Home {
    /// The places of the meters are checked (R1.3) after a change of the equipments or the
    /// devices. A meter that takes a place is sent to the clients that listen.
    pub(super) fn reconcile_energy(&mut self, now: u64) {
        let Home {
            energy,
            equipments,
            devices,
            live,
            history,
            ..
        } = self;
        // Something may have been removed: a full history looks for a place to free again.
        history.removal_seen();
        energy.reconcile(equipments, devices, now, &mut |m| emit_group(live, m));
    }

    /// One turn of the engine: ended periods closed, the clock's wait credited, events due sent.
    pub(super) fn tick_energy(&mut self, now: u64) {
        let zone = self.settings.time_zone();
        let Home {
            energy,
            equipments,
            devices,
            live,
            ..
        } = self;
        let counter = |device: &Id| {
            devices
                .get_by_id(device)
                .and_then(|d| d.data.iter().find(|d| d.key == "energy_total"))
                .and_then(|d| d.value.as_f64())
        };
        energy.tick(now, &zone, equipments, &counter, &mut |m| {
            emit_group(live, m);
        });
    }

    /// Sowel's `computedData` of an equipment: its energy counters when it is a tracked meter.
    pub fn computed_data(&self, equipment: &Id, now: u64) -> Option<Vec<ComputedDataEntry>> {
        self.energy.computed(equipment, now)
    }

    /// The tracked meters.
    pub fn energy(&self) -> &crate::energy::Meters {
        &self.energy
    }

    /// `energy.json` as it is now.
    pub fn energy_json(&self) -> String {
        self.energy.to_json()
    }

    /// True when `energy.json` has something to write.
    pub fn energy_unsaved(&self) -> bool {
        self.energy.unsaved()
    }

    /// True when the content is due at the next turn (a meter took its place).
    pub fn energy_urgent(&self) -> bool {
        self.energy.urgent()
    }

    /// `energy.json` as a cursor, and what is unsaved cleared; `None` when nothing changed.
    pub fn take_energy_cursor(&mut self) -> Option<ListCursor> {
        self.energy.take().then(|| ListCursor::saved_energy(self))
    }

    pub fn mark_energy_unsaved(&mut self) {
        self.energy.mark_unsaved();
    }

    /// The meters read from `energy.json` (`None`: no file), after the devices and the equipments
    /// are loaded, then the places checked. Never fails: a file that cannot be used is logged and
    /// every meter starts at 0.
    pub fn load_energy(&mut self, text: Option<&str>, now: u64) {
        if let Some(text) = text
            && let Err(reason) = self.energy.load(text, &self.equipments, &self.devices)
        {
            log::warn!("energy: file ignored: {reason}");
        }
        // The readings the devices hold at the start may be old: no meter starts from them.
        self.energy.trust_counters(false);
        self.reconcile_energy(now);
        self.energy.trust_counters(true);
    }

    /// The factory reset removes `energy.json` and empties the meters (R5.1). A failure to remove
    /// (a backup is reading the files) is logged: the load skips the entries of equipments that
    /// are gone.
    pub(super) fn reset_energy(&mut self) {
        self.energy.clear();
        let Some(storage) = self.impact_storage() else {
            return;
        };
        let state = self.backup_state();
        let Some(_writing) = state.try_write().filter(|_| !state.is_pending()) else {
            log::warn!("energy: file not deleted, a backup or a restore is on");
            return;
        };
        if let Err(reason) = storage.remove(crate::engine::ENERGY_FILE) {
            log::warn!("energy: file not deleted: {reason}");
        }
    }
}
