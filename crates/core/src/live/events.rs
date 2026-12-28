//! Sowel's `EngineEvent`s that Solite sends over the WebSocket, with Sowel's names and
//! fields (`src/shared/types.ts` T:1819-1974). The events of what Solite does not have
//! (modes, activity, energy, most of system...) are not here: see decision D18.

use serde::Serialize;
use serde_json::Value;

use super::topics::{Topic, topic_of_type};
use crate::devices::{Device, DeviceStatus, Id};
use crate::equipments::{Equipment, EquipmentStatus};
use crate::modes::Mode;
use crate::orders::OrderSource;
use crate::zones::Zone;
use crate::zones::aggregate::ZoneAggregatedData;

/// An event as Sowel's bus carries it: `type` first, then the fields, in camelCase. Built only
/// when a connected client listens to its topic, serialized once, shared by the clients.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum EngineEvent {
    /// A device the home did not have: Sowel's `device.discovered`, the `Device` without its
    /// data and orders (`Device` serialises as `GET /devices/:id` gives it, minus those two).
    #[serde(rename = "device.discovered")]
    DeviceDiscovered { device: Device },
    /// A device renamed or moved to a zone: the whole `Device` as `device.discovered` carries it.
    /// Solite's own (D129): Sowel's bus has no event for a device's name, and the Sowel the box
    /// is attached to mirrors the name from this one (spec 110's review).
    #[serde(rename = "device.updated")]
    DeviceUpdated { device: Device },
    #[serde(rename = "device.removed")]
    DeviceRemoved { device_id: Id, device_name: String },
    #[serde(rename = "device.status_changed")]
    DeviceStatusChanged {
        device_id: Id,
        device_name: String,
        status: DeviceStatus,
    },
    #[serde(rename = "device.data.updated")]
    DeviceDataUpdated {
        device_id: Id,
        device_name: String,
        data_id: Id,
        key: String,
        value: Value,
        previous: Value,
        /// ISO 8601. Sowel's optional `sourceTimestamp` is not sent.
        timestamp: String,
    },
    #[serde(rename = "zone.created")]
    ZoneCreated { zone: Zone },
    #[serde(rename = "zone.updated")]
    ZoneUpdated { zone: Zone },
    #[serde(rename = "zone.removed")]
    ZoneRemoved { zone_id: Id, zone_name: String },
    #[serde(rename = "zone.data.changed")]
    ZoneDataChanged {
        zone_id: Id,
        aggregated_data: Box<ZoneAggregatedData>,
    },
    #[serde(rename = "mode.created")]
    ModeCreated { mode: Mode },
    #[serde(rename = "mode.updated")]
    ModeUpdated { mode: Mode },
    #[serde(rename = "mode.removed")]
    ModeRemoved { mode_id: Id, mode_name: String },
    #[serde(rename = "mode.activated")]
    ModeActivated { mode_id: Id, mode_name: String },
    #[serde(rename = "mode.deactivated")]
    ModeDeactivated { mode_id: Id, mode_name: String },
    #[serde(rename = "equipment.created")]
    EquipmentCreated { equipment: Equipment },
    #[serde(rename = "equipment.updated")]
    EquipmentUpdated { equipment: Equipment },
    #[serde(rename = "equipment.removed")]
    EquipmentRemoved {
        equipment_id: Id,
        equipment_name: String,
        zone_id: Id,
    },
    #[serde(rename = "equipment.data.changed")]
    EquipmentDataChanged {
        equipment_id: Id,
        alias: String,
        value: Value,
        /// Omitted from the JSON when absent (Sowel's `previous: undefined`, the derived gate state).
        #[serde(skip_serializing_if = "Option::is_none")]
        previous: Option<Value>,
    },
    #[serde(rename = "equipment.status.changed")]
    EquipmentStatusChanged {
        equipment_id: Id,
        equipment_name: String,
        old_status: EquipmentStatus,
        new_status: EquipmentStatus,
    },
    #[serde(rename = "equipment.order.executed")]
    EquipmentOrderExecuted {
        equipment_id: Id,
        order_alias: String,
        value: Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<OrderSource>,
        /// Sowel's `partOf` (spec 094): the logical order a relay step belongs to (`speed`).
        #[serde(skip_serializing_if = "Option::is_none")]
        part_of: Option<&'static str>,
        /// Sowel's `composite: true`: the summary of a logical order or of its steps; omitted
        /// otherwise.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        composite: bool,
    },
    #[serde(rename = "equipment.order.failed")]
    EquipmentOrderFailed {
        equipment_id: Id,
        order_alias: String,
        value: Value,
        error: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<OrderSource>,
    },
    #[serde(rename = "recipe.instance.created")]
    RecipeInstanceCreated { instance_id: Id, recipe_id: String },
    #[serde(rename = "recipe.instance.removed")]
    RecipeInstanceRemoved { instance_id: Id, recipe_id: String },
    #[serde(rename = "recipe.instance.started")]
    RecipeInstanceStarted { instance_id: Id, recipe_id: String },
    #[serde(rename = "recipe.instance.stopped")]
    RecipeInstanceStopped { instance_id: Id, recipe_id: String },
    #[serde(rename = "recipe.instance.state.changed")]
    RecipeInstanceStateChanged { instance_id: Id, recipe_id: String },
    #[serde(rename = "recipe.instance.error")]
    RecipeInstanceError {
        instance_id: Id,
        recipe_id: String,
        error: String,
    },
    /// The keys of an accepted `PUT /settings`, or those an import changed (topic `system`).
    #[serde(rename = "settings.changed")]
    SettingsChanged { keys: Vec<String> },
    /// The root zone's sun data changed (topic `system`).
    #[serde(rename = "sunlight.changed")]
    SunlightChanged,
    /// The box was attached to a Sowel or detached (topic `system`); Solite's own (spec 064), so
    /// that an open page's card follows an attach made from Sowel's side.
    #[serde(rename = "system.sowel.changed")]
    SowelChanged { attached: bool },
    /// A release newer than the running one was found by a check (topic `system`); Sowel's
    /// `system.update.available` (`src/shared/types.ts`).
    #[serde(rename = "system.update.available")]
    UpdateAvailable {
        current: String,
        latest: String,
        release_url: String,
    },
    /// A step of an update being received and installed (at most about every 10 %); Sowel's
    /// `system.update.progress`.
    #[serde(rename = "system.update.progress")]
    UpdateProgress { step: String, message: String },
    /// An update that failed; Sowel's `system.update.error`. `operation` is `update` (the box's
    /// restart has no failure to report).
    #[serde(rename = "system.update.error")]
    UpdateError { error: String, operation: String },
}

impl EngineEvent {
    /// The `type` of every event Solite sends, in the order of the enum. A unit test proves it
    /// complete (one name per variant); the contract check (spec 027) compares it with Sowel's.
    pub const NAMES: &'static [&'static str] = &[
        "device.discovered",
        "device.updated",
        "device.removed",
        "device.status_changed",
        "device.data.updated",
        "zone.created",
        "zone.updated",
        "zone.removed",
        "zone.data.changed",
        "mode.created",
        "mode.updated",
        "mode.removed",
        "mode.activated",
        "mode.deactivated",
        "equipment.created",
        "equipment.updated",
        "equipment.removed",
        "equipment.data.changed",
        "equipment.status.changed",
        "equipment.order.executed",
        "equipment.order.failed",
        "recipe.instance.created",
        "recipe.instance.removed",
        "recipe.instance.started",
        "recipe.instance.stopped",
        "recipe.instance.state.changed",
        "recipe.instance.error",
        "settings.changed",
        "sunlight.changed",
        "system.sowel.changed",
        "system.update.available",
        "system.update.progress",
        "system.update.error",
    ];

    /// The `type` field.
    pub fn type_name(&self) -> &'static str {
        match self {
            EngineEvent::DeviceDiscovered { .. } => "device.discovered",
            EngineEvent::DeviceUpdated { .. } => "device.updated",
            EngineEvent::DeviceRemoved { .. } => "device.removed",
            EngineEvent::DeviceStatusChanged { .. } => "device.status_changed",
            EngineEvent::DeviceDataUpdated { .. } => "device.data.updated",
            EngineEvent::ZoneCreated { .. } => "zone.created",
            EngineEvent::ZoneUpdated { .. } => "zone.updated",
            EngineEvent::ZoneRemoved { .. } => "zone.removed",
            EngineEvent::ZoneDataChanged { .. } => "zone.data.changed",
            EngineEvent::ModeCreated { .. } => "mode.created",
            EngineEvent::ModeUpdated { .. } => "mode.updated",
            EngineEvent::ModeRemoved { .. } => "mode.removed",
            EngineEvent::ModeActivated { .. } => "mode.activated",
            EngineEvent::ModeDeactivated { .. } => "mode.deactivated",
            EngineEvent::EquipmentCreated { .. } => "equipment.created",
            EngineEvent::EquipmentUpdated { .. } => "equipment.updated",
            EngineEvent::EquipmentRemoved { .. } => "equipment.removed",
            EngineEvent::EquipmentDataChanged { .. } => "equipment.data.changed",
            EngineEvent::EquipmentStatusChanged { .. } => "equipment.status.changed",
            EngineEvent::EquipmentOrderExecuted { .. } => "equipment.order.executed",
            EngineEvent::EquipmentOrderFailed { .. } => "equipment.order.failed",
            EngineEvent::RecipeInstanceCreated { .. } => "recipe.instance.created",
            EngineEvent::RecipeInstanceRemoved { .. } => "recipe.instance.removed",
            EngineEvent::RecipeInstanceStarted { .. } => "recipe.instance.started",
            EngineEvent::RecipeInstanceStopped { .. } => "recipe.instance.stopped",
            EngineEvent::RecipeInstanceStateChanged { .. } => "recipe.instance.state.changed",
            EngineEvent::RecipeInstanceError { .. } => "recipe.instance.error",
            EngineEvent::SettingsChanged { .. } => "settings.changed",
            EngineEvent::SunlightChanged => "sunlight.changed",
            EngineEvent::SowelChanged { .. } => "system.sowel.changed",
            EngineEvent::UpdateAvailable { .. } => "system.update.available",
            EngineEvent::UpdateProgress { .. } => "system.update.progress",
            EngineEvent::UpdateError { .. } => "system.update.error",
        }
    }

    /// The topic a client must have subscribed to for this event.
    pub fn topic(&self) -> Topic {
        topic_of_type(self.type_name())
    }

    /// Sowel's dedup key (`src/api/websocket.ts` W:249-289): of two events with the same key in
    /// one batch, only the last is sent. The other events are never deduped.
    pub fn dedup_key(&self) -> Option<String> {
        match self {
            EngineEvent::DeviceDataUpdated { device_id, key, .. } => {
                Some(format!("d:{device_id}:{key}"))
            }
            EngineEvent::DeviceStatusChanged { device_id, .. } => Some(format!("ds:{device_id}")),
            EngineEvent::EquipmentDataChanged {
                equipment_id,
                alias,
                ..
            } => Some(format!("e:{equipment_id}:{alias}")),
            EngineEvent::EquipmentStatusChanged { equipment_id, .. } => {
                Some(format!("es:{equipment_id}"))
            }
            EngineEvent::ZoneDataChanged { zone_id, .. } => Some(format!("z:{zone_id}")),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::devices::{Devices, PowerSource};
    use crate::equipments::Equipments;
    use crate::zones::Zones;
    use crate::zones::aggregate::compute;

    /// A number per variant, by a `match` with no wildcard: a variant added to `EngineEvent`
    /// does not compile until it has an arm here, and then the test below makes the author give
    /// it a sample and a name in `NAMES`.
    fn index(event: &EngineEvent) -> usize {
        match event {
            EngineEvent::DeviceDiscovered { .. } => 0,
            EngineEvent::DeviceUpdated { .. } => 1,
            EngineEvent::DeviceRemoved { .. } => 2,
            EngineEvent::DeviceStatusChanged { .. } => 3,
            EngineEvent::DeviceDataUpdated { .. } => 4,
            EngineEvent::ZoneCreated { .. } => 5,
            EngineEvent::ZoneUpdated { .. } => 6,
            EngineEvent::ZoneRemoved { .. } => 7,
            EngineEvent::ZoneDataChanged { .. } => 8,
            EngineEvent::ModeCreated { .. } => 9,
            EngineEvent::ModeUpdated { .. } => 10,
            EngineEvent::ModeRemoved { .. } => 11,
            EngineEvent::ModeActivated { .. } => 12,
            EngineEvent::ModeDeactivated { .. } => 13,
            EngineEvent::EquipmentCreated { .. } => 14,
            EngineEvent::EquipmentUpdated { .. } => 15,
            EngineEvent::EquipmentRemoved { .. } => 16,
            EngineEvent::EquipmentDataChanged { .. } => 17,
            EngineEvent::EquipmentStatusChanged { .. } => 18,
            EngineEvent::EquipmentOrderExecuted { .. } => 19,
            EngineEvent::EquipmentOrderFailed { .. } => 20,
            EngineEvent::RecipeInstanceCreated { .. } => 21,
            EngineEvent::RecipeInstanceRemoved { .. } => 22,
            EngineEvent::RecipeInstanceStarted { .. } => 23,
            EngineEvent::RecipeInstanceStopped { .. } => 24,
            EngineEvent::RecipeInstanceStateChanged { .. } => 25,
            EngineEvent::RecipeInstanceError { .. } => 26,
            EngineEvent::SettingsChanged { .. } => 27,
            EngineEvent::SunlightChanged => 28,
            EngineEvent::SowelChanged { .. } => 29,
            EngineEvent::UpdateAvailable { .. } => 30,
            EngineEvent::UpdateProgress { .. } => 31,
            EngineEvent::UpdateError { .. } => 32,
        }
    }

    /// How many arms `index` has: one more than its last number.
    const VARIANTS: usize = 33;

    /// One event of each variant, in the order of `index`.
    fn samples() -> Vec<EngineEvent> {
        let id = Id::ROOT_ZONE;
        let device = Device {
            id,
            source_device_id: "0x00124b0012345601".into(),
            name: "Device".into(),
            manufacturer: None,
            model: None,
            zone_id: None,
            status: DeviceStatus::Online,
            power_source: PowerSource::Mains,
            last_seen: None,
            created_at: 0,
            updated_at: 0,
        };
        let (zones, _) = Zones::from_list(Vec::new(), 0);
        let zone = zones.list()[0].clone();
        let mode = Mode {
            id,
            name: "Mode".into(),
            icon: None,
            description: None,
            group: None,
            active: false,
            activated_at: None,
            created_at: 0,
            updated_at: 0,
        };
        let equipment = Equipment {
            id,
            name: "Equipment".into(),
            zone_id: id,
            kind: crate::equipments::EquipmentType::Sensor,
            icon: None,
            description: None,
            enabled: true,
            created_at: 0,
            updated_at: 0,
            extras: None,
            choices: Default::default(),
        };
        let aggregated = compute(&zones, &Equipments::new(), &Devices::new(), 0)
            .into_iter()
            .next()
            .map(|(_, data)| data)
            .expect("the root zone has an aggregate");
        let text = String::new;
        vec![
            EngineEvent::DeviceDiscovered {
                device: device.clone(),
            },
            EngineEvent::DeviceUpdated { device },
            EngineEvent::DeviceRemoved {
                device_id: id,
                device_name: text(),
            },
            EngineEvent::DeviceStatusChanged {
                device_id: id,
                device_name: text(),
                status: DeviceStatus::Offline,
            },
            EngineEvent::DeviceDataUpdated {
                device_id: id,
                device_name: text(),
                data_id: id,
                key: text(),
                value: Value::Null,
                previous: Value::Null,
                timestamp: text(),
            },
            EngineEvent::ZoneCreated { zone: zone.clone() },
            EngineEvent::ZoneUpdated { zone },
            EngineEvent::ZoneRemoved {
                zone_id: id,
                zone_name: text(),
            },
            EngineEvent::ZoneDataChanged {
                zone_id: id,
                aggregated_data: Box::new(aggregated),
            },
            EngineEvent::ModeCreated { mode: mode.clone() },
            EngineEvent::ModeUpdated { mode },
            EngineEvent::ModeRemoved {
                mode_id: id,
                mode_name: text(),
            },
            EngineEvent::ModeActivated {
                mode_id: id,
                mode_name: text(),
            },
            EngineEvent::ModeDeactivated {
                mode_id: id,
                mode_name: text(),
            },
            EngineEvent::EquipmentCreated {
                equipment: equipment.clone(),
            },
            EngineEvent::EquipmentUpdated { equipment },
            EngineEvent::EquipmentRemoved {
                equipment_id: id,
                equipment_name: text(),
                zone_id: id,
            },
            EngineEvent::EquipmentDataChanged {
                equipment_id: id,
                alias: text(),
                value: Value::Null,
                previous: None,
            },
            EngineEvent::EquipmentStatusChanged {
                equipment_id: id,
                equipment_name: text(),
                old_status: EquipmentStatus::Online,
                new_status: EquipmentStatus::Offline,
            },
            EngineEvent::EquipmentOrderExecuted {
                equipment_id: id,
                order_alias: text(),
                value: Value::Null,
                source: None,
                part_of: None,
                composite: false,
            },
            EngineEvent::EquipmentOrderFailed {
                equipment_id: id,
                order_alias: text(),
                value: Value::Null,
                error: text(),
                source: None,
            },
            EngineEvent::RecipeInstanceCreated {
                instance_id: id,
                recipe_id: text(),
            },
            EngineEvent::RecipeInstanceRemoved {
                instance_id: id,
                recipe_id: text(),
            },
            EngineEvent::RecipeInstanceStarted {
                instance_id: id,
                recipe_id: text(),
            },
            EngineEvent::RecipeInstanceStopped {
                instance_id: id,
                recipe_id: text(),
            },
            EngineEvent::RecipeInstanceStateChanged {
                instance_id: id,
                recipe_id: text(),
            },
            EngineEvent::RecipeInstanceError {
                instance_id: id,
                recipe_id: text(),
                error: text(),
            },
            EngineEvent::SettingsChanged { keys: Vec::new() },
            EngineEvent::SunlightChanged,
            EngineEvent::SowelChanged { attached: true },
            EngineEvent::UpdateAvailable {
                current: "0.7.0".into(),
                latest: "0.8.0".into(),
                release_url: "https://example.org/r".into(),
            },
            EngineEvent::UpdateProgress {
                step: "writing".into(),
                message: "Writing the update: 10 %".into(),
            },
            EngineEvent::UpdateError {
                error: "Truncated update".into(),
                operation: "update".into(),
            },
        ]
    }

    #[test]
    fn names_lists_one_name_per_variant() {
        let samples = samples();
        assert_eq!(samples.len(), VARIANTS, "a sample per variant");
        for (position, event) in samples.iter().enumerate() {
            assert_eq!(
                index(event),
                position,
                "samples follow the order of `index`"
            );
            assert_eq!(
                EngineEvent::NAMES[position],
                event.type_name(),
                "NAMES[{position}] is the `type` of its variant"
            );
            // The name written on the wire is the one listed.
            let wire = serde_json::to_value(event).expect("an event serialises");
            assert_eq!(wire["type"], event.type_name());
        }
        assert_eq!(
            EngineEvent::NAMES.len(),
            VARIANTS,
            "no name without a variant"
        );
    }
}
