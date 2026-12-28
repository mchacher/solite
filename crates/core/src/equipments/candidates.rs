//! The functional channels of a device for an equipment type, ported from
//! `ui/src/lib/binding-candidates.ts` (Sowel's `computeBindingCandidates`), so that the proposals
//! plan a device as the equipment form does (spec 123). The two are held together by
//! `tests/fixtures/binding-plans.json`. The box's data and orders have no enum values: an ON/OFF
//! enum order has no case, and a door's end-state word is found by its key only.
//!
//! Built on demand from a device's data and orders, never kept: at most one channel per order.

use super::EquipmentType;
use super::rules;
use crate::devices::{DeviceData, DeviceOrder};

/// One channel: the keys of the data and orders that make one equipment's bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate<'a> {
    pub id: &'a str,
    pub data_keys: Vec<&'a str>,
    pub order_keys: Vec<&'a str>,
}

/// The types whose bindings are those of one channel (`CANDIDATE_BASED_TYPES`).
pub fn candidate_based(kind: EquipmentType) -> bool {
    matches!(
        kind,
        EquipmentType::LightOnoff
            | EquipmentType::LightDimmable
            | EquipmentType::LightColor
            | EquipmentType::Switch
            | EquipmentType::Shutter
            | EquipmentType::PoolPump
            | EquipmentType::Awning
            | EquipmentType::Door
            | EquipmentType::PoolCover
            | EquipmentType::Gate
            | EquipmentType::Vmc
    )
}

/// The key-driven types that bind one output of a multi-output relay (`ONE_OUTPUT_TYPES`,
/// decision D148).
pub fn one_output(kind: EquipmentType) -> bool {
    matches!(
        kind,
        EquipmentType::Heater | EquipmentType::WaterHeater | EquipmentType::WaterValve
    )
}

/// Whether a reading is a door's end state: it carries the move order's own key.
pub fn is_door_end_state(data: &DeviceData, move_order_keys: &[&str]) -> bool {
    data.category != "shutter_position" && move_order_keys.contains(&&*data.key)
}

/// The data of a key, as the device holds it.
fn data_key<'a>(data: &'a [DeviceData], key: &str) -> Option<&'a str> {
    data.iter().find(|d| d.key == key).map(|d| &*d.key)
}

/// One channel per on/off order, with the data of the same key.
fn on_off_channels<'a>(data: &'a [DeviceData], orders: &'a [DeviceOrder]) -> Vec<Candidate<'a>> {
    orders
        .iter()
        .filter(|o| rules::is_on_off_order(o))
        .map(|o| Candidate {
            id: &o.key,
            data_keys: data_key(data, &o.key).into_iter().collect(),
            order_keys: vec![&o.key],
        })
        .collect()
}

/// An order that can trigger a gate (Sowel's `isGateTriggerOrder`).
fn is_gate_trigger(order: &DeviceOrder) -> bool {
    rules::is_on_off_order(order)
        || matches!(
            &*order.key,
            "R1" | "R2" | "R3" | "R4" | "command" | "gate_trigger"
        )
        || order.category.as_deref() == Some("gate_trigger")
}

/// The channels of a device for a type: empty for a type that is neither candidate-based nor a
/// one-output type on a device with several channels, nor a meter or an appliance (one channel).
pub fn candidates<'a>(
    kind: EquipmentType,
    data: &'a [DeviceData],
    orders: &'a [DeviceOrder],
) -> Vec<Candidate<'a>> {
    match kind {
        EquipmentType::Switch | EquipmentType::PoolPump | EquipmentType::LightOnoff => {
            on_off_channels(data, orders)
        }
        EquipmentType::Heater | EquipmentType::WaterHeater | EquipmentType::WaterValve => {
            let channels = on_off_channels(data, orders);
            if channels.len() > 1 {
                channels
            } else {
                Vec::new()
            }
        }
        EquipmentType::LightDimmable | EquipmentType::LightColor => {
            // An on/off order, with the brightness orders and the data of the same keys, and for a
            // colour light the colour temperature and colour orders (their data are not taken).
            let is_temp =
                |key: &str| key.contains("color_temp") || key.contains("color_temperature");
            let mut channels = on_off_channels(data, orders);
            for channel in &mut channels {
                for order in orders.iter().filter(|o| o.key.contains("brightness")) {
                    channel.order_keys.push(&order.key);
                    channel.data_keys.extend(data_key(data, &order.key));
                }
                if kind == EquipmentType::LightColor {
                    let temperature = orders.iter().filter(|o| is_temp(&o.key));
                    let colour = orders.iter().filter(|o| {
                        o.key == "color" || (o.key.contains("color_") && !is_temp(&o.key))
                    });
                    channel
                        .order_keys
                        .extend(temperature.chain(colour).map(|o| &*o.key));
                }
            }
            channels
        }
        EquipmentType::Vmc => {
            // One channel for the device: its first two on/off orders by key.
            let order_keys: Vec<&str> = rules::vmc_roles(orders)
                .iter()
                .filter_map(|(key, _)| orders.iter().find(|o| *o.key == **key).map(|o| &*o.key))
                .collect();
            if order_keys.is_empty() {
                return Vec::new();
            }
            vec![Candidate {
                id: "vmc",
                data_keys: order_keys
                    .iter()
                    .filter_map(|key| data_key(data, key))
                    .collect(),
                order_keys,
            }]
        }
        EquipmentType::PoolCover
        | EquipmentType::Awning
        | EquipmentType::Door
        | EquipmentType::Shutter => {
            // One channel, whatever the keys are called.
            let order_keys: Vec<&str> = orders
                .iter()
                .filter(|o| {
                    matches!(
                        o.category.as_deref(),
                        Some("set_shutter_position" | "shutter_move")
                    )
                })
                .map(|o| &*o.key)
                .collect();
            if order_keys.is_empty() {
                return Vec::new();
            }
            let mut data_keys: Vec<&str> = data
                .iter()
                .filter(|d| d.category == "shutter_position")
                .map(|d| &*d.key)
                .collect();
            if kind == EquipmentType::Door {
                for item in data {
                    if !data_keys.contains(&&*item.key) && is_door_end_state(item, &order_keys) {
                        data_keys.push(&item.key);
                    }
                }
            }
            vec![Candidate {
                id: "shutter1",
                data_keys,
                order_keys,
            }]
        }
        EquipmentType::Gate => {
            // One channel per trigger-like order, with the device's contact; a contact alone is a
            // channel of its own.
            let feedback: Vec<&str> = data
                .iter()
                .filter(|d| d.category == "contact_door")
                .map(|d| &*d.key)
                .collect();
            let mut channels: Vec<Candidate<'a>> = orders
                .iter()
                .filter(|o| is_gate_trigger(o))
                .map(|o| Candidate {
                    id: &o.key,
                    data_keys: feedback.clone(),
                    order_keys: vec![&o.key],
                })
                .collect();
            if channels.is_empty() && !feedback.is_empty() {
                channels.push(Candidate {
                    id: "contact",
                    data_keys: feedback,
                    order_keys: Vec::new(),
                });
            }
            channels
        }
        EquipmentType::EnergyMeter
        | EquipmentType::MainEnergyMeter
        | EquipmentType::EnergyProductionMeter
        | EquipmentType::Appliance => {
            if data.is_empty() && orders.is_empty() {
                return Vec::new();
            }
            vec![Candidate {
                id: "all",
                data_keys: data.iter().map(|d| &*d.key).collect(),
                order_keys: orders.iter().map(|o| &*o.key).collect(),
            }]
        }
        _ => Vec::new(),
    }
}
