//! Recognition of a paired device (spec 027 R3): the equipment type and the bindings its data and
//! orders suggest, the type as Sowel's `suggestedTypes` orders it (spec 118), the bindings as the interface's
//! equipment form plans them (`computeBindingPlan` for one device, spec 019). Built on demand for
//! the proposals of a later milestone, never kept and never run per measure.

use super::rules::{self, Side};
use super::{Alias, EquipmentType, MAX_BINDINGS};
use crate::devices::{DeviceWithDetails, Id, ValueType};

/// Sowel's sensor data categories (`RELEVANT_DATA.sensor` without `battery`): a device that
/// reads one of them is proposed as a sensor.
const SENSOR_CATEGORIES: [&str; 12] = [
    "temperature",
    "humidity",
    "pressure",
    "luminosity",
    "co2",
    "voc",
    "noise",
    "motion",
    "contact_door",
    "contact_window",
    "water_leak",
    "smoke",
];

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
    let on_off = order_has(&["light_toggle", "toggle_power"]);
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
    if data_has(&SENSOR_CATEGORIES) {
        return Some(EquipmentType::Sensor);
    }
    None
}

/// The equipment a device suggests: its type, and a binding for every data whose category the
/// type may bind and every order whose key it may bind (`rules`), under the alias Sowel's
/// `resolveAlias` gives, made unique (`<alias>_2`...). An alias past `MAX_ALIAS_CHARS` is left
/// out, as the form leaves it.
pub fn propose(device: &DeviceWithDetails) -> Option<Proposal> {
    kind_of(device).map(|kind| propose_as(device, kind))
}

/// The bindings of a device for one type.
fn propose_as(device: &DeviceWithDetails, kind: EquipmentType) -> Proposal {
    let mut data: Vec<(Id, Alias)> = Vec::new();
    for item in &device.data {
        if data.len() >= MAX_BINDINGS {
            break;
        }
        if !rules::relevant_data(kind, &item.category) {
            continue;
        }
        let base = rules::resolve_alias(
            &item.key,
            kind,
            Side::Data,
            Some(&item.category),
            item.value_type,
        );
        let used: Vec<&str> = data.iter().map(|(_, alias)| &**alias).collect();
        let alias = rules::unique_alias(&base, &used);
        if rules::alias_fits(&alias) {
            data.push((item.id, Alias::new(&alias)));
        }
    }
    let mut orders: Vec<(Id, Alias)> = Vec::new();
    for item in &device.orders {
        if orders.len() >= MAX_BINDINGS {
            break;
        }
        if !rules::relevant_order(kind, &item.key) {
            continue;
        }
        let base = rules::resolve_alias(
            &item.key,
            kind,
            Side::Order,
            item.category.as_deref(),
            item.value_type,
        );
        let used: Vec<&str> = orders.iter().map(|(_, alias)| &**alias).collect();
        let alias = rules::unique_alias(&base, &used);
        if rules::alias_fits(&alias) {
            orders.push((item.id, Alias::new(&alias)));
        }
    }
    Proposal {
        kind,
        data,
        orders,
        suffix: None,
    }
}

/// An on/off order, as Sowel's `isOnOffOrder` for the orders Solite has: a boolean order of
/// category `light_toggle` or `toggle_power`.
fn is_on_off_order(order: &crate::devices::DeviceOrder) -> bool {
    order.value_type == ValueType::Boolean
        && matches!(
            order.category.as_deref(),
            Some("light_toggle" | "toggle_power")
        )
}

/// What one on/off order gives: its data binding, when the device has the data of its key, and
/// its order binding.
type Bound = (Option<(Id, Alias)>, Option<(Id, Alias)>);

/// The proposals of a device (spec 093): one per output for a multi-output relay, as Sowel's
/// candidates; any other device gives `propose`'s one. With two on/off orders or more:
/// - `switch`, or one of `RELAY_CHOICES`: one proposal per on/off order, binding that order and the data of the same
///   key, under the alias `rules::resolve_alias` gives (`state`), named with the channel's suffix
///   `L<n>`;
/// - `light_dimmable` and `light_color`: one proposal, the first candidate of the interface's form
///   (the first on/off order and its data, the brightness orders and data, and for a colour light
///   the colour temperature and colour orders);
/// - any other type: `propose`'s.
pub fn propose_all(device: &DeviceWithDetails) -> Vec<Proposal> {
    kind_of(device).map_or_else(Vec::new, |kind| propose_all_as(device, kind))
}

/// `propose_all` for a type the person chooses (spec 118).
pub fn propose_all_as(device: &DeviceWithDetails, kind: EquipmentType) -> Vec<Proposal> {
    let on_off: Vec<&crate::devices::DeviceOrder> = device
        .orders
        .iter()
        .filter(|o| is_on_off_order(o))
        .collect();
    let single = || vec![propose_as(device, kind)];
    if on_off.len() < 2 {
        return single();
    }
    let bind = |order: &crate::devices::DeviceOrder| -> Bound {
        let data = device
            .data
            .iter()
            .find(|d| d.key == order.key)
            .and_then(|d| {
                let base =
                    rules::resolve_alias(&d.key, kind, Side::Data, Some(&d.category), d.value_type);
                rules::alias_fits(&base).then(|| (d.id, Alias::new(&base)))
            });
        let base = rules::resolve_alias(
            &order.key,
            kind,
            Side::Order,
            order.category.as_deref(),
            order.value_type,
        );
        let order = rules::alias_fits(&base).then(|| (order.id, Alias::new(&base)));
        (data, order)
    };
    match kind {
        EquipmentType::Switch
        | EquipmentType::LightOnoff
        | EquipmentType::Heater
        | EquipmentType::WaterHeater => on_off
            .iter()
            .take(crate::devices::MAX_ORDERS)
            .enumerate()
            .map(|(rank, order)| {
                let (data, order_binding) = bind(order);
                let channel = crate::devices::catalog::output_endpoint(&order.key)
                    .map_or(rank + 1, usize::from);
                Proposal {
                    kind,
                    data: data.into_iter().collect(),
                    orders: order_binding.into_iter().collect(),
                    suffix: Some(format!("L{channel}")),
                }
            })
            .collect(),
        EquipmentType::LightDimmable | EquipmentType::LightColor => {
            // The first candidate: the on/off order, then the orders the type attaches to it.
            let first = on_off[0];
            let mut wanted: Vec<(&crate::devices::DeviceOrder, bool)> = vec![(first, true)];
            // The brightness orders come with their data; the colour ones are orders only, as the
            // form's candidate has them.
            let attached = |keep: &dyn Fn(&str) -> bool, with_data: bool| {
                device
                    .orders
                    .iter()
                    .filter(|o| keep(&o.key))
                    .map(|o| (o, with_data))
                    .collect::<Vec<_>>()
            };
            wanted.extend(attached(&|k| k.contains("brightness"), true));
            if kind == EquipmentType::LightColor {
                let is_temp = |k: &str| k.contains("color_temp") || k.contains("color_temperature");
                wanted.extend(attached(&is_temp, false));
                wanted.extend(attached(
                    &|k| k == "color" || (k.contains("color_") && !is_temp(k)),
                    false,
                ));
            }
            let mut data: Vec<(Id, Alias)> = Vec::new();
            let mut orders: Vec<(Id, Alias)> = Vec::new();
            for (order, with_data) in wanted {
                let (d, o) = bind(order);
                let d = d.filter(|_| with_data);
                // The same unique-alias rule as `propose`.
                if let Some((id, alias)) = d {
                    let used: Vec<&str> = data.iter().map(|(_, a)| &**a).collect();
                    let unique = rules::unique_alias(&alias, &used);
                    if rules::alias_fits(&unique) && data.len() < MAX_BINDINGS {
                        data.push((id, Alias::new(&unique)));
                    }
                }
                if let Some((id, alias)) = o {
                    let used: Vec<&str> = orders.iter().map(|(_, a)| &**a).collect();
                    let unique = rules::unique_alias(&alias, &used);
                    if rules::alias_fits(&unique) && orders.len() < MAX_BINDINGS {
                        orders.push((id, Alias::new(&unique)));
                    }
                }
            }
            vec![Proposal {
                kind,
                data,
                orders,
                suffix: None,
            }]
        }
        _ => single(),
    }
}
