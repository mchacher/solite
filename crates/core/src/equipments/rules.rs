//! Sowel's binding rules for twenty-one equipment types (specs 027 R2.2, 084, 091 and 094), ported from Sowel's
//! `ui/src/components/equipments/bindingUtils.ts`: which data categories and order keys a type
//! may bind (`RELEVANT_DATA`, `RELEVANT_ORDERS`, `BIND_ALL_ORDER_TYPES`), and the alias a binding
//! gets (`resolveAlias` and its maps, `uniqueAlias`). The other ten types have no rules here:
//! nothing is proposed for them, their bindings are added by hand. The interface's tables are
//! held to these by `tests/fixtures/binding-plans.json` (spec 123).
//!
//! Cut from Sowel's tables: every entry of the ten other types, the LoRa `RS*` rule of the
//! gate, the per-type alias entries of `media_player`, `ev_charger` and `electric_vehicle`, and the heater's pilot wire
//! (`pilot_wire_mode` data, `set_pilot_wire_mode` order category, `HEATER_CATEGORY_ALIASES`): no
//! device of Solite produces them yet (spec 084, a named deviation).

use super::{EquipmentType, MAX_ALIAS_CHARS};
use crate::devices::{DeviceData, DeviceOrder, ValueType};

/// Sowel's `THERMOSTAT_STATE_ALIAS`: a thermostat's boolean run state is bound under it.
pub const THERMOSTAT_STATE_ALIAS: &str = "state";

/// Whether this type has binding rules here: the eight types of spec 027 R2.2, the water
/// heater, the heater and the water valve of spec 084, and the nine of spec 091 (meters,
/// appliance, awning, door, gate, pool pump, pool cover) and the ventilation of spec 094. The `vmc`
/// has no `relevant_data` nor `relevant_order` entry, as Sowel's tables have none: it is
/// candidate-based, its roles come from `vmc_roles`.
pub fn has_rules(kind: EquipmentType) -> bool {
    matches!(
        kind,
        EquipmentType::LightOnoff
            | EquipmentType::LightDimmable
            | EquipmentType::LightColor
            | EquipmentType::Shutter
            | EquipmentType::Switch
            | EquipmentType::Sensor
            | EquipmentType::Button
            | EquipmentType::Thermostat
            | EquipmentType::WaterHeater
            | EquipmentType::Heater
            | EquipmentType::WaterValve
            | EquipmentType::EnergyMeter
            | EquipmentType::MainEnergyMeter
            | EquipmentType::EnergyProductionMeter
            | EquipmentType::Appliance
            | EquipmentType::Awning
            | EquipmentType::Door
            | EquipmentType::Gate
            | EquipmentType::PoolPump
            | EquipmentType::PoolCover
            | EquipmentType::Vmc
    )
}

/// Sowel's `RELEVANT_DATA` for the twenty-one types: the data categories a type may bind.
pub fn relevant_data(kind: EquipmentType, category: &str) -> bool {
    let categories: &[&str] = match kind {
        EquipmentType::LightOnoff | EquipmentType::Switch => &["on_off_state"],
        EquipmentType::LightDimmable => &["on_off_state", "light_brightness"],
        EquipmentType::LightColor => &[
            "on_off_state",
            "light_brightness",
            "light_color",
            "light_color_temp",
        ],
        EquipmentType::Shutter => &["shutter_position"],
        EquipmentType::Sensor => &[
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
            "battery",
        ],
        EquipmentType::Button => &["action", "battery"],
        EquipmentType::Thermostat => &[
            "temperature",
            "temperature_outdoor",
            "setpoint",
            "power",
            "operation_mode",
            "generic",
            // From a thermostat device alone (`propose::plan`), never from a plug's relay.
            "on_off_state",
        ],
        EquipmentType::WaterHeater => &["on_off_state", "temperature", "power", "energy"],
        EquipmentType::Heater => &["generic", "on_off_state"],
        EquipmentType::WaterValve => &["on_off_state", "battery", "generic"],
        EquipmentType::EnergyMeter
        | EquipmentType::MainEnergyMeter
        | EquipmentType::EnergyProductionMeter => &["energy", "power"],
        EquipmentType::Appliance => &["generic", "energy"],
        EquipmentType::Awning => &["shutter_position"],
        EquipmentType::Door => &["shutter_position", "generic"],
        EquipmentType::Gate => &["generic", "contact_door"],
        EquipmentType::PoolPump => &["on_off_state", "generic"],
        EquipmentType::PoolCover => &["shutter_position", "position", "generic"],
        _ => &[],
    };
    categories.contains(&category)
}

/// Sowel's `RELEVANT_ORDERS` and `BIND_ALL_ORDER_TYPES` for the twenty-one types: the order keys a
/// type may bind (a thermostat binds every order its device has).
pub fn relevant_order(kind: EquipmentType, key: &str) -> bool {
    let keys: &[&str] = match kind {
        EquipmentType::Thermostat => return true,
        EquipmentType::LightOnoff
        | EquipmentType::Switch
        | EquipmentType::Heater
        | EquipmentType::WaterHeater => &["state", "on", "R1", "R2", "R3", "R4"],
        EquipmentType::WaterValve => &[
            "state",
            "irrigation_duration",
            "irrigation_interval",
            "irrigation_capacity",
            "total_number",
            "auto_close_when_water_shortage",
        ],
        EquipmentType::LightDimmable => &["state", "on", "brightness", "R1", "R2", "R3", "R4"],
        EquipmentType::LightColor => &[
            "state",
            "on",
            "brightness",
            "color",
            "color_temp",
            "R1",
            "R2",
            "R3",
            "R4",
        ],
        EquipmentType::Shutter | EquipmentType::Awning | EquipmentType::Door => {
            &["position", "state", "target_position"]
        }
        EquipmentType::Gate => &["R1", "R2", "R3", "R4", "command", "gate_trigger"],
        EquipmentType::PoolPump => &[
            "state", "on", "R1", "R2", "R3", "R4", "power1", "power2", "power3", "power4",
        ],
        EquipmentType::PoolCover => &[
            "state",
            "position",
            "target_position",
            "shutter_state",
            "shutter_position",
            "shutter1_state",
            "shutter1_position",
            "shutter2_state",
            "shutter2_position",
        ],
        _ => &[],
    };
    keys.contains(&key)
}

/// Sowel's `ORDER_CATEGORY_ALIASES`: the alias of an order category, whatever the type.
fn order_category_alias(category: &str) -> Option<&'static str> {
    Some(match category {
        "toggle_power" | "valve_toggle" | "pool_pump_toggle" | "shutter_move"
        | "pool_cover_move" => "state",
        "set_shutter_position" | "pool_cover_position" => "position",
        "set_brightness" => "brightness",
        "set_color_temp" => "color_temp",
        "set_color" => "color",
        "set_setpoint" | "set_pool_temperature_setpoint" => "setpoint",
        "gate_trigger" => "command",
        _ => return None,
    })
}

/// Sowel's `DATA_CATEGORY_ALIASES`: the alias of a data category, whatever the type.
fn data_category_alias(category: &str) -> Option<&'static str> {
    Some(match category {
        "on_off_state" | "cover_state" => "state",
        "shutter_position" => "position",
        "light_brightness" => "brightness",
        "light_color_temp" => "color_temp",
        "light_color" => "color",
        "setpoint" | "pool_temperature_setpoint" => "setpoint",
        "pool_water_temperature" => "temperature",
        "battery" => "battery",
        _ => return None,
    })
}

/// Sowel's `TYPE_CATEGORY_ALIASES` for the twenty-one types: a gate's trigger, a thermostat's, and the
/// water heater's water temperature (named so; its category keeps it out of the room's average).
fn type_category_alias(kind: EquipmentType, category: &str) -> Option<&'static str> {
    match (kind, category) {
        // A gate's relay is its trigger: these win over the global `state` (spec 150).
        (EquipmentType::Gate, "toggle_power") => Some("command"),
        (EquipmentType::Thermostat, "toggle_power") => Some("power"),
        (EquipmentType::Thermostat, "temperature") => Some("temperature"),
        (EquipmentType::Thermostat, "temperature_outdoor") => Some("outsideTemperature"),
        (EquipmentType::Thermostat, "operation_mode" | "set_operation_mode") => {
            Some("operationMode")
        }
        (EquipmentType::WaterHeater, "temperature") => Some("water_temperature"),
        _ => None,
    }
}

/// Sowel's `STANDARD_ALIASES` for the twenty-one types: per-type key aliases.
fn standard_alias(kind: EquipmentType, key: &str) -> Option<&'static str> {
    match (kind, key) {
        (EquipmentType::Thermostat, "targetTemperature") => Some("setpoint"),
        (EquipmentType::Thermostat, "insideTemperature") => Some("temperature"),
        (EquipmentType::Gate, "R1" | "R2" | "R3" | "R4" | "gate_trigger") => Some("command"),
        (
            EquipmentType::LightOnoff
            | EquipmentType::LightDimmable
            | EquipmentType::LightColor
            | EquipmentType::Switch
            | EquipmentType::Heater,
            "R1" | "R2" | "R3" | "R4",
        ) => Some("state"),
        (EquipmentType::WaterValve, "current_device_status") => Some("status"),
        (EquipmentType::WaterValve, "irrigation_duration") => Some("duration"),
        (EquipmentType::WaterValve, "irrigation_interval") => Some("interval"),
        (EquipmentType::WaterValve, "irrigation_capacity") => Some("capacity"),
        (EquipmentType::WaterValve, "total_number") => Some("cycles"),
        (EquipmentType::WaterValve, "auto_close_when_water_shortage") => {
            Some("autoCloseOnShortage")
        }
        _ => None,
    }
}

/// Which map of category aliases `resolve_alias` reads: the one of data or the one of orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Data,
    Order,
}

/// Sowel's `resolveAlias`: the alias of a device key for a type. Priority: a thermostat's boolean
/// `power` reading (`state`); the category, per type then global; the per-type key map; the key.
pub fn resolve_alias(
    key: &str,
    kind: EquipmentType,
    side: Side,
    category: Option<&str>,
    value_type: ValueType,
) -> String {
    if kind == EquipmentType::Thermostat
        && category == Some("power")
        && value_type == ValueType::Boolean
    {
        return THERMOSTAT_STATE_ALIAS.to_string();
    }
    if let Some(category) = category {
        if let Some(alias) = type_category_alias(kind, category) {
            return alias.to_string();
        }
        let global = match side {
            Side::Data => data_category_alias(category),
            Side::Order => order_category_alias(category),
        };
        if let Some(alias) = global {
            return alias.to_string();
        }
    }
    standard_alias(kind, key).unwrap_or(key).to_string()
}

/// Sowel's `uniqueAlias`: `base`, else `base_2`, `base_3`... the first not in `used`.
pub fn unique_alias(base: &str, used: &[&str]) -> String {
    if !used.contains(&base) {
        return base.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{base}_{n}");
        if !used.contains(&candidate.as_str()) {
            return candidate;
        }
        n += 1;
    }
}

/// Whether an alias is short enough for the API (`MAX_ALIAS_CHARS`).
pub fn alias_fits(alias: &str) -> bool {
    alias.chars().count() <= MAX_ALIAS_CHARS
}

/// An on/off command channel (Sowel's `isOnOffOrder`): a boolean order of category
/// `toggle_power`. Solite's orders have no enum type, so the ON/OFF enum form has no case.
pub(crate) fn is_on_off_order(order: &DeviceOrder) -> bool {
    order.value_type == ValueType::Boolean && order.category.as_deref() == Some("toggle_power")
}

/// Whether the device is itself a thermostat (Sowel's `isThermostatDevice`): it reads or takes a
/// setpoint.
pub fn is_thermostat_device(data: &[DeviceData], orders: &[DeviceOrder]) -> bool {
    data.iter().any(|d| d.category == "setpoint")
        || orders
            .iter()
            .any(|o| o.category.as_deref() == Some("set_setpoint"))
}

/// Whether the device is a relay (it reads `on_off_state` and is no thermostat): bound on a
/// thermostat, its `toggle_power` is the plug's beside it, not the thermostat's on/off.
pub fn is_plug_relay(data: &[DeviceData], orders: &[DeviceOrder]) -> bool {
    data.iter().any(|d| d.category == "on_off_state") && !is_thermostat_device(data, orders)
}

/// A ventilation's roles in one device (Sowel's `vmcAlias` over the `vmc` candidate of
/// `computeBindingCandidates`): the device's on/off orders sorted by key (case-insensitively, as
/// `localeCompare`), the first is `low`, the second `high`, the others have no role. The data of
/// the same key take the same alias.
pub fn vmc_roles(orders: &[DeviceOrder]) -> Vec<(String, &'static str)> {
    let mut keys: Vec<&str> = orders
        .iter()
        .filter(|o| is_on_off_order(o))
        .map(|o| &*o.key)
        .collect();
    crate::sort::sort_by(&mut keys, |a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    keys.into_iter()
        .zip(["low", "high"])
        .map(|(key, role)| (key.to_string(), role))
        .collect()
}
