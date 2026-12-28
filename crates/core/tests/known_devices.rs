//! The table of known models and Lumi's structure (spec 097): the table, the model's reading, the
//! battery-from-voltage rule and the Lumi reader.

use solite_core::devices::catalog::{data_for_cluster, data_for_zone_type, orders_for_cluster};
use solite_core::devices::known::{self, KNOWN, KnownSetup, Reading};
use solite_core::devices::{MAX_DATA, MAX_ORDERS};
use solite_core::radio::lumi;
use solite_core::radio::measures::{Measure, REMOTE_ACTION, Value};
use solite_core::radio::zcl::Action;

fn number(kind: &'static str, value: f64) -> Measure {
    Measure {
        kind,
        value: Value::Number(value),
        unit: "",
        device_value: None,
    }
}

fn flag(kind: &'static str, on: bool) -> Measure {
    Measure {
        kind,
        value: Value::Bool(on),
        unit: "",
        device_value: None,
    }
}

fn action(a: Action) -> Measure {
    Measure {
        kind: "action",
        value: Value::Action(a),
        unit: "",
        device_value: None,
    }
}

fn voltage_mv(mv: f64) -> Measure {
    Measure {
        kind: "voltage",
        value: Value::Number(mv / 1000.0),
        unit: "V",
        device_value: Some(mv),
    }
}

fn entry(model: &str) -> &'static known::Known {
    known::entry(known::find(model).expect("a known model")).unwrap()
}

/// The names of the `action` measures of a reading.
fn actions(measures: &[Measure]) -> Vec<String> {
    measures
        .iter()
        .filter_map(|m| match m.value {
            Value::Action(a) if m.kind == "action" => Some(a.name()),
            _ => None,
        })
        .collect()
}

fn lines(measures: &[Measure]) -> Vec<String> {
    measures.iter().map(|m| m.to_string()).collect()
}

// ---- The table ----

#[test]
fn find_gives_the_entry_of_each_of_the_twelve_ids_with_zigbee2mqtts_model() {
    let expected = [
        ("WB01", "SNZB-01"),
        ("WB-01", "SNZB-01"),
        ("SNZB-01", "SNZB-01"),
        ("lumi.weather", "WSDCGQ11LM"),
        ("lumi.sensor_magnet.aq2", "MCCGQ11LM"),
        ("lumi.sensor_motion.aq2", "RTCGQ11LM"),
        ("lumi.sensor_wleak.aq1", "SJCGQ11LM"),
        ("lumi.sensor_switch.aq2", "WXKG11LM"),
        ("lumi.remote.b1acn01", "WXKG11LM"),
        ("NHPB/UNIDIM/1", "WDE002960"),
        ("iTRV", "WV704R0A0902"),
        ("Shutter switch with neutral", "067776"),
    ];
    for (id, z2m) in expected {
        assert_eq!(entry(id).z2m, z2m, "{id}");
    }
    assert_eq!(KNOWN.len(), 9);
    assert_eq!(KNOWN.iter().map(|k| k.ids.len()).sum::<usize>(), 12);
}

#[test]
fn find_is_an_exact_match_and_gives_none_for_the_rest() {
    for model in ["lumi.Weather", "lumi.weather ", "TH01", "", "ITRV"] {
        assert_eq!(known::find(model), None, "{model:?}");
    }
}

#[test]
fn the_aqara_range_gives_67_100_0_0_100_percent() {
    let range = (2850, 3000);
    let got: Vec<f64> = [2950.0, 3100.0, 2800.0, 2850.0, 3000.0]
        .iter()
        .map(|mv| known::battery_percent(*mv, range))
        .collect();
    assert_eq!(got, vec![67.0, 100.0, 0.0, 0.0, 100.0]);
}

#[test]
fn the_wiser_range_gives_57_0_100_percent() {
    let range = (2500, 3200);
    let got: Vec<f64> = [2900.0, 2500.0, 3300.0]
        .iter()
        .map(|mv| known::battery_percent(*mv, range))
        .collect();
    assert_eq!(got, vec![57.0, 0.0, 100.0]);
}

#[test]
fn a_battery_range_drops_the_reported_percentage_keeps_the_voltage_and_adds_the_computed_one() {
    let aqara = entry("lumi.weather");
    let out = known::read(
        aqara,
        &[
            Measure {
                kind: "battery",
                value: Value::Number(80.0),
                unit: "%",
                device_value: None,
            },
            voltage_mv(2950.0),
        ],
        false,
    );
    assert_eq!(lines(&out), vec!["voltage 2.95 V", "battery 67 %"]);
    assert_eq!(out[0].device_value, Some(2950.0));
}

#[test]
fn the_ewelink_button_names_toggle_on_off_and_leaves_the_other_commands() {
    let button = entry("WB01");
    let out = known::read(
        button,
        &[
            action(Action::Toggle),
            action(Action::On),
            action(Action::Off),
            action(Action::StepUp),
        ],
        false,
    );
    assert_eq!(
        actions(&out),
        vec!["single", "double", "long", "brightness_step_up"]
    );
}

#[test]
fn the_door_sensors_on_off_is_its_contact_only_when_the_device_has_a_contact() {
    let door = entry("lumi.sensor_magnet.aq2");
    let out = known::read(door, &[flag("on_off_state", false)], true);
    assert_eq!(lines(&out), vec!["alarm false"]);
    let out = known::read(door, &[flag("on_off_state", true)], true);
    assert_eq!(lines(&out), vec!["alarm true"]);
    // A door sensor paired before keeps its `state`.
    let out = known::read(door, &[flag("on_off_state", true)], false);
    assert_eq!(lines(&out), vec!["on_off_state on"]);
}

#[test]
fn the_motion_sensor_ignores_no_motion_and_reads_lux_as_it_is_with_motion() {
    let pir = entry("lumi.sensor_motion.aq2");
    assert_eq!(
        lines(&known::read(pir, &[flag("motion", true)], false)),
        vec!["motion true"]
    );
    assert!(known::read(pir, &[flag("motion", false)], false).is_empty());
    let out = known::read(
        pir,
        &[number("luminosity", 1.0), number("luminosity_raw", 23.0)],
        false,
    );
    assert_eq!(lines(&out), vec!["luminosity 23 lx", "motion true"]);
}

#[test]
fn the_mini_switch_names_its_presses() {
    let switch = entry("lumi.sensor_switch.aq2");
    let read = |measures: &[Measure]| actions(&known::read(switch, measures, false));
    assert_eq!(read(&[flag("on_off_state", true)]), vec!["single"]);
    assert!(read(&[flag("on_off_state", false)]).is_empty());
    for (count, name) in [
        (1.0, "single"),
        (2.0, "double"),
        (3.0, "triple"),
        (4.0, "quadruple"),
    ] {
        assert_eq!(read(&[number("clicks", count)]), vec![name]);
    }
    assert!(read(&[number("clicks", 0.0)]).is_empty());
    assert!(read(&[number("clicks", 5.0)]).is_empty());
    for (value, name) in [
        (0.0, "hold"),
        (1.0, "single"),
        (2.0, "double"),
        (3.0, "triple"),
        (255.0, "release"),
    ] {
        assert_eq!(read(&[number("multistate", value)]), vec![name]);
    }
    assert!(read(&[number("multistate", 4.0)]).is_empty());
}

#[test]
fn every_entrys_given_data_and_orders_fit_their_bounds_and_every_id_is_clean() {
    for entry in &KNOWN {
        let mut data: Vec<&str> = Vec::new();
        let mut orders: Vec<&str> = Vec::new();
        for cluster in entry.given {
            data.extend(data_for_cluster(*cluster).iter().map(|d| d.key));
            orders.extend(orders_for_cluster(*cluster).iter().map(|o| o.key));
        }
        if let Some(zone) = entry.zone {
            data.extend(data_for_zone_type(zone).iter().map(|d| d.key));
        }
        data.sort_unstable();
        data.dedup();
        assert!(data.len() <= 5, "{}: {data:?}", entry.z2m);
        assert!(data.len() <= MAX_DATA);
        assert!(orders.len() <= 2, "{}: {orders:?}", entry.z2m);
        assert!(orders.len() <= MAX_ORDERS);
        for id in entry.ids {
            assert!(id.chars().count() <= 32, "{id}");
            assert!(!id.contains('\0'), "{id}");
            assert_eq!(*id, id.trim_matches(' '), "{id}");
        }
        // The remote's `action` is known to the catalog.
        if entry.given.contains(&REMOTE_ACTION) {
            assert!(!data_for_cluster(REMOTE_ACTION).is_empty());
        }
    }
    assert_eq!(entry("lumi.sensor_motion.aq2").reading, Reading::LumiMotion);
    assert_eq!(
        entry("Shutter switch with neutral").setup,
        KnownSetup::Code {
            cluster: 0x0102,
            code: 0x1021
        }
    );
}

// ---- Lumi's structure ----

/// The `lumi.weather` of the test plan: 2950 mV, 21.50 °C, 50.00 %, 1011.96 hPa.
const WEATHER: [u8; 31] = [
    0x1C, 0x5F, 0x11, 0x01, 0x0A, 0x01, 0xFF, 0x42, 0x16, 0x01, 0x21, 0x86, 0x0B, 0x64, 0x29, 0x66,
    0x08, 0x65, 0x21, 0x88, 0x13, 0x66, 0x2B, 0x4C, 0x8B, 0x01, 0x00, 0x0A, 0x21, 0x00, 0x00,
];

fn report(control: &[u8], attribute: u16, data_type: u8, structure: &[u8]) -> Vec<u8> {
    let mut frame = control.to_vec();
    frame.push(0x01); // the transaction number
    frame.push(0x0A);
    frame.extend_from_slice(&attribute.to_le_bytes());
    frame.push(data_type);
    frame.push(structure.len() as u8);
    frame.extend_from_slice(structure);
    frame
}

const STRUCTURE: [u8; 22] = [
    0x01, 0x21, 0x86, 0x0B, 0x64, 0x29, 0x66, 0x08, 0x65, 0x21, 0x88, 0x13, 0x66, 0x2B, 0x4C, 0x8B,
    0x01, 0x00, 0x0A, 0x21, 0x00, 0x00,
];

fn voltage(measures: &[Measure]) -> Option<f64> {
    assert!(measures.len() <= 1, "{measures:?}");
    measures.first().map(|m| {
        assert_eq!(m.kind, "voltage");
        assert_eq!(m.unit, "V");
        m.device_value.unwrap()
    })
}

#[test]
fn the_lumi_weather_frame_gives_one_voltage_with_its_millivolts() {
    let measures = lumi::measures(0x0000, &WEATHER);
    assert_eq!(lines(&measures), vec!["voltage 2.95 V"]);
    assert_eq!(measures[0].device_value, Some(2950.0));
}

#[test]
fn the_same_structure_without_a_manufacturer_code_gives_the_same_measure() {
    let frame = report(&[0x18], 0xFF01, 0x42, &STRUCTURE);
    assert_eq!(voltage(&lumi::measures(0x0000, &frame)), Some(2950.0));
}

#[test]
fn cluster_0xfcc0_and_basic_attribute_0x00f7_give_the_voltage_too() {
    let fcc0 = report(&[0x1C, 0x5F, 0x11], 0x00F7, 0x41, &STRUCTURE);
    assert_eq!(voltage(&lumi::measures(0xFCC0, &fcc0)), Some(2950.0));
    assert_eq!(voltage(&lumi::measures(0x0000, &fcc0)), Some(2950.0));
    // The attribute of Basic is not read on another cluster.
    assert_eq!(voltage(&lumi::measures(0x0006, &fcc0)), None);
}

#[test]
fn another_manufacturers_code_gives_no_measure() {
    for code in [[0x21, 0x10], [0x5E, 0x10]] {
        let frame = report(&[0x1C, code[0], code[1]], 0xFF01, 0x42, &STRUCTURE);
        assert!(lumi::measures(0x0000, &frame).is_empty());
    }
}

#[test]
fn a_structure_that_is_short_or_odd_gives_what_was_read_before_and_never_panics() {
    // No tag 0x01.
    let no_voltage = [0x04, 0x21, 0xA8, 0x43, 0x05, 0x21, 0x0C, 0x00];
    assert_eq!(
        voltage(&lumi::measures(
            0x0000,
            &report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &no_voltage)
        )),
        None
    );
    // Tag 0x01 after a tag of a type of unknown size (0x48).
    let after_unknown = [0x04, 0x48, 0x00, 0x00, 0x01, 0x21, 0x86, 0x0B];
    assert_eq!(
        voltage(&lumi::measures(
            0x0000,
            &report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &after_unknown)
        )),
        None
    );
    // Cut in the middle of a value after the voltage: the voltage counts.
    let cut_after = [0x01, 0x21, 0x86, 0x0B, 0x04, 0x21, 0xA8];
    assert_eq!(
        voltage(&lumi::measures(
            0x0000,
            &report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &cut_after)
        )),
        Some(2950.0)
    );
    // Cut in the middle of the voltage itself: nothing.
    let cut_in = [0x01, 0x21, 0x86];
    assert_eq!(
        voltage(&lumi::measures(
            0x0000,
            &report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &cut_in)
        )),
        None
    );
    // A length byte past the frame.
    let mut frame = WEATHER.to_vec();
    frame[8] = 0x60;
    assert!(lumi::measures(0x0000, &frame).is_empty());
    // Every prefix of a valid frame: no panic.
    for end in 0..WEATHER.len() {
        let _ = lumi::measures(0x0000, &WEATHER[..end]);
    }
}

#[test]
fn a_voltage_of_zero_or_above_5000_mv_gives_no_measure() {
    for mv in [0u16, 5001] {
        let [low, high] = mv.to_le_bytes();
        let structure = [0x01, 0x21, low, high];
        let frame = report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &structure);
        assert!(lumi::measures(0x0000, &frame).is_empty(), "{mv}");
    }
    let [low, high] = 5000u16.to_le_bytes();
    let frame = report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &[0x01, 0x21, low, high]);
    assert_eq!(voltage(&lumi::measures(0x0000, &frame)), Some(5000.0));
}

#[test]
fn a_basic_report_of_another_attribute_gives_no_measure() {
    // The model (0x0005), a character string that holds bytes that look like a structure.
    let frame = report(&[0x18], 0x0005, 0x42, &STRUCTURE);
    assert!(lumi::measures(0x0000, &frame).is_empty());
}

#[test]
fn a_structure_of_unknown_tags_of_known_types_is_walked_whole_without_a_measure() {
    let structure = [
        0x04, 0x21, 0xA8, 0x43, // uint16
        0x05, 0x21, 0x0C, 0x00, // uint16
        0x06, 0x24, 0x01, 0x00, 0x00, 0x00, 0x00, // uint40
        0x0A, 0x21, 0x00, 0x00, // uint16
        0x64, 0x29, 0x66, 0x08, // int16
    ];
    let frame = report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &structure);
    assert!(lumi::measures(0x0000, &frame).is_empty());
    // And the same walk finds a voltage placed after them.
    let mut with_voltage = structure.to_vec();
    with_voltage.extend_from_slice(&[0x01, 0x21, 0x86, 0x0B]);
    let frame = report(&[0x1C, 0x5F, 0x11], 0xFF01, 0x42, &with_voltage);
    assert_eq!(voltage(&lumi::measures(0x0000, &frame)), Some(2950.0));
}
