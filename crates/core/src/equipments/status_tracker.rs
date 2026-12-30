//! The last status of each equipment, to tell when one changes: Sowel's `EquipmentStatusTracker`
//! (`src/equipments/equipment-status-tracker.ts`). The first time an equipment is seen its status
//! is only remembered: no event.

use super::view::{resolve, status_of};
use super::{EquipmentStatus, EquipmentType, Equipments, MAX_EQUIPMENTS, StoredEquipment};
use crate::devices::{DeviceStatus, Devices, Id};

/// A status that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub equipment: Id,
    pub name: String,
    pub old: EquipmentStatus,
    pub new: EquipmentStatus,
}

/// The statuses seen last, at most one per equipment (so at most `MAX_EQUIPMENTS`), each with
/// whether a contact of a gate was offline then.
#[derive(Debug, Default)]
pub struct StatusTracker {
    last: Vec<(Id, Seen)>,
}

/// What was last seen of one equipment, the two packed in a byte (memory ceiling: no byte more
/// per equipment than the status alone).
#[derive(Debug, Clone, Copy)]
struct Seen(u8);

/// The bit of `Seen` that says a contact's device was offline; the others are the status.
const LOST: u8 = 0x80;

impl Seen {
    fn new(status: EquipmentStatus) -> Seen {
        Seen(status as u8)
    }

    fn lost(self) -> bool {
        self.0 & LOST != 0
    }

    fn status(self) -> EquipmentStatus {
        [
            EquipmentStatus::Online,
            EquipmentStatus::Offline,
            EquipmentStatus::Degraded,
        ]
        .into_iter()
        .find(|status| *status as u8 == self.0 & !LOST)
        .unwrap_or(EquipmentStatus::Online)
    }

    fn set_status(&mut self, status: EquipmentStatus) {
        self.0 = status as u8 | self.0 & LOST;
    }
}

/// Whether a `contact_door` of a gate is on a device that is offline.
fn lost_contact(devices: &Devices, item: &StoredEquipment) -> bool {
    item.equipment.kind == EquipmentType::Gate
        && item
            .data_bindings
            .iter()
            .filter_map(|binding| resolve(devices, binding))
            .any(|(device, data)| {
                data.category == "contact_door" && device.status == DeviceStatus::Offline
            })
}

impl StatusTracker {
    pub fn new() -> Self {
        StatusTracker::default()
    }

    /// Forgets an equipment (it was deleted).
    pub fn forget(&mut self, equipment: &Id) {
        self.last.retain(|(id, _)| id != equipment);
    }

    /// Compares the status of every equipment as of `now` with the last seen, remembers the new
    /// ones, and returns the changes (none for an equipment seen for the first time).
    pub fn check(
        &mut self,
        devices: &Devices,
        equipments: &Equipments,
        now: u64,
    ) -> Vec<Transition> {
        let mut changes = Vec::new();
        for item in equipments.list() {
            let id = item.equipment.id;
            // Looked up binding by binding, no index: an index of every data would be the largest
            // allocation of a recompute.
            let (status, _) = status_of(devices, item, now);
            match self.last.iter().position(|(known, _)| *known == id) {
                Some(at) if self.last[at].1.status() == status => {}
                Some(at) => {
                    changes.push(Transition {
                        equipment: id,
                        name: item.equipment.name.to_string(),
                        old: self.last[at].1.status(),
                        new: status,
                    });
                    self.last[at].1.set_status(status);
                }
                None if self.last.len() < MAX_EQUIPMENTS => self.last.push((id, Seen::new(status))),
                None => {}
            }
        }
        // An equipment that is gone (deleted in a way that did not say so) is forgotten.
        self.last
            .retain(|(id, _)| equipments.list().iter().any(|e| e.equipment.id == *id));
        changes
    }

    /// The gates of which a contact's device went offline, or came back, since the last call:
    /// their derived state may have changed with no reading. Call it after `check`.
    pub fn check_contacts(&mut self, devices: &Devices, equipments: &Equipments) -> Vec<Id> {
        let mut changed = Vec::new();
        for item in equipments.list() {
            let id = item.equipment.id;
            let lost = lost_contact(devices, item);
            if let Some((_, seen)) = self.last.iter_mut().find(|(known, _)| *known == id)
                && seen.lost() != lost
            {
                seen.0 ^= LOST;
                changed.push(id);
            }
        }
        changed
    }
}
