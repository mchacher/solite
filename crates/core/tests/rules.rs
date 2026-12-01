//! Binding rules of the water heater, the heater and the water valve (spec 084 R1): Sowel's
//! `RELEVANT_DATA`, `RELEVANT_ORDERS`, the aliases of `resolveAlias`, and `has_rules`.

use solite_core::devices::ValueType;
use solite_core::equipments::EquipmentType;
use solite_core::equipments::rules::{
    Side, has_rules, relevant_data, relevant_order, resolve_alias,
};

fn data_alias(kind: EquipmentType, key: &str, category: &str) -> String {
    resolve_alias(key, kind, Side::Data, Some(category), ValueType::Number)
}

fn order_alias(kind: EquipmentType, key: &str, category: Option<&str>) -> String {
    resolve_alias(key, kind, Side::Order, category, ValueType::Boolean)
}

#[test]
fn a_metered_relay_bound_as_a_water_heater_gets_state_power_energy_and_water_temperature() {
    let kind = EquipmentType::WaterHeater;
    for category in ["light_state", "temperature", "power", "energy"] {
        assert!(relevant_data(kind, category), "{category}");
    }
    assert!(!relevant_data(kind, "humidity"));
    assert_eq!(data_alias(kind, "state", "light_state"), "state");
    assert_eq!(data_alias(kind, "power", "power"), "power");
    assert_eq!(data_alias(kind, "energy", "energy"), "energy");
    assert_eq!(
        data_alias(kind, "temperature", "temperature"),
        "water_temperature",
        "kept out of the room's average"
    );
    // A thermostat's temperature stays `temperature`.
    assert_eq!(
        data_alias(EquipmentType::Thermostat, "temperature", "temperature"),
        "temperature"
    );
    assert_eq!(
        data_alias(EquipmentType::Sensor, "temperature", "temperature"),
        "temperature"
    );
}

#[test]
fn a_water_heater_order_is_aliased_state_by_its_category_and_power_energy_by_their_data() {
    let kind = EquipmentType::WaterHeater;
    for key in ["state", "on", "R1", "R2", "R3", "R4"] {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "brightness"));
    // Sowel's `STANDARD_ALIASES` has no `water_heater` entry: a relay order is `state` through
    // its category (what a device that declares one gives), a bare `R1` keeps its key.
    assert_eq!(order_alias(kind, "R1", Some("light_toggle")), "state");
    assert_eq!(order_alias(kind, "R1", Some("toggle_power")), "state");
    assert_eq!(order_alias(kind, "R1", None), "R1");
    assert_eq!(data_alias(kind, "power", "power"), "power");
    assert_eq!(data_alias(kind, "energy", "energy"), "energy");
}

#[test]
fn a_relay_with_r1_bound_as_a_heater_gets_the_order_aliased_state() {
    let kind = EquipmentType::Heater;
    for key in ["state", "on", "R1", "R2", "R3", "R4"] {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "position"));
    for key in ["R1", "R2", "R3", "R4"] {
        assert_eq!(order_alias(kind, key, None), "state", "{key}");
    }
}

#[test]
fn a_heater_with_light_state_data_gets_the_alias_state() {
    let kind = EquipmentType::Heater;
    assert!(relevant_data(kind, "light_state"));
    assert!(relevant_data(kind, "generic"));
    assert!(
        !relevant_data(kind, "pilot_wire_mode"),
        "the pilot wire is not ported"
    );
    assert!(!relevant_data(kind, "temperature"));
    assert_eq!(data_alias(kind, "state", "light_state"), "state");
}

#[test]
fn a_valve_with_irrigation_duration_current_status_and_valve_toggle_gets_duration_status_state() {
    let kind = EquipmentType::WaterValve;
    assert_eq!(
        order_alias(kind, "irrigation_duration", Some("generic")),
        "duration"
    );
    assert_eq!(
        resolve_alias(
            "current_device_status",
            kind,
            Side::Data,
            Some("generic"),
            ValueType::Text
        ),
        "status"
    );
    assert_eq!(
        order_alias(kind, "valve_state", Some("valve_toggle")),
        "state"
    );
}

#[test]
fn a_temperature_reading_is_not_relevant_to_a_water_valve() {
    let kind = EquipmentType::WaterValve;
    for category in ["light_state", "battery", "generic"] {
        assert!(relevant_data(kind, category), "{category}");
    }
    for category in ["temperature", "power", "energy", "water_leak", "motion"] {
        assert!(!relevant_data(kind, category), "{category}");
    }
}

#[test]
fn the_six_water_valve_aliases_are_sowels() {
    let kind = EquipmentType::WaterValve;
    let orders = [
        ("irrigation_duration", "duration"),
        ("irrigation_interval", "interval"),
        ("irrigation_capacity", "capacity"),
        ("total_number", "cycles"),
        ("auto_close_when_water_shortage", "autoCloseOnShortage"),
    ];
    for (key, alias) in orders {
        assert!(relevant_order(kind, key), "{key}");
        assert_eq!(order_alias(kind, key, None), alias, "{key}");
    }
    assert!(relevant_order(kind, "state"));
    assert!(!relevant_order(kind, "R1"));
    assert_eq!(
        resolve_alias(
            "current_device_status",
            kind,
            Side::Data,
            None,
            ValueType::Text
        ),
        "status"
    );
    assert_eq!(
        order_alias(kind, "valve_toggle", Some("valve_toggle")),
        "state"
    );
}

#[test]
fn only_the_fifteen_types_have_rules() {
    let mut with: Vec<&str> = EquipmentType::ALL
        .into_iter()
        .filter(|kind| has_rules(*kind))
        .map(EquipmentType::as_str)
        .collect();
    let mut expected = vec![
        "light_onoff",
        "light_dimmable",
        "light_color",
        "shutter",
        "switch",
        "sensor",
        "button",
        "thermostat",
        "water_heater",
        "heater",
        "water_valve",
        "energy_meter",
        "main_energy_meter",
        "energy_production_meter",
        "appliance",
    ];
    with.sort_unstable();
    expected.sort_unstable();
    assert_eq!(with, expected);
    assert_eq!(EquipmentType::ALL.len() - with.len(), 16);
}

#[test]
fn the_three_meters_bind_power_and_energy_and_no_order() {
    for kind in [
        EquipmentType::EnergyMeter,
        EquipmentType::MainEnergyMeter,
        EquipmentType::EnergyProductionMeter,
    ] {
        for category in ["power", "energy"] {
            assert!(relevant_data(kind, category), "{kind:?} {category}");
        }
        assert!(!relevant_data(kind, "humidity"), "{kind:?}");
        assert!(!relevant_data(kind, "generic"), "{kind:?}");
        for key in ["state", "on", "R1", "position", "command"] {
            assert!(!relevant_order(kind, key), "{kind:?} {key}");
        }
        // Sowel has no alias for them: the key stays.
        assert_eq!(data_alias(kind, "power", "power"), "power");
        assert_eq!(data_alias(kind, "energy", "energy"), "energy");
    }
}

#[test]
fn an_appliance_binds_generic_and_energy_but_not_power_and_no_order() {
    let kind = EquipmentType::Appliance;
    assert!(relevant_data(kind, "generic"));
    assert!(relevant_data(kind, "energy"));
    assert!(!relevant_data(kind, "power"));
    for key in ["state", "on", "R1", "position"] {
        assert!(!relevant_order(kind, key), "{key}");
    }
}
