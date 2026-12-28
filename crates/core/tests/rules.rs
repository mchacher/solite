//! What the contracts of the equipment types say (spec 127, first Sowel's rules of specs 084 and 091):
//! the data and orders a type may bind, and their aliases.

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
        "named for the water it measures"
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
    assert!(relevant_order(kind, "state", None));
    assert!(!relevant_order(kind, "brightness", None));
    // An output of a relay with two is `state` through its category.
    assert_eq!(order_alias(kind, "state_l2", Some("light_toggle")), "state");
    assert_eq!(order_alias(kind, "state_l2", Some("toggle_power")), "state");
    assert_eq!(data_alias(kind, "power", "power"), "power");
    assert_eq!(data_alias(kind, "energy", "energy"), "energy");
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
    assert!(relevant_order(kind, "state", None));
    assert!(!relevant_order(kind, "position", None));
}

#[test]
fn a_valve_with_irrigation_duration_and_current_status_gets_duration_and_status() {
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
}

#[test]
fn a_temperature_reading_is_not_relevant_to_a_water_valve() {
    let kind = EquipmentType::WaterValve;
    for category in ["light_state", "battery", "power", "energy", "generic"] {
        assert!(relevant_data(kind, category), "{category}");
    }
    for category in ["temperature", "voltage", "water_leak", "motion"] {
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
        assert!(relevant_order(kind, key, None), "{key}");
        assert_eq!(order_alias(kind, key, None), alias, "{key}");
    }
    assert!(relevant_order(kind, "state", None));
    assert!(!relevant_order(kind, "R1", None));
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
}

#[test]
fn only_the_twenty_one_types_have_rules() {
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
        "awning",
        "door",
        "gate",
        "pool_pump",
        "pool_cover",
        "vmc",
    ];
    with.sort_unstable();
    expected.sort_unstable();
    assert_eq!(with, expected);
    assert_eq!(EquipmentType::ALL.len() - with.len(), 10);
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
            assert!(!relevant_order(kind, key, None), "{kind:?} {key}");
        }
        // Sowel has no alias for them: the key stays.
        assert_eq!(data_alias(kind, "power", "power"), "power");
        assert_eq!(data_alias(kind, "energy", "energy"), "energy");
    }
}

#[test]
fn an_appliance_binds_generic_power_and_energy_and_no_order() {
    let kind = EquipmentType::Appliance;
    assert!(relevant_data(kind, "generic"));
    assert!(relevant_data(kind, "energy"));
    assert!(relevant_data(kind, "power"));
    assert!(!relevant_data(kind, "voltage"));
    for key in ["state", "on", "R1", "position"] {
        assert!(!relevant_order(kind, key, None), "{key}");
    }
}

#[test]
fn an_awning_reads_a_position() {
    let kind = EquipmentType::Awning;
    assert!(relevant_data(kind, "shutter_position"));
    assert!(!relevant_data(kind, "light_state"));
}

#[test]
fn a_door_reads_a_position_or_a_word_without_category() {
    let kind = EquipmentType::Door;
    assert!(relevant_data(kind, "shutter_position"));
    assert!(relevant_data(kind, "generic"));
    assert!(!relevant_data(kind, "light_state"));
}

#[test]
fn an_awning_and_a_door_alias_their_orders_and_position_as_a_shutter() {
    for kind in [EquipmentType::Awning, EquipmentType::Door] {
        assert_eq!(order_alias(kind, "x", Some("shutter_move")), "state");
        assert_eq!(
            order_alias(kind, "x", Some("set_shutter_position")),
            "position"
        );
        assert_eq!(data_alias(kind, "x", "shutter_position"), "position");
    }
}

#[test]
fn a_gate_binds_a_trigger_and_a_contact() {
    let kind = EquipmentType::Gate;
    assert!(relevant_data(kind, "contact_door"));
    assert!(!relevant_data(kind, "light_state"));
    for key in ["R1", "R2", "R3", "R4", "command", "gate_trigger"] {
        assert!(relevant_order(kind, key, None), "{key}");
    }
    assert!(!relevant_order(kind, "state", None));
}

#[test]
fn every_trigger_of_a_gate_is_aliased_command_and_the_type_wins_over_the_global_state() {
    let kind = EquipmentType::Gate;
    assert_eq!(order_alias(kind, "R2", None), "command");
    assert_eq!(order_alias(kind, "gate_trigger", None), "command");
    assert_eq!(order_alias(kind, "x", Some("gate_trigger")), "command");
    assert_eq!(order_alias(kind, "x", Some("light_toggle")), "command");
    assert_eq!(order_alias(kind, "x", Some("toggle_power")), "command");
}

#[test]
fn light_toggle_stays_state_on_a_switch_and_a_light() {
    for kind in [EquipmentType::Switch, EquipmentType::LightOnoff] {
        assert_eq!(order_alias(kind, "R1", Some("light_toggle")), "state");
    }
}

#[test]
fn a_pool_pump_reads_and_drives_its_relay() {
    let kind = EquipmentType::PoolPump;
    assert!(relevant_data(kind, "light_state"));
    assert!(!relevant_data(kind, "shutter_position"));
    assert_eq!(order_alias(kind, "state_l1", Some("light_toggle")), "state");
}

#[test]
fn a_pool_cover_reads_a_position_and_takes_a_shutters_orders() {
    let kind = EquipmentType::PoolCover;
    assert!(relevant_data(kind, "shutter_position"));
    assert!(!relevant_data(kind, "light_state"));
    assert_eq!(order_alias(kind, "x", Some("shutter_move")), "state");
    assert_eq!(
        order_alias(kind, "x", Some("set_shutter_position")),
        "position"
    );
}

#[test]
fn a_vmc_has_no_relevant_order_and_its_relays_are_told_by_their_channel() {
    let kind = EquipmentType::Vmc;
    assert!(has_rules(kind));
    for category in [
        "light_state",
        "generic",
        "voltage",
        "temperature",
        "humidity",
        "shutter_position",
    ] {
        assert!(!relevant_data(kind, category), "{category}");
    }
    for key in [
        "state", "on", "R1", "power1", "command", "low", "high", "speed",
    ] {
        assert!(!relevant_order(kind, key, None), "{key}");
    }
}

/// Spec 127, as Sowel: the `state` of a shutter's module is no command of a heater.
#[test]
fn a_key_does_not_speak_for_an_order_of_another_category() {
    let kind = EquipmentType::Heater;
    for category in [None, Some("light_toggle"), Some("toggle_power")] {
        assert!(relevant_order(kind, "state", category), "{category:?}");
    }
    for category in ["shutter_move", "set_brightness"] {
        assert!(!relevant_order(kind, "state", Some(category)), "{category}");
    }
    // A thermostat is one appliance: every order.
    assert!(relevant_order(
        EquipmentType::Thermostat,
        "x",
        Some("shutter_move")
    ));
}
