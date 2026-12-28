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
    for category in ["on_off_state", "temperature", "power", "energy"] {
        assert!(relevant_data(kind, category), "{category}");
    }
    assert!(!relevant_data(kind, "humidity"));
    assert_eq!(data_alias(kind, "state", "on_off_state"), "state");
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
    for key in ["state", "on", "R1", "R2", "R3", "R4"] {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "brightness"));
    // Sowel's `STANDARD_ALIASES` has no `water_heater` entry: a relay order is `state` through
    // its category (what a device that declares one gives), a bare `R1` keeps its key.
    assert_eq!(order_alias(kind, "R1", Some("toggle_power")), "state");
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
    assert!(relevant_data(kind, "on_off_state"));
    assert!(relevant_data(kind, "generic"));
    assert!(
        !relevant_data(kind, "pilot_wire_mode"),
        "the pilot wire is not ported"
    );
    assert!(!relevant_data(kind, "temperature"));
    assert_eq!(data_alias(kind, "state", "on_off_state"), "state");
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
    for category in ["on_off_state", "battery", "generic"] {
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

const SHUTTER_ORDERS: [&str; 3] = ["position", "state", "target_position"];

#[test]
fn an_awning_binds_a_position_and_the_shutters_orders() {
    let kind = EquipmentType::Awning;
    assert!(relevant_data(kind, "shutter_position"));
    assert!(!relevant_data(kind, "on_off_state"));
    for key in SHUTTER_ORDERS {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "R1"));
}

#[test]
fn a_door_binds_a_position_or_a_generic_and_the_shutters_orders() {
    let kind = EquipmentType::Door;
    assert!(relevant_data(kind, "shutter_position"));
    assert!(relevant_data(kind, "generic"));
    assert!(!relevant_data(kind, "on_off_state"));
    for key in SHUTTER_ORDERS {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "R1"));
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
    for category in ["generic", "contact_door"] {
        assert!(relevant_data(kind, category), "{category}");
    }
    assert!(!relevant_data(kind, "on_off_state"));
    for key in ["R1", "R2", "R3", "R4", "command", "gate_trigger"] {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "state"));
}

#[test]
fn every_trigger_of_a_gate_is_aliased_command_and_the_type_wins_over_the_global_state() {
    let kind = EquipmentType::Gate;
    assert_eq!(order_alias(kind, "R2", None), "command");
    assert_eq!(order_alias(kind, "gate_trigger", None), "command");
    assert_eq!(order_alias(kind, "x", Some("gate_trigger")), "command");
    assert_eq!(order_alias(kind, "x", Some("toggle_power")), "command");
    assert_eq!(order_alias(kind, "x", Some("toggle_power")), "command");
}

#[test]
fn light_toggle_stays_state_on_a_switch_and_a_light() {
    for kind in [EquipmentType::Switch, EquipmentType::LightOnoff] {
        assert_eq!(order_alias(kind, "R1", Some("toggle_power")), "state");
    }
}

#[test]
fn a_pool_pump_binds_a_relay() {
    let kind = EquipmentType::PoolPump;
    assert!(relevant_data(kind, "on_off_state"));
    assert!(relevant_data(kind, "generic"));
    assert!(!relevant_data(kind, "shutter_position"));
    for key in [
        "state", "on", "R1", "R2", "R3", "R4", "power1", "power2", "power3", "power4",
    ] {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "position"));
}

#[test]
fn a_pool_pumps_key_r1_keeps_its_key_and_its_categories_give_state() {
    let kind = EquipmentType::PoolPump;
    assert_eq!(order_alias(kind, "R1", None), "R1");
    assert_eq!(order_alias(kind, "R1", Some("toggle_power")), "state");
    assert_eq!(order_alias(kind, "R1", Some("pool_pump_toggle")), "state");
}

#[test]
fn a_pool_cover_binds_a_position_and_nine_order_keys() {
    let kind = EquipmentType::PoolCover;
    for category in ["shutter_position", "position", "generic"] {
        assert!(relevant_data(kind, category), "{category}");
    }
    assert!(!relevant_data(kind, "on_off_state"));
    for key in [
        "state",
        "position",
        "target_position",
        "shutter_state",
        "shutter_position",
        "shutter1_state",
        "shutter1_position",
        "shutter2_state",
        "shutter2_position",
    ] {
        assert!(relevant_order(kind, key), "{key}");
    }
    assert!(!relevant_order(kind, "R1"));
}

#[test]
fn a_pool_cover_aliases_its_move_and_position_categories() {
    let kind = EquipmentType::PoolCover;
    assert_eq!(order_alias(kind, "x", Some("pool_cover_move")), "state");
    assert_eq!(order_alias(kind, "x", Some("shutter_move")), "state");
    assert_eq!(
        order_alias(kind, "x", Some("pool_cover_position")),
        "position"
    );
    assert_eq!(
        order_alias(kind, "x", Some("set_shutter_position")),
        "position"
    );
}

#[test]
fn a_vmc_has_rules_but_no_relevant_data_or_order_it_is_candidate_based_as_sowels() {
    let kind = EquipmentType::Vmc;
    assert!(has_rules(kind));
    for category in [
        "on_off_state",
        "generic",
        "power",
        "energy",
        "temperature",
        "humidity",
        "shutter_position",
    ] {
        assert!(!relevant_data(kind, category), "{category}");
    }
    for key in [
        "state", "on", "R1", "power1", "command", "low", "high", "speed",
    ] {
        assert!(!relevant_order(kind, key), "{key}");
    }
}
