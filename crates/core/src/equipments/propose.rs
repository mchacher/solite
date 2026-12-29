//! Recognition of a paired device (spec 027 R3): the equipment type and the bindings its data and
//! orders suggest, the type as Sowel's `suggestedTypes` orders it (spec 118), the bindings as the
//! interface's equipment form plans them for one device (`planAll` of `bindingUtils.ts`, spec 123;
//! both are held to `tests/fixtures/binding-plans.json`). Built on demand for the proposal of one
//! device, never kept and never run per measure.

use super::candidates::{self, candidates};
use super::rules::{self, Side};
use super::{Alias, EquipmentType, MAX_BINDINGS};
use crate::devices::{DeviceWithDetails, Id};

/// An equipment type and the bindings to make for a device: at most `MAX_BINDINGS` of each kind,
/// each as the id of the device's data (or order) and its alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub kind: EquipmentType,
    pub data: Vec<(Id, Alias)>,
    pub orders: Vec<(Id, Alias)>,
    /// The channel of a multi-output relay's proposal (`L2`), added to the device's name; `None`
    /// for any other proposal (spec 093).
    pub suffix: Option<String>,
}

/// Sowel's `WATER_VALVE_MARKERS`: the keys that say a device is a water valve.
const WATER_VALVE_MARKERS: [&str; 4] = [
    "flow",
    "irrigation_capacity",
    "irrigation_duration",
    "irrigation_interval",
];

/// The other types a relay proposed as `switch` can be made, in the order of Sowel's `RELAY`.
pub const RELAY_CHOICES: [EquipmentType; 3] = [
    EquipmentType::LightOnoff,
    EquipmentType::Heater,
    EquipmentType::WaterHeater,
];

/// The type to propose for a device, the first that fits, in the order of Sowel's
/// `suggestedTypes` (spec 118); `None` for a device that is none of them (a battery alone,
/// nothing read yet). A light says it is one by its brightness or colour.
fn kind_of(device: &DeviceWithDetails) -> Option<EquipmentType> {
    let data_has = |categories: &[&str]| {
        device
            .data
            .iter()
            .any(|d| categories.contains(&&*d.category))
    };
    let order_has = |categories: &[&str]| {
        device.orders.iter().any(|o| {
            o.category
                .as_deref()
                .is_some_and(|c| categories.contains(&c))
        })
    };
    if data_has(&["setpoint"]) || order_has(&["set_setpoint"]) {
        return Some(EquipmentType::Thermostat);
    }
    // The orders too: Sowel reads the data alone.
    let marker = |key: &str| WATER_VALVE_MARKERS.contains(&key);
    if device.data.iter().any(|d| marker(&d.key)) || device.orders.iter().any(|o| marker(&o.key)) {
        return Some(EquipmentType::WaterValve);
    }
    if data_has(&["shutter_position"]) || order_has(&["set_shutter_position"]) {
        return Some(EquipmentType::Shutter);
    }
    let on_off = order_has(&["toggle_power"]);
    if on_off
        && (data_has(&["light_color", "light_color_temp"])
            || order_has(&["set_color", "set_color_temp"]))
    {
        return Some(EquipmentType::LightColor);
    }
    if on_off && data_has(&["light_brightness"]) {
        return Some(EquipmentType::LightDimmable);
    }
    if on_off {
        return Some(EquipmentType::Switch);
    }
    if data_has(&["action"]) {
        return Some(EquipmentType::Button);
    }
    // What a sensor reads, a battery alone being no sensor.
    let reads = |category: &str| {
        category != "battery" && rules::relevant_data(EquipmentType::Sensor, category)
    };
    device
        .data
        .iter()
        .any(|d| reads(&d.category))
        .then_some(EquipmentType::Sensor)
}

/// Whether a proposal has a binding: a device its type can take nothing from (a shutter that tells
/// its position and takes no command) suggests no equipment, as the form offers it none.
fn binds_something(proposal: &Proposal) -> bool {
    !proposal.data.is_empty() || !proposal.orders.is_empty()
}

/// The equipment a device suggests: its type, and the bindings the form plans for it on its first
/// channel.
pub fn propose(device: &DeviceWithDetails) -> Option<Proposal> {
    kind_of(device)
        .map(|kind| plan(device, kind, None))
        .filter(binds_something)
}

/// Binds `id` under `base`, made unique (`<alias>_2`...). Past `MAX_BINDINGS` nothing is added;
/// an alias past `MAX_ALIAS_CHARS` is left out, and does not take the name.
fn push(bindings: &mut Vec<(Id, Alias)>, id: Id, base: &str) {
    if bindings.len() >= MAX_BINDINGS {
        return;
    }
    let used: Vec<&str> = bindings.iter().map(|(_, alias)| &**alias).collect();
    let alias = rules::unique_alias(base, &used);
    if rules::alias_fits(&alias) {
        bindings.push((id, Alias::new(&alias)));
    }
}

/// The bindings of a device for one type on one of its channels (`candidates`; the first when
/// `channel` is `None` or unknown), as `planAll` of the interface:
/// - a candidate-based type takes the data and orders of the channel, nothing without one, and the
///   readings of the whole device its contract has (its power, its battery);
/// - any other type takes what its rules allow (`rules`); a one-output type on several outputs
///   takes none of the other outputs', and a water heater its output's alone.
///
/// A device with several channels counts them together: no equipment takes its readings (D161). Nor
/// does a heater those of its relay.
pub fn plan(device: &DeviceWithDetails, kind: EquipmentType, channel: Option<&str>) -> Proposal {
    let by_channel = candidates::candidate_based(kind);
    let mut others = if by_channel || candidates::one_output(kind) {
        candidates(kind, &device.data, &device.orders)
    } else {
        Vec::new()
    };
    let output = (!others.is_empty()).then(|| {
        let chosen = others.iter().position(|c| Some(c.id) == channel);
        others.remove(chosen.unwrap_or(0))
    });
    // What a relay with several outputs measures belongs to none of them, and what a heater's relay
    // measures is not the radiator: it only drives the pilot wire.
    let shared = !others.is_empty()
        || kind == EquipmentType::Heater && device.orders.iter().any(rules::is_on_off_order);
    let channel_found = output.is_some();
    if by_channel {
        others.clear();
    }
    let alone = kind == EquipmentType::WaterHeater && output.is_some();
    let in_data = |key: &str| output.as_ref().is_some_and(|c| c.data_keys.contains(&key));
    let in_orders = |key: &str| output.as_ref().is_some_and(|c| c.order_keys.contains(&key));
    // A ventilation's two channels are the roles `low` and `high`, data and order alike.
    let roles = if kind == EquipmentType::Vmc {
        rules::vmc_roles(&device.orders)
    } else {
        Vec::new()
    };
    let role_of = |key: &str| roles.iter().find(|(k, _)| k == key).map(|(_, r)| *r);
    // Sowel's `bindsOnOffOf` (spec 264): a thermostat reads its own on/off, never a plug's.
    let foreign_on_off = kind == EquipmentType::Thermostat
        && !rules::is_thermostat_device(&device.data, &device.orders);

    let mut data: Vec<(Id, Alias)> = Vec::new();
    for item in &device.data {
        let own = rules::own_reading(kind, &item.category);
        let taken = if by_channel {
            in_data(&item.key) || (channel_found && !shared && own)
        } else {
            !others.iter().any(|c| c.data_keys.contains(&&*item.key))
                && (!alone || in_data(&item.key))
                && !(shared && own)
                && rules::relevant_data(kind, &item.category)
                && !(foreign_on_off && item.category == "on_off_state")
        };
        if !taken {
            continue;
        }
        // A door's end-state word is read under `state`, whatever the device calls it.
        let door_word = kind == EquipmentType::Door
            && output
                .as_ref()
                .is_some_and(|c| candidates::is_door_end_state(item, &c.order_keys));
        let base = match role_of(&item.key) {
            Some(role) => role.to_string(),
            None if door_word => "state".to_string(),
            None => rules::resolve_alias(
                &item.key,
                kind,
                Side::Data,
                Some(&item.category),
                item.value_type,
            ),
        };
        push(&mut data, item.id, &base);
    }
    let mut orders: Vec<(Id, Alias)> = Vec::new();
    for item in &device.orders {
        let taken = if by_channel {
            in_orders(&item.key)
        } else {
            !others.iter().any(|c| c.order_keys.contains(&&*item.key))
                && (in_orders(&item.key)
                    || (!alone && rules::relevant_order(kind, &item.key, item.category.as_deref())))
        };
        if !taken {
            continue;
        }
        // Sowel's `plugRelayAlias` (spec 264): the relay of a plug beside a thermostat does not
        // take the alias of the thermostat's own on/off.
        let plug_relay = kind == EquipmentType::Thermostat
            && item.category.as_deref() == Some("toggle_power")
            && rules::is_plug_relay(&device.data, &device.orders);
        let base = match role_of(&item.key) {
            Some(role) => role.to_string(),
            None if plug_relay => "state".to_string(),
            None => rules::resolve_alias(
                &item.key,
                kind,
                Side::Order,
                item.category.as_deref(),
                item.value_type,
            ),
        };
        push(&mut orders, item.id, &base);
    }
    Proposal {
        kind,
        data,
        orders,
        suffix: None,
    }
}

/// The proposals of a device (spec 093). A relay with two on/off orders or more, as `switch` or
/// one of `RELAY_CHOICES`, gives one proposal per output, named with the channel's suffix `L<n>`;
/// any other device or type gives one, on its first channel.
pub fn propose_all(device: &DeviceWithDetails) -> Vec<Proposal> {
    let mut found = kind_of(device).map_or_else(Vec::new, |kind| propose_all_as(device, kind));
    found.retain(binds_something);
    found
}

/// `propose_all` for a type the person chooses (spec 118).
pub fn propose_all_as(device: &DeviceWithDetails, kind: EquipmentType) -> Vec<Proposal> {
    let single = || vec![plan(device, kind, None)];
    if kind != EquipmentType::Switch && !RELAY_CHOICES.contains(&kind) {
        return single();
    }
    let channels = candidates(kind, &device.data, &device.orders);
    if channels.len() < 2 {
        return single();
    }
    channels
        .iter()
        .take(crate::devices::MAX_ORDERS)
        .enumerate()
        .map(|(rank, channel)| {
            let number =
                crate::devices::catalog::output_endpoint(channel.id).map_or(rank + 1, usize::from);
            Proposal {
                suffix: Some(format!("L{number}")),
                ..plan(device, kind, Some(channel.id))
            }
        })
        .collect()
}
