//! Recognition of a paired device (spec 027 R3): `equipments::propose` gives the type and the
//! bindings of a device from its data and orders, with the aliases of Sowel's `resolveAlias`.
//! The garage's devices are built as the other tests build them; the others are synthetic.

mod support;

use serde_json::{Value, json};
use solite_core::devices::{DeviceWithDetails, parse_list};
use solite_core::equipments::propose::plan;
use solite_core::equipments::{EquipmentType, Proposal, propose};
use support::*;

/// A device made from JSON: data as `(key, category, type)`, orders as `(key, category, type)`.
/// The ids are `n` and the position, so they are the same from run to run.
fn synthetic(
    n: u8,
    data: &[(&str, &str, &str)],
    orders: &[(&str, Option<&str>, &str)],
) -> DeviceWithDetails {
    let id =
        |prefix: u8, j: usize| format!("{prefix:02x}{n:02x}{j:02x}00-0000-4000-8000-000000000000");
    let device_id = id(0xd0, 0);
    let data: Vec<Value> = data
        .iter()
        .enumerate()
        .map(|(j, (key, category, kind))| {
            json!({"id": id(0xda, j), "deviceId": device_id, "key": key, "type": kind,
                   "category": category, "value": null, "lastUpdated": null})
        })
        .collect();
    let orders: Vec<Value> = orders
        .iter()
        .enumerate()
        .map(|(j, (key, category, kind))| {
            let mut order =
                json!({"id": id(0xdb, j), "deviceId": device_id, "key": key, "type": kind});
            if let Some(category) = category {
                order["category"] = json!(category);
            }
            order
        })
        .collect();
    let device = json!({
        "id": device_id, "integrationId": "solite",
        "sourceDeviceId": format!("0x00124b00ee{n:06x}"), "name": format!("Synthetic {n}"),
        "zoneId": null, "source": "solite", "status": "online", "powerSource": "mains",
        "lastSeen": null, "createdAt": solite_core::devices::format_iso(T0),
        "updatedAt": solite_core::devices::format_iso(T0), "data": data, "orders": orders,
    });
    parse_list(&json!([device]).to_string())
        .map(|mut list| list.remove(0))
        .unwrap()
}

/// The data and the order of a relay-like on/off channel, `key` and all.
const ON_OFF_DATA: (&str, &str, &str) = ("state", "on_off_state", "boolean");
const ON_OFF_ORDER: (&str, Option<&str>, &str) = ("state", Some("toggle_power"), "boolean");

fn aliases(bindings: &[(solite_core::devices::Id, solite_core::equipments::Alias)]) -> Vec<&str> {
    bindings.iter().map(|(_, alias)| &**alias).collect()
}

fn proposal(device: &DeviceWithDetails) -> Proposal {
    propose(device).expect("a proposal")
}

/// A garage device of the home of a rig, as the registry holds it.
fn held(rig: &Rig, id: &str) -> DeviceWithDetails {
    rig.home.devices.get(id).unwrap().clone()
}

#[test]
fn the_garage_relay_is_a_switch_with_its_state_data_and_order() {
    let mut rig = Rig::new();
    let relay = rig.relay(3);
    let device = held(&rig, &relay);
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::Switch);
    assert_eq!(aliases(&p.data), ["state"]);
    assert_eq!(aliases(&p.orders), ["state"]);
    assert_eq!(
        p.data[0].0, device.data[0].id,
        "the id of the device's data"
    );
    assert_eq!(p.orders[0].0, device.orders[0].id, "and of its order");
}

#[test]
fn the_garage_snzb02_is_a_sensor_without_its_voltage() {
    let mut rig = Rig::new();
    let th = rig.sensor(1);
    let p = proposal(&held(&rig, &th));
    assert_eq!(p.kind, EquipmentType::Sensor);
    assert_eq!(aliases(&p.data), ["temperature", "humidity", "battery"]);
    assert!(p.orders.is_empty());
}

#[test]
fn the_garage_motion_sensor_is_a_sensor_with_its_occupancy_and_battery() {
    let mut rig = Rig::new();
    let e = eui(2);
    rig.home.devices.announced(e, 0x80, rig.now);
    rig.home
        .devices
        .identified(e, Some("eWeLink"), Some("MS01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0406, 0x0001], rig.now, &mut *rig.random)
        .unwrap();
    let pir = rig.device(2);
    let p = proposal(&held(&rig, &pir));
    assert_eq!(p.kind, EquipmentType::Sensor);
    assert_eq!(aliases(&p.data), ["occupancy", "battery"]);
}

#[test]
fn a_dimmer_is_dimmable_with_state_and_brightness_both_ways() {
    let device = synthetic(
        1,
        &[ON_OFF_DATA, ("brightness", "light_brightness", "number")],
        &[
            ON_OFF_ORDER,
            ("brightness", Some("set_brightness"), "number"),
        ],
    );
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::LightDimmable);
    assert_eq!(aliases(&p.data), ["state", "brightness"]);
    assert_eq!(aliases(&p.orders), ["state", "brightness"]);
}

#[test]
fn a_colour_bulb_is_light_color_with_sowels_aliases() {
    let device = synthetic(
        2,
        &[
            ON_OFF_DATA,
            ("brightness", "light_brightness", "number"),
            ("color_temp", "light_color_temp", "number"),
        ],
        &[
            ON_OFF_ORDER,
            ("brightness", Some("set_brightness"), "number"),
            ("color_temp", Some("set_color_temp"), "number"),
        ],
    );
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::LightColor);
    assert_eq!(aliases(&p.data), ["state", "brightness", "color_temp"]);
    assert_eq!(aliases(&p.orders), ["state", "brightness", "color_temp"]);
    // A colour order alone, with no colour data, is enough; its key is renamed by its category.
    let device = synthetic(
        3,
        &[ON_OFF_DATA],
        &[ON_OFF_ORDER, ("color", Some("set_color"), "number")],
    );
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::LightColor);
    assert_eq!(aliases(&p.orders), ["state", "color"]);
}

#[test]
fn a_thermostat_binds_its_data_and_every_order() {
    let device = synthetic(
        4,
        &[
            ("local_temperature", "temperature", "number"),
            ("occupied_heating_setpoint", "setpoint", "number"),
            ("running", "power", "boolean"),
        ],
        &[
            ("occupied_heating_setpoint", Some("set_setpoint"), "number"),
            ("child_lock", None, "boolean"),
        ],
    );
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::Thermostat);
    assert_eq!(aliases(&p.data), ["temperature", "setpoint", "state"]);
    assert_eq!(aliases(&p.orders), ["setpoint", "child_lock"]);
}

#[test]
fn a_shutter_binds_its_position() {
    let device = synthetic(
        5,
        &[("position", "shutter_position", "number")],
        &[
            ("position", Some("set_shutter_position"), "number"),
            ("state", Some("shutter_move"), "boolean"),
        ],
    );
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::Shutter);
    assert_eq!(aliases(&p.data), ["position"]);
    assert_eq!(aliases(&p.orders), ["position", "state"]);
}

#[test]
fn a_button_binds_its_action_and_battery() {
    let device = synthetic(
        6,
        &[
            ("action", "action", "number"),
            ("battery", "battery", "number"),
        ],
        &[],
    );
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::Button);
    assert_eq!(aliases(&p.data), ["action", "battery"]);
}

#[test]
fn a_device_with_only_a_battery_or_nothing_read_gets_no_proposal() {
    let battery = synthetic(7, &[("battery", "battery", "number")], &[]);
    assert_eq!(propose(&battery), None);
    let nothing = synthetic(8, &[], &[]);
    assert_eq!(propose(&nothing), None);
}

#[test]
fn a_shutter_that_takes_no_command_gets_no_empty_proposal() {
    let device = synthetic(8, &[("position", "shutter_position", "number")], &[]);
    assert_eq!(propose(&device), None);
    assert!(propose_all(&device).is_empty());
}

#[test]
fn a_relay_takes_the_data_of_its_channel_only() {
    let device = synthetic(
        9,
        &[
            ("state_l1", "on_off_state", "boolean"),
            ("state_l2", "on_off_state", "boolean"),
        ],
        &[ON_OFF_ORDER],
    );
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::Switch);
    // No data carries the order's key: none is bound, as the form plans it (spec 123).
    assert!(p.data.is_empty());
    assert_eq!(aliases(&p.orders), ["state"]);
}

#[test]
fn twenty_sensor_data_give_eight_bindings() {
    // The key is the alias (a temperature has no alias of its own): twenty of the same key.
    let data = [("temperature", "temperature", "number"); 20];
    let p = proposal(&synthetic(10, &data, &[]));
    assert_eq!(p.kind, EquipmentType::Sensor);
    assert_eq!(p.data.len(), 8);
    assert_eq!(aliases(&p.data)[..2], ["temperature", "temperature_2"]);
    assert_eq!(aliases(&p.data)[7], "temperature_8");
}

#[test]
fn an_alias_past_32_characters_is_left_out() {
    let long = "x".repeat(33);
    let p = proposal(&synthetic(
        11,
        &[
            (long.as_str(), "humidity", "number"),
            ("t", "temperature", "number"),
        ],
        &[],
    ));
    assert_eq!(aliases(&p.data), ["t"], "the long alias is left out");
}

#[test]
fn a_paired_colour_bulb_is_a_light_color_with_four_data_and_four_orders() {
    // The registry's own device for the clusters 0x0006, 0x0008 and 0x0300 (spec 031).
    let mut rig = Rig::new();
    let e = eui(0x7D);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("CLR01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0006, 0x0008, 0x0300], rig.now, &mut *rig.random)
        .unwrap();
    let device = held(&rig, &rig.device(0x7D));
    let p = proposal(&device);
    assert_eq!(p.kind, EquipmentType::LightColor);
    assert_eq!(
        aliases(&p.data),
        ["state", "brightness", "color_temp", "color"]
    );
    assert_eq!(
        aliases(&p.orders),
        ["state", "brightness", "color_temp", "color"]
    );
}

#[test]
fn a_plain_relay_and_a_metering_plug_are_switches_never_lights() {
    // Spec 118 (#233): nothing says they are lights.
    for (n, data, read) in [
        (1, vec![ON_OFF_DATA], vec!["state"]),
        (
            2,
            vec![
                ON_OFF_DATA,
                ("power", "power", "number"),
                ("energy", "energy", "number"),
                ("voltage", "voltage", "number"),
            ],
            // Spec 127: its power and energy too.
            vec!["state", "power", "energy"],
        ),
    ] {
        let p = proposal(&synthetic(n, &data, &[ON_OFF_ORDER]));
        assert_eq!(p.kind, EquipmentType::Switch, "device {n}");
        assert_eq!(aliases(&p.data), read);
        assert_eq!(aliases(&p.orders), ["state"]);
    }
}

/// Spec 127 (D161): a relay with several outputs measures them together.
#[test]
fn the_power_of_a_relay_with_two_outputs_goes_to_no_single_output() {
    let mut data = DUO_DATA.to_vec();
    data.extend([
        ("power", "power", "number"),
        ("energy", "energy", "number"),
        ("battery", "battery", "number"),
    ]);
    let device = synthetic(60, &data, &DUO_ORDERS);
    for kind in [
        EquipmentType::LightOnoff,
        EquipmentType::LightDimmable,
        EquipmentType::LightColor,
        EquipmentType::Switch,
        EquipmentType::PoolPump,
        EquipmentType::Heater,
        EquipmentType::WaterHeater,
    ] {
        let p = plan(&device, kind, Some("state_l2"));
        assert_eq!(aliases(&p.data), ["state"], "{kind:?}");
    }
    // The battery is the module's, the whole of it.
    let p = plan(&device, EquipmentType::WaterValve, None);
    assert_eq!(aliases(&p.data), ["state", "battery"]);
    // A ventilation holds both outputs.
    let p = plan(&device, EquipmentType::Vmc, None);
    assert_eq!(aliases(&p.data), ["low", "high", "power", "energy"]);
}

/// A heater's relay drives the pilot wire: the radiator draws elsewhere, where a meter reads it.
#[test]
fn a_heater_takes_the_power_of_a_meter_and_not_of_its_relay() {
    let read = [
        ("state", "on_off_state", "boolean"),
        ("power", "power", "number"),
        ("energy", "energy", "number"),
    ];
    let relay = synthetic(62, &read, &[ON_OFF_ORDER]);
    assert_eq!(
        aliases(&plan(&relay, EquipmentType::Heater, None).data),
        ["state"]
    );
    let valve = plan(&relay, EquipmentType::WaterValve, None);
    assert_eq!(aliases(&valve.data), ["state", "power", "energy"]);
    let meter = synthetic(63, &read[1..], &[]);
    assert_eq!(
        aliases(&plan(&meter, EquipmentType::Heater, None).data),
        ["power", "energy"]
    );
}

#[test]
fn the_whole_devices_readings_need_a_channel_first() {
    // A meter without a command is no light, no plug and no shutter, whatever it measures.
    let device = synthetic(
        61,
        &[
            ("power", "power", "number"),
            ("battery", "battery", "number"),
        ],
        &[],
    );
    for kind in [EquipmentType::Switch, EquipmentType::Shutter] {
        assert!(plan(&device, kind, None).data.is_empty(), "{kind:?}");
    }
}

/// Spec 127 (R5): Sowel's category says the word, whatever its key.
#[test]
fn a_door_binds_its_word_by_the_category_opening_state() {
    let device = synthetic(
        62,
        &[
            ("position", "shutter_position", "number"),
            ("door", "opening_state", "text"),
            ("other", "generic", "text"),
        ],
        &[("move", Some("shutter_move"), "text")],
    );
    let p = plan(&device, EquipmentType::Door, None);
    assert_eq!(aliases(&p.data), ["position", "state"]);
}

#[test]
fn an_irrigation_or_flow_key_makes_a_water_valve() {
    let valve = synthetic(
        3,
        &[ON_OFF_DATA, ("battery", "battery", "number")],
        &[ON_OFF_ORDER, ("irrigation_duration", None, "number")],
    );
    let p = proposal(&valve);
    assert_eq!(p.kind, EquipmentType::WaterValve);
    assert_eq!(aliases(&p.data), ["state", "battery"]);
    assert_eq!(aliases(&p.orders), ["state", "duration"]);
    let flow = synthetic(
        4,
        &[ON_OFF_DATA, ("flow", "generic", "number")],
        &[ON_OFF_ORDER],
    );
    assert_eq!(proposal(&flow).kind, EquipmentType::WaterValve);
}

#[test]
fn a_thermostat_or_a_shutter_with_an_on_off_order_is_not_a_light() {
    let thermostat = synthetic(
        5,
        &[("setpoint", "setpoint", "number")],
        &[("power", Some("toggle_power"), "boolean")],
    );
    assert_eq!(proposal(&thermostat).kind, EquipmentType::Thermostat);
    let shutter = synthetic(
        6,
        &[("position", "shutter_position", "number")],
        &[
            ON_OFF_ORDER,
            ("position", Some("set_shutter_position"), "number"),
        ],
    );
    assert_eq!(proposal(&shutter).kind, EquipmentType::Shutter);
}

#[test]
fn a_metering_plug_and_a_power_reading_are_never_proposed_as_a_meter_or_an_appliance() {
    // Spec 091: the meters and the appliance are picked by hand.
    let plug = synthetic(
        10,
        &[
            ON_OFF_DATA,
            ("power", "power", "number"),
            ("energy", "energy", "number"),
        ],
        &[ON_OFF_ORDER],
    );
    assert_eq!(proposal(&plug).kind, EquipmentType::Switch);
    // A device that only reads a power: no meter proposed either.
    let clamp = synthetic(
        11,
        &[("power", "power", "number"), ("energy", "energy", "number")],
        &[],
    );
    if let Some(p) = propose(&clamp) {
        assert!(
            !matches!(
                p.kind,
                EquipmentType::EnergyMeter
                    | EquipmentType::MainEnergyMeter
                    | EquipmentType::EnergyProductionMeter
                    | EquipmentType::Appliance
            ),
            "{:?}",
            p.kind
        );
    }
}

#[test]
fn recognition_never_proposes_a_vmc_whatever_the_device() {
    // Spec 094: a ventilation is picked by hand; an on/off relay stays a switch, a two-output
    // relay too, a sensor a sensor.
    let mut rig = Rig::new();
    let relay = rig.relay(3);
    assert_eq!(proposal(&held(&rig, &relay)).kind, EquipmentType::Switch);
    let sensor = rig.sensor(1);
    assert_eq!(proposal(&held(&rig, &sensor)).kind, EquipmentType::Sensor);
    let two_outputs = synthetic(
        9,
        &[
            ("state_l1", "on_off_state", "boolean"),
            ("state_l2", "on_off_state", "boolean"),
        ],
        &[
            ("state_l1", Some("toggle_power"), "boolean"),
            ("state_l2", Some("toggle_power"), "boolean"),
        ],
    );
    if let Some(p) = propose(&two_outputs) {
        assert_ne!(p.kind, EquipmentType::Vmc);
    }
    let contact = synthetic(8, &[("contact", "contact_door", "boolean")], &[]);
    if let Some(p) = propose(&contact) {
        assert_ne!(p.kind, EquipmentType::Vmc);
    }
}

// ---- Two-output relays (spec 093) ----

use solite_core::equipments::{Alias, RELAY_CHOICES, propose_all, propose_all_as};

const DUO_DATA: [(&str, &str, &str); 2] = [
    ("state_l1", "on_off_state", "boolean"),
    ("state_l2", "on_off_state", "boolean"),
];
const DUO_ORDERS: [(&str, Option<&str>, &str); 2] = [
    ("state_l1", Some("toggle_power"), "boolean"),
    ("state_l2", Some("toggle_power"), "boolean"),
];

fn id_of(device: &DeviceWithDetails, list: &str, key: &str) -> solite_core::devices::Id {
    if list == "data" {
        device.data.iter().find(|d| &*d.key == key).unwrap().id
    } else {
        device.orders.iter().find(|o| &*o.key == key).unwrap().id
    }
}

#[test]
fn a_duo_proposes_one_switch_per_output_each_bound_under_state() {
    let device = synthetic(40, &DUO_DATA, &DUO_ORDERS);
    let all = propose_all(&device);
    assert_eq!(all.len(), 2);
    for (p, (key, suffix)) in all.iter().zip([("state_l1", "L1"), ("state_l2", "L2")]) {
        assert_eq!(p.kind, EquipmentType::Switch);
        assert_eq!(p.suffix.as_deref(), Some(suffix));
        assert_eq!(
            p.data,
            vec![(id_of(&device, "data", key), Alias::new("state"))]
        );
        assert_eq!(
            p.orders,
            vec![(id_of(&device, "orders", key), Alias::new("state"))]
        );
    }
}

#[test]
fn a_device_with_one_on_off_order_gives_exactly_the_one_proposal_of_before() {
    let devices = [
        synthetic(41, &[ON_OFF_DATA], &[ON_OFF_ORDER]),
        synthetic(
            42,
            &[ON_OFF_DATA, ("brightness", "light_brightness", "number")],
            &[
                ON_OFF_ORDER,
                ("brightness", Some("set_brightness"), "number"),
            ],
        ),
        synthetic(43, &[("temperature", "temperature", "number")], &[]),
        synthetic(
            44,
            &[("position", "shutter_position", "number")],
            &[("position", Some("set_shutter_position"), "number")],
        ),
        synthetic(45, &[("action", "action", "text")], &[]),
        synthetic(46, &[("battery", "battery", "number")], &[]),
        // A plug: state, power and the counters.
        synthetic(
            47,
            &[ON_OFF_DATA, ("power", "power", "number")],
            &[ON_OFF_ORDER],
        ),
    ];
    for device in &devices {
        let all = propose_all(device);
        assert_eq!(
            all,
            propose(device).into_iter().collect::<Vec<_>>(),
            "{}",
            device.device.name
        );
        assert!(all.iter().all(|p| p.suffix.is_none()));
    }
}

#[test]
fn a_duo_with_a_brightness_is_proposed_once_as_the_forms_first_candidate() {
    let mut data = DUO_DATA.to_vec();
    data.push(("brightness", "light_brightness", "number"));
    let mut orders = DUO_ORDERS.to_vec();
    orders.push(("brightness", Some("set_brightness"), "number"));
    let device = synthetic(48, &data, &orders);
    let all = propose_all(&device);
    assert_eq!(all.len(), 1);
    let p = &all[0];
    assert_eq!(p.kind, EquipmentType::LightDimmable);
    assert!(p.suffix.is_none());
    assert_eq!(aliases(&p.data), ["state", "brightness"]);
    assert_eq!(aliases(&p.orders), ["state", "brightness"]);
    assert_eq!(p.data[0].0, id_of(&device, "data", "state_l1"));
    assert_eq!(p.orders[0].0, id_of(&device, "orders", "state_l1"));
    assert!(
        p.data
            .iter()
            .all(|(id, _)| *id != id_of(&device, "data", "state_l2")),
        "not the second output"
    );
}

#[test]
fn a_duo_with_a_colour_is_proposed_once_with_the_colour_orders_and_readings() {
    let mut data = DUO_DATA.to_vec();
    data.extend([
        ("brightness", "light_brightness", "number"),
        ("color_temp", "light_color_temp", "number"),
        ("color", "light_color", "json"),
    ]);
    let mut orders = DUO_ORDERS.to_vec();
    orders.extend([
        ("brightness", Some("set_brightness"), "number"),
        ("color_temp", Some("set_color_temp"), "number"),
        ("color", Some("set_color"), "json"),
    ]);
    let device = synthetic(49, &data, &orders);
    let all = propose_all(&device);
    assert_eq!(all.len(), 1);
    let p = &all[0];
    assert_eq!(p.kind, EquipmentType::LightColor);
    assert_eq!(
        aliases(&p.orders),
        ["state", "brightness", "color_temp", "color"]
    );
    assert_eq!(
        aliases(&p.data),
        ["state", "brightness", "color_temp", "color"]
    );
}

#[test]
fn each_other_relay_type_of_a_duo_binds_its_own_output() {
    // Spec 118: Sowel's `RELAY` after `switch`.
    assert_eq!(
        RELAY_CHOICES,
        [
            EquipmentType::LightOnoff,
            EquipmentType::Heater,
            EquipmentType::WaterHeater
        ]
    );
    let device = synthetic(50, &DUO_DATA, &DUO_ORDERS);
    for kind in RELAY_CHOICES {
        let all = propose_all_as(&device, kind);
        assert_eq!(all.len(), 2, "{kind:?}");
        for (p, key) in all.iter().zip(["state_l1", "state_l2"]) {
            assert_eq!(p.kind, kind);
            assert_eq!(
                p.data,
                vec![(id_of(&device, "data", key), Alias::new("state"))]
            );
            assert_eq!(
                p.orders,
                vec![(id_of(&device, "orders", key), Alias::new("state"))]
            );
        }
    }
}

#[test]
fn a_metering_plug_chosen_as_a_water_heater_binds_its_readings_too() {
    let plug = synthetic(
        51,
        &[
            ON_OFF_DATA,
            ("power", "power", "number"),
            ("energy", "energy", "number"),
        ],
        &[ON_OFF_ORDER],
    );
    let all = propose_all_as(&plug, EquipmentType::WaterHeater);
    assert_eq!(aliases(&all[0].data), ["state", "power", "energy"]);
    assert_eq!(aliases(&all[0].orders), ["state"]);
}
