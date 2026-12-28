//! A light bound to several modules is one light (spec 122): Sowel's `light-modules.ts` and
//! `markPlugOrders` (`own-on-off.ts`). On when one module is on, and driven whole. A module is a
//! device's on/off order (or its brightness one), one per alias. Below two modules, or when the
//! light's first on/off order is that of the plug that meters it, every function answers `None`
//! and the caller keeps its own rule.

use serde_json::Value;

use super::view::resolve;
use super::{OrderBinding, StoredEquipment};
use crate::devices::{Device, DeviceOrder, DeviceStatus, Devices, Id, ValueType};

/// Sowel's `LAMP_ORDERS`: a device that takes one dims or colours, so it is never the plug.
const LAMP_ORDERS: [&str; 3] = ["set_brightness", "set_color", "set_color_temp"];
/// Sowel's `METERING_CATEGORIES`.
const METERING: [&str; 4] = ["power", "energy", "voltage", "current"];

fn is_toggle(order: &DeviceOrder) -> bool {
    matches!(
        order.category.as_deref(),
        Some("light_toggle" | "toggle_power")
    )
}

fn is_dimmer(order: &DeviceOrder) -> bool {
    order.category.as_deref() == Some("set_brightness") && order.value_type == ValueType::Number
}

/// Whether the device dims or colours, and whether it measures. Asked of the device itself: a
/// light is bound to the switch of its plug, not to the plug's power.
fn describe(devices: &Devices, id: &Id) -> (bool, bool) {
    devices.get_by_id(id).map_or((false, false), |device| {
        let dims = device.orders.iter().any(|order| {
            order
                .category
                .as_deref()
                .is_some_and(|c| LAMP_ORDERS.contains(&c))
        });
        let measures = device
            .data
            .iter()
            .any(|data| METERING.contains(&&*data.category));
        (dims, measures)
    })
}

/// Sowel's `ofPlug`: whether this order of a light is the relay of the plug that meters it. The
/// light's orders come from two devices or more, this one's measures and neither dims nor
/// colours, and not every device of the light is such a relay.
pub fn of_plug(devices: &Devices, item: &StoredEquipment, binding: &OrderBinding) -> bool {
    if !item.equipment.kind.is_light() {
        return false;
    }
    let Some((device, order)) = devices.order_of(&binding.device_order_id) else {
        return false;
    };
    if !is_toggle(order) || describe(devices, &device.id) != (false, true) {
        return false;
    }
    let mut others = item
        .order_bindings
        .iter()
        .filter_map(|b| devices.order_of(&b.device_order_id))
        .filter(|(other, _)| other.id != device.id)
        .peekable();
    // Another device, and not only relays that all measure.
    others.peek().is_some()
        && others.any(|(other, _)| describe(devices, &other.id) != (false, true))
}

struct Module<'a> {
    alias: &'a str,
    device: &'a Device,
    order: &'a DeviceOrder,
}

/// The modules of a light, at most one per order binding of the equipment; empty below two.
fn modules<'a>(
    devices: &'a Devices,
    item: &'a StoredEquipment,
    wanted: fn(&DeviceOrder) -> bool,
) -> Vec<Module<'a>> {
    if !item.equipment.kind.is_light() {
        return Vec::new();
    }
    let first_is_the_plugs = item
        .order_bindings
        .iter()
        .find(|b| {
            devices
                .order_of(&b.device_order_id)
                .is_some_and(|(_, order)| is_toggle(order))
        })
        .is_some_and(|b| of_plug(devices, item, b));
    if first_is_the_plugs {
        return Vec::new();
    }
    let mut list: Vec<Module<'a>> = Vec::new();
    for binding in &item.order_bindings {
        let Some((device, order)) = devices.order_of(&binding.device_order_id) else {
            continue;
        };
        if wanted(order)
            && !of_plug(devices, item, binding)
            && !list.iter().any(|m| m.alias == &*binding.alias)
        {
            list.push(Module {
                alias: &binding.alias,
                device,
                order,
            });
        }
    }
    if list.len() < 2 {
        list.clear();
    }
    list
}

/// What switches the light when `first` (an order alias) is sent `value`: that send, and the same
/// target to every other module in its own word. An OFF ends with `first`. `None` when the value
/// says neither on nor off.
pub fn switch_sends<'a>(
    devices: &'a Devices,
    item: &'a StoredEquipment,
    first: &'a str,
    value: &Value,
) -> Option<Vec<(&'a str, Value)>> {
    let on = says(value)?;
    let modules = modules(devices, item, is_toggle);
    if modules.is_empty() {
        return None;
    }
    let word = if on { "ON" } else { "OFF" };
    let mut sends: Vec<(&str, Value)> = modules
        .iter()
        .filter(|m| m.alias != first)
        .map(|m| (m.alias, Value::from(word)))
        .collect();
    let at = if on { 0 } else { sends.len() };
    sends.insert(at, (first, value.clone()));
    Some(sends)
}

/// Sowel's `brightnessScale`: the order's own range, Zigbee's 0 to 254 for one that declares
/// none or an empty one.
fn scale(order: &DeviceOrder) -> (f64, f64) {
    let min = order.min.unwrap_or(0) as f64;
    let max = order.max.unwrap_or(254) as f64;
    if max > min { (min, max) } else { (0.0, 254.0) }
}

/// What dims the light when `first` is sent `value`: that send on its own scale, and the same
/// share of its own scale to every other dimmer. A share above 0 never becomes the minimum.
pub fn dimmer_sends<'a>(
    devices: &'a Devices,
    item: &'a StoredEquipment,
    first: &'a str,
    value: &Value,
) -> Option<Vec<(&'a str, Value)>> {
    let level = value.as_f64()?;
    let modules = modules(devices, item, is_dimmer);
    if modules.is_empty() {
        return None;
    }
    let (min, max) = item
        .order_bindings
        .iter()
        .find(|b| &*b.alias == first)
        .and_then(|b| devices.order_of(&b.device_order_id))
        .map_or((0.0, 254.0), |(_, order)| scale(order));
    let share = ((level - min) / (max - min)).clamp(0.0, 1.0);
    let sends = modules.iter().map(|m| {
        if m.alias == first {
            return (m.alias, value.clone());
        }
        let (min, max) = scale(m.order);
        let level = (min + share * (max - min)).round();
        let level = if share > 0.0 {
            level.max(min + 1.0)
        } else {
            level
        };
        (m.alias, Value::from(level as i64))
    });
    Some(sends.collect())
}

/// What a relay's value says, `None` for no value or a word that is neither.
fn says(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(on) => Some(*on),
        Value::Number(n) => match n.as_f64() {
            Some(1.0) => Some(true),
            Some(0.0) => Some(false),
            _ => None,
        },
        Value::String(text) if text.eq_ignore_ascii_case("on") => Some(true),
        Value::String(text) if text.eq_ignore_ascii_case("off") => Some(false),
        _ => None,
    }
}

/// What a light on several modules says: on when one module is on, `Null` when none of them says on
/// or off. A module's reading is the data binding of the same device and key as its order, else the
/// only `light_state` binding of that device. An offline module's reading is left out, unless every
/// module is offline. `None` below two modules, or when no reading is bound.
pub fn light_state(devices: &Devices, item: &StoredEquipment) -> Option<Value> {
    let modules = modules(devices, item, is_toggle);
    let gone = |m: &Module| m.device.status == DeviceStatus::Offline;
    let all_gone = modules.iter().all(gone);
    let (mut bound, mut on) = (false, None);
    for module in &modules {
        let own = || {
            item.data_bindings.iter().filter_map(|binding| {
                let (device, data) = resolve(devices, binding)?;
                (device.id == module.device.id).then_some((binding, data))
            })
        };
        let reading = own()
            .find(|(_, data)| data.key == module.order.key)
            .or_else(|| {
                let mut states =
                    own().filter(|(b, data)| item.category_of(b, data) == "light_state");
                let first = states.next();
                first.filter(|_| states.next().is_none())
            });
        let Some((_, data)) = reading else {
            continue;
        };
        bound = true;
        if (all_gone || !gone(module))
            && let Some(says) = says(&data.value)
        {
            on = Some(says || on == Some(true));
        }
    }
    bound.then(|| on.map_or(Value::Null, Value::Bool))
}
