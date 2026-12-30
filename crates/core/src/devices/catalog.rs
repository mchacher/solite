//! Which data and orders a standard cluster gives a device (the table of spec 008, R2). The keys
//! are Zigbee2MQTT's property names, as Sowel's Zigbee2MQTT plugin uses them, so Sowel's aliases
//! match; the categories are Sowel's `DataCategory` and `OrderCategory`.

use std::borrow::Cow;

use super::model::ValueType;

/// A data a cluster gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataSpec {
    pub key: &'static str,
    pub value_type: ValueType,
    pub category: &'static str,
    pub unit: Option<&'static str>,
}

/// An order a cluster gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderSpec {
    pub key: &'static str,
    pub value_type: ValueType,
    pub category: &'static str,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub value_on: Option<&'static str>,
    pub value_off: Option<&'static str>,
}

const fn number(key: &'static str, category: &'static str, unit: Option<&'static str>) -> DataSpec {
    DataSpec {
        key,
        value_type: ValueType::Number,
        category,
        unit,
    }
}

const TEMPERATURE: DataSpec = number("temperature", "temperature", Some("°C"));
const HUMIDITY: DataSpec = number("humidity", "humidity", Some("%"));
const PRESSURE: DataSpec = number("pressure", "pressure", Some("hPa"));
const ILLUMINANCE: DataSpec = number("illuminance", "luminosity", Some("lx"));
const OCCUPANCY: DataSpec = DataSpec {
    key: "occupancy",
    value_type: ValueType::Boolean,
    category: "motion",
    unit: None,
};
const fn flag(key: &'static str, category: &'static str) -> DataSpec {
    DataSpec {
        key,
        value_type: ValueType::Boolean,
        category,
        unit: None,
    }
}

const CONTACT: DataSpec = flag("contact", "contact_door");
const WATER_LEAK: DataSpec = flag("water_leak", "water_leak");
const SMOKE: DataSpec = flag("smoke", "smoke");
const TAMPER: DataSpec = flag("tamper", "generic");
const BATTERY_LOW: DataSpec = flag("battery_low", "generic");
const STATE: DataSpec = DataSpec {
    key: "state",
    value_type: ValueType::Boolean,
    category: "on_off_state",
    unit: None,
};
const BRIGHTNESS: DataSpec = number("brightness", "light_brightness", None);
const COLOR_TEMP: DataSpec = number("color_temp", "light_color_temp", Some("mired"));
const COLOR: DataSpec = DataSpec {
    key: "color",
    value_type: ValueType::Json,
    category: "light_color",
    unit: None,
};
const ACTION: DataSpec = DataSpec {
    key: "action",
    value_type: ValueType::Text,
    category: "action",
    unit: None,
};
const POSITION: DataSpec = number("position", "shutter_position", Some("%"));
const LOCAL_TEMPERATURE: DataSpec = number("local_temperature", "temperature", Some("°C"));
const SETPOINT: DataSpec = number("setpoint", "setpoint", Some("°C"));
const BATTERY: DataSpec = number("battery", "battery", Some("%"));
const VOLTAGE: DataSpec = number("voltage", "voltage", Some("mV"));
const POWER: DataSpec = number("power", "power", Some("W"));
/// The Wh used since the previous report, made by the registry from `ENERGY_TOTAL` (spec 090).
const ENERGY: DataSpec = number("energy", "energy", Some("Wh"));
/// The meter's counter, Sowel's `energy_total`.
const ENERGY_TOTAL: DataSpec = number("energy_total", "generic", Some("kWh"));
/// The mains voltage, added at the first valid reading; the unit tells it from a battery's.
const VOLTAGE_MAINS: DataSpec = number("voltage", "voltage", Some("V"));
const POWER_FACTOR: DataSpec = number("power_factor", "generic", None);
const CURRENT: DataSpec = number("current", "current", Some("A"));

const STATE_ORDER: OrderSpec = OrderSpec {
    key: "state",
    value_type: ValueType::Boolean,
    category: "toggle_power",
    min: None,
    max: None,
    value_on: Some("ON"),
    value_off: Some("OFF"),
};
const SHUTTER_MOVE_ORDER: OrderSpec = OrderSpec {
    key: "state",
    value_type: ValueType::Text,
    category: "shutter_move",
    min: None,
    max: None,
    value_on: None,
    value_off: None,
};
const SHUTTER_POSITION_ORDER: OrderSpec = OrderSpec {
    key: "position",
    value_type: ValueType::Number,
    category: "set_shutter_position",
    min: Some(0),
    max: Some(100),
    value_on: None,
    value_off: None,
};
const SETPOINT_ORDER: OrderSpec = OrderSpec {
    key: "setpoint",
    value_type: ValueType::Number,
    category: "set_setpoint",
    min: Some(5),
    max: Some(30),
    value_on: None,
    value_off: None,
};
const BRIGHTNESS_ORDER: OrderSpec = OrderSpec {
    key: "brightness",
    value_type: ValueType::Number,
    category: "set_brightness",
    min: Some(0),
    max: Some(254),
    value_on: None,
    value_off: None,
};
const COLOR_TEMP_ORDER: OrderSpec = OrderSpec {
    key: "color_temp",
    value_type: ValueType::Number,
    category: "set_color_temp",
    min: Some(150),
    max: Some(500),
    value_on: None,
    value_off: None,
};
const COLOR_ORDER: OrderSpec = OrderSpec {
    key: "color",
    value_type: ValueType::Json,
    category: "set_color",
    min: None,
    max: None,
    value_on: None,
    value_off: None,
};

/// The keys of the outputs of a relay with two outputs or more (spec 093, D119): the output on
/// endpoint `n` is `state_l<n>`, as Sowel's Zigbee2MQTT plugin names a MINI DUO's two outputs.
/// Constant text: no allocation.
pub const OUTPUT_KEYS: [&str; 8] = [
    "state_l1", "state_l2", "state_l3", "state_l4", "state_l5", "state_l6", "state_l7", "state_l8",
];

/// The key of the output on this endpoint (1 to 8).
pub fn output_key(endpoint: u8) -> Option<&'static str> {
    let at = usize::from(endpoint).checked_sub(1)?;
    OUTPUT_KEYS.get(at).copied()
}

/// The endpoint (1 to 8) of an output key: exactly one of the eight keys, nothing else.
pub fn output_endpoint(key: &str) -> Option<u8> {
    let at = OUTPUT_KEYS.iter().position(|k| *k == key)?;
    u8::try_from(at + 1).ok()
}

const fn output_data_spec(key: &'static str) -> DataSpec {
    DataSpec {
        key,
        value_type: ValueType::Boolean,
        category: "on_off_state",
        unit: None,
    }
}

const fn output_order_spec(key: &'static str) -> OrderSpec {
    OrderSpec {
        key,
        value_type: ValueType::Boolean,
        category: "toggle_power",
        min: None,
        max: None,
        value_on: Some("ON"),
        value_off: Some("OFF"),
    }
}

static OUTPUT_DATA: [DataSpec; 8] = [
    output_data_spec(OUTPUT_KEYS[0]),
    output_data_spec(OUTPUT_KEYS[1]),
    output_data_spec(OUTPUT_KEYS[2]),
    output_data_spec(OUTPUT_KEYS[3]),
    output_data_spec(OUTPUT_KEYS[4]),
    output_data_spec(OUTPUT_KEYS[5]),
    output_data_spec(OUTPUT_KEYS[6]),
    output_data_spec(OUTPUT_KEYS[7]),
];

static OUTPUT_ORDERS: [OrderSpec; 8] = [
    output_order_spec(OUTPUT_KEYS[0]),
    output_order_spec(OUTPUT_KEYS[1]),
    output_order_spec(OUTPUT_KEYS[2]),
    output_order_spec(OUTPUT_KEYS[3]),
    output_order_spec(OUTPUT_KEYS[4]),
    output_order_spec(OUTPUT_KEYS[5]),
    output_order_spec(OUTPUT_KEYS[6]),
    output_order_spec(OUTPUT_KEYS[7]),
];

/// The data of the output on this endpoint (1 to 8).
pub fn output_data(endpoint: u8) -> Option<&'static DataSpec> {
    OUTPUT_DATA.get(usize::from(endpoint).checked_sub(1)?)
}

/// The order of the output on this endpoint (1 to 8).
pub fn output_order(endpoint: u8) -> Option<&'static OrderSpec> {
    OUTPUT_ORDERS.get(usize::from(endpoint).checked_sub(1)?)
}

/// The data of a cluster, in the order of the table; none for a cluster that gives none.
pub fn data_for_cluster(cluster: u16) -> &'static [DataSpec] {
    match cluster {
        0x0402 => &[TEMPERATURE],
        0x0405 => &[HUMIDITY],
        0x0403 => &[PRESSURE],
        0x0400 => &[ILLUMINANCE],
        0x0406 => &[OCCUPANCY],
        0x0006 => &[STATE],
        0x0008 => &[BRIGHTNESS],
        0x0300 => &[COLOR_TEMP, COLOR],
        0x0102 => &[POSITION],
        0x0201 => &[LOCAL_TEMPERATURE, SETPOINT],
        0x0001 => &[BATTERY, VOLTAGE],
        // A remote's bound output clusters (spec 049), not a cluster of the specification.
        crate::radio::measures::REMOTE_ACTION => &[ACTION],
        // A device with both clusters gets one `power` (the registry keeps the first of a key).
        // The mains voltage and the power factor are not here: they are added at the first
        // valid reading (`data_for_reading`).
        0x0B04 => &[POWER, CURRENT],
        // The counter before its delta: a device with one data slot left keeps the counter (R2).
        0x0702 => &[POWER, ENERGY_TOTAL, ENERGY],
        _ => &[],
    }
}

/// The data of an IAS zone type (spec 009, R2): the zone's own alarm; none for a zone type that
/// is not known.
pub fn data_for_zone_type(zone_type: u16) -> &'static [DataSpec] {
    match zone_type {
        0x000D => &[OCCUPANCY],
        0x0015 => &[CONTACT],
        0x002A => &[WATER_LEAK],
        0x0028 => &[SMOKE],
        _ => &[],
    }
}

/// The data a zone status bit adds the first time a notification has it set (spec 009, R4.5).
pub fn data_for_zone_flag(kind: &str) -> Option<DataSpec> {
    zone_flag_spec(kind).copied()
}

/// The kinds of zone status bit `data_for_zone_flag` knows.
const ZONE_FLAGS: [&str; 2] = ["tamper", "battery_low"];

fn zone_flag_spec(kind: &str) -> Option<&'static DataSpec> {
    match kind {
        "tamper" => Some(&TAMPER),
        "battery_low" => Some(&BATTERY_LOW),
        _ => None,
    }
}

/// The data a measure adds the first time it is read valid, when its cluster does not give it at
/// pairing: the mains voltage and the power factor (spec 090, as the zone flags, spec 009).
pub fn data_for_reading(kind: &str) -> Option<DataSpec> {
    reading_spec(kind).copied()
}

/// The kinds of measure `data_for_reading` knows.
const READINGS: [&str; 2] = ["mains_voltage", "power_factor"];

fn reading_spec(kind: &str) -> Option<&'static DataSpec> {
    match kind {
        "mains_voltage" => Some(&VOLTAGE_MAINS),
        "power_factor" => Some(&POWER_FACTOR),
        _ => None,
    }
}

/// Every data spec of the catalog (the outputs' `state_l<n>`, spec 093, are apart: `output_data`): the clusters' (every cluster number is tried, so one added to
/// `data_for_cluster` is found), the IAS zone types', the zone flags' and the first-reading ones.
/// The contract check (spec 027) reads their categories.
pub fn all_data() -> impl Iterator<Item = &'static DataSpec> {
    (0..=u16::MAX)
        .flat_map(|cluster| data_for_cluster(cluster).iter())
        .chain((0..=u16::MAX).flat_map(|zone_type| data_for_zone_type(zone_type).iter()))
        .chain(ZONE_FLAGS.iter().filter_map(|kind| zone_flag_spec(kind)))
        .chain(READINGS.iter().filter_map(|kind| reading_spec(kind)))
}

/// Every order spec of the catalog (every cluster number is tried).
pub fn all_orders() -> impl Iterator<Item = &'static OrderSpec> {
    (0..=u16::MAX).flat_map(|cluster| orders_for_cluster(cluster).iter())
}

/// The data keys the `alarm` of a zone sets, whichever the device has.
pub const ZONE_KEYS: [&str; 4] = ["occupancy", "contact", "water_leak", "smoke"];

/// The orders of a cluster.
pub fn orders_for_cluster(cluster: u16) -> &'static [OrderSpec] {
    match cluster {
        0x0006 => &[STATE_ORDER],
        0x0008 => &[BRIGHTNESS_ORDER],
        0x0300 => &[COLOR_TEMP_ORDER, COLOR_ORDER],
        0x0102 => &[SHUTTER_MOVE_ORDER, SHUTTER_POSITION_ORDER],
        0x0201 => &[SETPOINT_ORDER],
        _ => &[],
    }
}

/// The data key of a measure of the radio (its `kind`): `on_off_state` is `state`, `motion` is
/// `occupancy`... `None` for a measure that is no data of its own (`alarm`: the registry gives it
/// to the zone's data, see `ZONE_KEYS`).
pub fn key_for_measure(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "temperature" => "temperature",
        "humidity" => "humidity",
        "pressure" => "pressure",
        "luminosity" => "illuminance",
        "motion" => "occupancy",
        "on_off_state" => "state",
        "light_brightness" => "brightness",
        "action" => "action",
        "shutter_position" => "position",
        "local_temperature" => "local_temperature",
        "setpoint" => "setpoint",
        "light_color_temp" => "color_temp",
        "battery" => "battery",
        "voltage" | "mains_voltage" => "voltage",
        "power" => "power",
        "energy_total" => "energy_total",
        "current" => "current",
        "power_factor" => "power_factor",
        "tamper" => "tamper",
        "battery_low" => "battery_low",
        _ => return None,
    })
}

/// Where a data key comes in the table of spec 008 (R2): the order data are listed in.
pub fn data_rank(key: &str) -> usize {
    // An output (spec 093) ranks where `state` is; the sort is stable, outputs are added in
    // endpoint order.
    let key = if output_endpoint(key).is_some() {
        "state"
    } else {
        key
    };
    const ORDER: [&str; 25] = [
        "temperature",
        "humidity",
        "pressure",
        "illuminance",
        "occupancy",
        "contact",
        "water_leak",
        "smoke",
        "state",
        "brightness",
        "color_temp",
        "color",
        "battery",
        "voltage",
        "power",
        "energy",
        "energy_total",
        "current",
        "power_factor",
        "tamper",
        "battery_low",
        "action",
        "position",
        "local_temperature",
        "setpoint",
    ];
    ORDER.iter().position(|k| *k == key).unwrap_or(ORDER.len())
}

/// Where an order key comes in the table: `state`, `brightness`, `color_temp`, `color`, `position`, then `setpoint`.
pub fn order_rank(key: &str) -> usize {
    match key {
        "state" => 0,
        _ if output_endpoint(key).is_some() => 0,
        "brightness" => 1,
        "color_temp" => 2,
        "color" => 3,
        "position" => 4,
        "setpoint" => 5,
        _ => 6,
    }
}

/// Every constant text a data or an order may carry: keys, categories, units, `valueOn` and
/// `valueOff` of the specs above (spec 034). A constant list, bounded by the catalog; a test
/// checks it misses no word of `all_data` and `all_orders`.
/// A data category that is also a key (`temperature`, `humidity`...) is listed once, as a key.
static WORDS: &[&str] = &[
    // Data keys.
    "temperature",
    "humidity",
    "pressure",
    "illuminance",
    "occupancy",
    "contact",
    "water_leak",
    "smoke",
    "tamper",
    "battery_low",
    "state",
    "state_l1",
    "state_l2",
    "state_l3",
    "state_l4",
    "state_l5",
    "state_l6",
    "state_l7",
    "state_l8",
    "brightness",
    "color_temp",
    "color",
    "battery",
    "voltage",
    "action",
    "position",
    "local_temperature",
    "setpoint",
    "power",
    "energy",
    "energy_total",
    "current",
    "power_factor",
    // Data categories.
    "luminosity",
    "motion",
    "contact_door",
    "generic",
    "on_off_state",
    "light_brightness",
    "light_color_temp",
    "light_color",
    "shutter_position",
    // Units.
    "°C",
    "%",
    "hPa",
    "lx",
    "mired",
    "mV",
    "W",
    "Wh",
    "kWh",
    "V",
    "A",
    // Order categories.
    "toggle_power",
    "set_brightness",
    "set_color_temp",
    "set_color",
    "shutter_move",
    "set_shutter_position",
    "set_setpoint",
    // Order values.
    "ON",
    "OFF",
];

/// The catalog's constant text equal to `text` (exact, case-sensitive), borrowed; an owned copy
/// otherwise (a text of an older release, or one the catalog does not know). Read at boot only:
/// a linear search over a few dozen words.
pub(crate) fn shared(text: &str) -> Cow<'static, str> {
    match WORDS.iter().find(|word| **word == text) {
        Some(word) => Cow::Borrowed(*word),
        None => Cow::Owned(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_of_the_catalog_is_in_the_list() {
        let mut texts: Vec<&str> = Vec::new();
        for spec in all_data() {
            texts.push(spec.key);
            texts.push(spec.category);
            texts.extend(spec.unit);
        }
        // The outputs' (spec 093) are not a cluster's: listed apart.
        for spec in OUTPUT_DATA.iter() {
            texts.push(spec.key);
            texts.push(spec.category);
        }
        for spec in OUTPUT_ORDERS.iter() {
            texts.push(spec.key);
            texts.push(spec.category);
            texts.extend(spec.value_on);
            texts.extend(spec.value_off);
        }
        for spec in all_orders() {
            texts.push(spec.key);
            texts.push(spec.category);
            texts.extend(spec.value_on);
            texts.extend(spec.value_off);
        }
        for text in texts {
            assert!(WORDS.contains(&text), "{text} is missing from WORDS");
        }
    }

    #[test]
    fn an_output_key_comes_from_the_endpoint_number() {
        assert_eq!(output_key(1), Some("state_l1"));
        assert_eq!(output_key(8), Some("state_l8"));
        assert_eq!(output_key(0), None);
        assert_eq!(output_key(9), None);
        assert_eq!(output_endpoint("state_l2"), Some(2));
        assert_eq!(output_endpoint("state_l8"), Some(8));
        for key in [
            "state",
            "state_l0",
            "state_l9",
            "state_l01",
            "state_lx",
            "state_left",
        ] {
            assert_eq!(output_endpoint(key), None, "{key}");
        }
    }

    #[test]
    fn the_output_keys_are_in_the_list_of_constant_text() {
        for key in OUTPUT_KEYS {
            assert!(WORDS.contains(&key), "{key}");
            assert!(OUTPUT_DATA.iter().any(|d| d.key == key), "{key}");
            assert!(OUTPUT_ORDERS.iter().any(|o| o.key == key), "{key}");
        }
    }

    #[test]
    fn a_known_word_is_borrowed_from_the_constant() {
        for word in ["temperature", "°C", "ON"] {
            let shared = shared(word);
            let Cow::Borrowed(borrowed) = shared else {
                panic!("{word} should be borrowed");
            };
            assert_eq!(borrowed, word);
            assert!(WORDS.iter().any(|w| std::ptr::eq(*w, borrowed)));
        }
    }

    #[test]
    fn an_unknown_word_or_another_case_is_owned() {
        for word in ["co2", "Temperature", "\u{b0}c"] {
            assert!(
                matches!(shared(word), Cow::Owned(ref o) if o == word),
                "{word}"
            );
        }
    }
}
