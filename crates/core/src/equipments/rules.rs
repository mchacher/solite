//! How a device's points are bound on an equipment type (specs 027 R2.2, 084, 091, 094 and 127):
//! what a type may bind, and the alias a binding gets. The answers come from the types' contracts
//! (`contracts.rs`), read here as Sowel's `src/shared/binding-plan.ts` reads its own.

use super::contracts::{self, Besides, Contract, Role, USUAL_NAMES};
use super::{EquipmentType, MAX_ALIAS_CHARS};
use crate::devices::{DeviceData, DeviceOrder, ValueType};

/// Sowel's `THERMOSTAT_STATE_ALIAS`: a thermostat's boolean run state is bound under it.
pub const THERMOSTAT_STATE_ALIAS: &str = "state";

/// Whether this type has binding rules here: the twenty-one types with a contract.
pub fn has_rules(kind: EquipmentType) -> bool {
    contracts::of(kind).is_some()
}

fn roles(kind: EquipmentType) -> &'static [Role] {
    contracts::of(kind).map_or(&[], |c| c.roles)
}

fn takes(kind: EquipmentType, besides: impl Fn(Besides) -> bool) -> bool {
    contracts::of(kind).is_some_and(|c: &Contract| besides(c.besides))
}

/// The data categories a type may bind.
pub fn relevant_data(kind: EquipmentType, category: &str) -> bool {
    category == "generic" && takes(kind, |e| e != Besides::None)
        || roles(kind).iter().any(|r| r.data.contains(&category))
}

/// Whether a type binds this category as a reading of the whole device, under the device's own key.
pub fn own_reading(kind: EquipmentType, category: &str) -> bool {
    roles(kind)
        .iter()
        .any(|r| r.own_key && r.data.contains(&category))
}

/// The orders a type may bind by their key (a thermostat binds every order its device has). A key
/// speaks for an order without a category, or for an on/off: the `state` of a shutter's module is no
/// command of a heater, as Sowel.
pub fn relevant_order(kind: EquipmentType, key: &str, category: Option<&str>) -> bool {
    let by_key = matches!(category, None | Some("generic" | "toggle_power"));
    takes(kind, |e| e == Besides::All)
        || by_key && roles(kind).iter().any(|r| r.keys.contains(&key))
}

/// Which categories `resolve_alias` reads: those of the data or those of the orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Data,
    Order,
}

/// Sowel's `resolveAlias`: the alias of a device key for a type. Priority: a thermostat's boolean
/// `power` reading (`state`); the category, by the type's contract then by its usual name; the key,
/// by the contract; the key itself. `generic` says nothing: the key does.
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
    let roles = roles(kind);
    let by_category = category.filter(|c| *c != "generic").and_then(|category| {
        let played = roles.iter().find(|r| {
            match side {
                Side::Data => r.data,
                Side::Order => r.orders,
            }
            .contains(&category)
        });
        match played {
            Some(r) if r.own_key => Some(key),
            Some(r) => Some(r.role),
            None => USUAL_NAMES
                .iter()
                .find(|(known, _)| *known == category)
                .map(|(_, name)| *name),
        }
    });
    let by_key = || roles.iter().find(|r| r.keys.contains(&key)).map(|r| r.role);
    by_category.or_else(by_key).unwrap_or(key).to_string()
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
