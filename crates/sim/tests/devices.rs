//! The simulated devices joining, played by a scenario against the core's radio.

mod support;
use std::collections::HashSet;

use support::{ONE_SENSOR, identified, joined, measure_lines, sim};

const THREE: &str = r#"{
  "devices": [
    { "id": "th", "kind": "temperature-humidity", "eui64": "00124B0000000001" },
    { "id": "pir", "kind": "motion", "eui64": "00124B0000000002" },
    { "id": "relay", "kind": "relay", "eui64": "00124B0000000003" }
  ],
  "events": [
    { "at": "2s", "device": "th", "do": "join" },
    { "at": "2s", "device": "pir", "do": "join" },
    { "at": "2s", "device": "relay", "do": "join" }
  ]
}"#;

#[test]
fn a_join_before_pairing_opens_waits_and_happens_when_it_opens() {
    let mut s = sim(ONE_SENSOR, None, 1);
    s.start().unwrap();
    // The join is due at 2 s; pairing is closed: nothing joins in 10 s.
    let early = s.poll_for(10_000);
    assert!(joined(&early).is_empty());
    assert!(!s.ncp.borrow().pairing_open());
    // Pairing opens: the device joins at once.
    let events = s.pair(30);
    assert_eq!(joined(&events).len(), 1);
    assert_eq!(joined(&events)[0].0, "00124B0012345678");
    assert_eq!(
        identified(&events),
        vec![(Some("eWeLink".to_string()), Some("TH01".to_string()))]
    );
}

#[test]
fn a_join_after_the_window_closed_waits_for_the_second_window() {
    let json = ONE_SENSOR.replace("\"2s\"", "\"10s\"");
    let mut s = sim(&json, None, 1);
    s.start().unwrap();
    // First window: 3 s, over before the join is due.
    let first = s.pair(3);
    assert!(joined(&first).is_empty());
    let late = s.poll_for(20_000);
    assert!(joined(&late).is_empty(), "the window is closed");
    // Second window: the device joins in it.
    let second = s.pair(30);
    assert_eq!(joined(&second).len(), 1);
}

#[test]
fn three_devices_joining_at_once_get_three_addresses_and_three_interviews() {
    let mut s = sim(THREE, None, 1);
    s.start().unwrap();
    let events = s.pair(30);
    let joins = joined(&events);
    assert_eq!(joins.len(), 3);
    let addresses: HashSet<u16> = joins.iter().map(|(_, nwk)| *nwk).collect();
    assert_eq!(addresses.len(), 3, "distinct network addresses: {joins:?}");
    let mut identities = identified(&events);
    identities.sort();
    let text = |m: &str, n: &str| (Some(m.to_string()), Some(n.to_string()));
    assert_eq!(
        identities,
        vec![
            text("SONOFF", "ZBMINIR2"),
            text("eWeLink", "MS01"),
            text("eWeLink", "TH01"),
        ]
    );
}

#[test]
fn the_default_identity_can_be_overridden_by_the_scenario() {
    let json = ONE_SENSOR.replace(
        r#""kind": "temperature-humidity","#,
        r#""kind": "temperature-humidity", "manufacturer": "Acme", "model": "T-1","#,
    );
    let mut s = sim(&json, None, 1);
    s.start().unwrap();
    let events = s.pair(30);
    assert_eq!(
        identified(&events),
        vec![(Some("Acme".to_string()), Some("T-1".to_string()))]
    );
}

#[test]
fn an_event_at_40_seconds_at_speed_10_is_played_at_4_seconds_of_clock_time() {
    let mut s = sim(ONE_SENSOR, None, 10);
    s.start().unwrap();
    s.radio.permit_join(200).unwrap();
    // The device joins at 0.2 s and is set up at once; the report is due at 4 s, not before.
    let before = s.poll_for(3_500u64.saturating_sub(s.clock.get()));
    assert!(measure_lines(&before).is_empty(), "{before:?}");
    let after = s.poll_for(1_500);
    assert_eq!(
        measure_lines(&after)[..2],
        [
            "0x00124B0012345678 temperature 19.52 °C".to_string(),
            "0x00124B0012345678 humidity 54.1 %".to_string()
        ]
    );
    assert!(s.clock.get() >= 4_000);
}

const PIR: &str = r#"{
  "devices": [ { "id": "pir", "kind": "motion", "eui64": "00124B0000000002" } ],
  "events": [
    { "at": "2s", "device": "pir", "do": "join" },
    { "at": "20s", "device": "pir", "do": "report", "motion": true }
  ]
}"#;

/// The IAS zone messages the host sent, as (command kind, ...): reads, writes, responses.
fn zone_commands(s: &support::Sim) -> Vec<&'static str> {
    s.ncp
        .borrow()
        .sent
        .iter()
        .filter(|m| m.profile == 0x0104 && m.cluster == 0x0500)
        .map(|m| match (m.message[0] & 0x03, m.message[2]) {
            (0, 0x00) => "read",
            (0, 0x02) => "write",
            (1, 0x00) => "response",
            _ => "other",
        })
        .collect()
}

#[test]
fn a_motion_sensor_sends_its_notifications_once_enrolled_and_none_before() {
    // Enrolled by the host's pairing: the motion of the scenario reaches it.
    let mut s = sim(PIR, None, 1);
    s.start().unwrap();
    let events = s.pair(30);
    assert_eq!(
        measure_lines(&events),
        vec![
            "0x00124B0000000002 alarm true".to_string(),
            "0x00124B0000000002 tamper false".to_string()
        ]
    );
    assert_eq!(zone_commands(&s)[..3], ["read", "write", "response"]);

    // A sensor that never reads as enrolled still got the response, but the scenario's
    // motion is not sent by a device that is not enrolled: a device never given the CIE
    // address stays silent.
    let mut silent = sim(PIR, None, 1);
    silent.start().unwrap();
    silent.ncp.borrow_mut().devices[0].zone_stays_unenrolled = true;
    let events = silent.pair(30);
    assert!(
        measure_lines(&events).is_empty(),
        "{:?}",
        measure_lines(&events)
    );
}

#[test]
fn a_second_pairing_finds_the_sensor_enrolled_with_our_address_and_writes_nothing() {
    let dir = support::scratch();
    let file = dir.join("sim-pir.json");
    let mut first = sim(PIR, Some(&file), 1);
    first.start().unwrap();
    first.pair(10);
    assert_eq!(zone_commands(&first)[..3], ["read", "write", "response"]);
    drop(first);

    // A fresh program on the same memory: the sensor announces itself again.
    let mut second = sim(PIR, Some(&file), 1);
    second.start().unwrap();
    let wire = solite_sim::devices::wire([0x00, 0x12, 0x4B, 0x00, 0x00, 0x00, 0x00, 0x02]);
    let mut announce = vec![0x01, 0x00, 0x20];
    announce.extend_from_slice(&wire);
    announce.push(0x80);
    second
        .ncp
        .borrow_mut()
        .inject(0x2000, 0x0000, 0x0013, 0, &announce);
    let events = second.pair(10);
    assert_eq!(
        zone_commands(&second),
        ["read"],
        "the CIE address read back is ours"
    );
    let outcome = events.iter().find_map(|e| match e {
        solite_core::radio::PairingEvent::ReportingConfigured { enrollment, .. } => *enrollment,
        _ => None,
    });
    assert_eq!(
        outcome.map(|e| e.outcome),
        Some(solite_core::radio::EnrollmentOutcome::Enrolled)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

const BULB: &str = r#"{
  "devices": [ { "id": "bulb", "kind": "color-light", "eui64": "00124B0000000004" } ],
  "events": [
    { "at": "2s", "device": "bulb", "do": "join" },
    { "at": "20s", "device": "bulb", "do": "report", "color_temp": 370 },
    { "at": "25s", "device": "bulb", "do": "report", "color": { "x": 0.3127, "y": 0.329 } }
  ]
}"#;

#[test]
fn a_color_light_is_a_test_clr01_mains_device_with_the_seven_clusters() {
    let mut s = sim(BULB, None, 1);
    s.start().unwrap();
    {
        let ncp = s.ncp.borrow();
        assert_eq!(
            ncp.devices[0].input_clusters,
            vec![0x0000, 0x0003, 0x0004, 0x0005, 0x0006, 0x0008, 0x0300]
        );
        assert_eq!(ncp.devices[0].capability, 0x8C, "mains powered");
        assert!(ncp.devices[0].sleepy_ms.is_none());
    }
    let events = s.pair(30);
    assert_eq!(
        identified(&events),
        vec![(Some("TEST".to_string()), Some("CLR01".to_string()))]
    );
}

#[test]
fn a_color_light_scenario_plays_the_colour_temperature_and_the_colour_once_reporting_is_set_up() {
    let mut s = sim(BULB, None, 1);
    s.start().unwrap();
    let events = s.pair(40);
    assert_eq!(
        measure_lines(&events),
        vec![
            "0x00124B0000000004 light_color_temp 370 mired".to_string(),
            "0x00124B0000000004 color_x 0.3127".to_string(),
            "0x00124B0000000004 color_y 0.329".to_string(),
        ]
    );
}

#[test]
fn the_shipped_color_light_scenario_shows_its_reporting_and_its_colour() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/color-light.json"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut s = sim(&text, None, 1);
    s.start().unwrap();
    let events = s.pair(40);
    let lines = measure_lines(&events);
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("light_color_temp 370 mired")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.ends_with("color_x 0.3127")),
        "{lines:?}"
    );
}

#[test]
fn a_plug_is_a_test_plg01_mains_device_with_the_electrical_clusters() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/plug.json"
    ))
    .unwrap();
    let mut s = sim(&text, None, 1);
    s.start().unwrap();
    {
        let ncp = s.ncp.borrow();
        assert!(ncp.devices[0].input_clusters.contains(&0x0B04));
        assert!(ncp.devices[0].input_clusters.contains(&0x0702));
        assert_eq!(ncp.devices[0].capability, 0x8C, "mains powered");
    }
    let events = s.pair(30);
    assert_eq!(
        identified(&events),
        vec![(Some("TEST".to_string()), Some("PLG01".to_string()))]
    );
}

#[test]
fn the_shipped_plug_scenario_gives_power_current_voltage_and_the_counter_with_the_scale_applied() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/plug.json"
    ))
    .unwrap();
    let mut s = sim(&text, None, 1);
    s.start().unwrap();
    let events = s.pair(150);
    let lines = measure_lines(&events);
    let has = |end: &str| lines.iter().any(|l| l.ends_with(end));
    // 1205 tenths of a watt, 520 mA, 12340 Wh.
    assert!(has("power 121 W"), "{lines:?}");
    assert!(has("current 0.52 A"), "{lines:?}");
    assert!(has("energy_total 12.34 kWh"), "{lines:?}");
    // Spec 090: RMSVoltage 2304 with the divisor 10 the scale read answered, PowerFactor 98.
    assert!(has("mains_voltage 230.4 V"), "{lines:?}");
    assert!(has("power_factor 0.98"), "{lines:?}");
    assert!(has("power 1150 W"), "{lines:?}");
    assert!(has("current 5.02 A"), "{lines:?}");
}

#[test]
fn the_annex_types_scenario_has_a_contact_sensor_that_enrols_and_reports_open_and_closed() {
    // Spec 091: a contact sensor (IAS zone of type 0x0015) for the gate's demo.
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/annex-types.json"
    ))
    .unwrap();
    let mut s = sim(&text, None, 2);
    s.start().unwrap();
    {
        let ncp = s.ncp.borrow();
        let contact = ncp
            .devices
            .iter()
            .find(|d| d.kind == solite_sim::Kind::Contact)
            .expect("a contact sensor");
        assert_eq!(contact.zone_type, Some(0x0015));
        assert!(contact.input_clusters.contains(&0x0500));
    }
    let events = s.pair(200);
    assert!(
        identified(&events).contains(&(Some("eWeLink".to_string()), Some("CS01".to_string()))),
        "{:?}",
        identified(&events)
    );
    let lines = measure_lines(&events);
    // It closes at 40 s, opens at 3 min and closes again at 5 min: three alarm notifications.
    let alarms = lines.iter().filter(|l| l.contains("alarm")).count();
    assert_eq!(alarms, 3, "{lines:?}");
}

// ---- Two-output relays (spec 093) ----

use solite_core::radio::zcl::Command;
use solite_core::radio::{CommandTarget, PairingEvent};

const DUO_SCENARIO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scenarios/relay-duo.json"
);
const DUO_EUI: [u8; 8] = [0x00, 0x12, 0x4B, 0x00, 0xD0, 0x10, 0x20, 0x40];

fn duo_sim() -> support::Sim {
    let text = std::fs::read_to_string(DUO_SCENARIO).unwrap();
    sim(&text, None, 1)
}

/// The `ReportingConfigured` of the events as (outputs, failed outputs).
fn outputs(events: &[PairingEvent]) -> Vec<(Vec<u8>, Vec<u8>)> {
    events
        .iter()
        .filter_map(|e| match e {
            PairingEvent::ReportingConfigured {
                outputs,
                failed_outputs,
                ..
            } => Some((outputs.clone(), failed_outputs.clone())),
            _ => None,
        })
        .collect()
}

/// The endpoints the host asked the descriptor of.
fn asked(s: &support::Sim) -> Vec<u8> {
    s.ncp
        .borrow()
        .sent
        .iter()
        .filter(|m| m.profile == 0x0000 && m.cluster == 0x0004)
        .map(|m| m.message[3])
        .collect()
}

#[test]
fn a_relay_duo_answers_the_descriptor_of_endpoints_1_and_2_and_refuses_endpoint_3_with_0x82() {
    let mut s = duo_sim();
    s.start().unwrap();
    {
        let mut ncp = s.ncp.borrow_mut();
        // It lists an endpoint it does not have: the host asks, and is answered with 0x82.
        ncp.devices[0].endpoints = Some(vec![1, 2, 3]);
    }
    let events = s.pair(30);
    assert_eq!(
        identified(&events),
        vec![(Some("SONOFF".to_string()), Some("MINI-ZB2GS".to_string()))]
    );
    assert_eq!(asked(&s), vec![1, 2, 3]);
    // Endpoints 1 and 2 answered with their clusters (both outputs); 3 gave nothing.
    assert_eq!(outputs(&events), vec![(vec![1, 2], vec![])]);
    let line = events
        .iter()
        .map(PairingEvent::line)
        .find(|l| l.starts_with("reporting:"))
        .unwrap();
    assert_eq!(line, "reporting: 0x00124B00D0102040 on/off l1, on/off l2");
}

#[test]
fn a_relay_without_extra_endpoints_answers_any_endpoint_with_its_clusters_as_before() {
    let json = r#"{
      "devices": [ { "id": "r", "kind": "relay", "eui64": "00124B0000000003" } ],
      "events": [ { "at": "2s", "device": "r", "do": "join" } ]
    }"#;
    let mut s = sim(json, None, 1);
    s.start().unwrap();
    s.ncp.borrow_mut().devices[0].endpoints = Some(vec![1, 3]);
    let events = s.pair(30);
    // No `0x82`: endpoint 3 is answered with the relay's clusters, so it is an output too.
    assert_eq!(asked(&s), vec![1, 3]);
    assert_eq!(outputs(&events), vec![(vec![1, 3], vec![])]);
}

#[test]
fn an_extra_endpoint_that_is_silent_never_answers_and_one_that_refuses_the_bind_refuses_it_alone() {
    let mut s = duo_sim();
    s.start().unwrap();
    s.ncp.borrow_mut().devices[0].extra_endpoints[0].silent = true;
    let events = s.pair(60);
    assert_eq!(asked(&s), vec![1, 2, 2], "asked twice, no answer");
    assert_eq!(outputs(&events), vec![(vec![], vec![])]);

    let mut s = duo_sim();
    s.start().unwrap();
    s.ncp.borrow_mut().devices[0].extra_endpoints[0].bind_refused = vec![0x0006];
    let events = s.pair(60);
    // The first run, then the retry the scenario's first report wakes (refused again).
    assert_eq!(
        outputs(&events),
        vec![(vec![1], vec![2]), (vec![], vec![2])]
    );
    // Endpoint 1's bind was answered, endpoint 2's refused: one configure only.
    let configures = s
        .ncp
        .borrow()
        .sent
        .iter()
        .filter(|m| m.profile == 0x0104 && m.cluster == 0x0006 && m.message[2] == 0x06)
        .count();
    assert_eq!(configures, 1);
}

#[test]
fn an_on_to_endpoint_2_switches_that_output_only_and_answers_and_reports_from_endpoint_2() {
    let mut s = duo_sim();
    s.start().unwrap();
    s.pair(10);
    let target = |endpoint| CommandTarget {
        eui64: DUO_EUI,
        nwk: None,
        endpoint,
    };
    s.radio
        .send_command(target(2), Command::On, 12_000)
        .unwrap();
    let mut events = Vec::new();
    for _ in 0..3 {
        events.extend(s.poll_for(300));
    }
    let shown = support::measures(&events);
    assert!(!shown.is_empty());
    assert!(shown.iter().all(|m| m.endpoint == 2), "{shown:?}");
    assert!(
        support::measure_lines(&events)
            .iter()
            .all(|l| l.ends_with("on_off_state on"))
    );
    // The first output is untouched: a toggle of it makes it on, a toggle of the second off.
    s.radio
        .send_command(target(1), Command::Toggle, 12_000)
        .unwrap();
    let first = s.poll_for(500);
    assert!(
        support::measure_lines(&first)
            .iter()
            .all(|l| l.ends_with("on_off_state on"))
    );
    assert!(support::measures(&first).iter().all(|m| m.endpoint == 1));
    s.radio
        .send_command(target(2), Command::Toggle, 12_000)
        .unwrap();
    let second = s.poll_for(500);
    assert!(
        support::measure_lines(&second)
            .iter()
            .all(|l| l.ends_with("on_off_state off"))
    );
    assert!(support::measures(&second).iter().all(|m| m.endpoint == 2));
}

#[test]
fn the_shipped_relay_duo_scenario_reports_output_1_on_then_output_2_off_from_their_endpoints() {
    let mut s = duo_sim();
    s.start().unwrap();
    let events = s.pair(60);
    let lines = support::measure_lines(&events);
    assert_eq!(
        lines,
        vec![
            "0x00124B00D0102040 on_off_state on".to_string(),
            "0x00124B00D0102040 on_off_state off".to_string()
        ]
    );
    let endpoints: Vec<u8> = support::measures(&events)
        .iter()
        .map(|m| m.endpoint)
        .collect();
    assert_eq!(endpoints, vec![1, 2]);
}

// ---- The kinds of spec 097 ----

/// One device of this kind (and the extra device fields), joined at 2 s, then these events
/// (each `at` after the setup). The events of pairing and of the reports, and the simulator.
fn brand(
    kind: &str,
    extra: &str,
    events: &str,
) -> (support::Sim, Vec<solite_core::radio::PairingEvent>) {
    let json = format!(
        r#"{{ "devices": [ {{ "id": "d", "kind": "{kind}", "eui64": "00124B0000000009" {extra} }} ],
             "events": [ {{ "at": "2s", "device": "d", "do": "join" }}, {events} ] }}"#
    );
    let mut s = sim(&json, None, 1);
    s.start().unwrap();
    let mut events = s.pair(30);
    events.extend(s.poll_for(60_000));
    (s, events)
}

#[test]
fn an_aqara_weather_sensor_reports_by_itself_and_its_battery_is_the_lumi_structure() {
    let (s, events) = brand(
        "lumi-weather",
        "",
        r#"{ "at": "40s", "device": "d", "do": "report", "temperature": 21.5, "humidity": 50.0,
             "pressure": 1012, "battery": 2950 }"#,
    );
    assert_eq!(
        identified(&events),
        vec![(Some("LUMI".to_string()), Some("lumi.weather".to_string()))]
    );
    assert_eq!(
        measure_lines(&events),
        vec![
            "0x00124B0000000009 temperature 21.5 °C",
            "0x00124B0000000009 humidity 50 %",
            "0x00124B0000000009 voltage 2.95 V",
            "0x00124B0000000009 pressure 1012 hPa",
        ]
    );
    // The host sent it neither a Bind nor a Configure Reporting.
    assert_eq!(s.ncp.borrow().devices[0].setup_requests(), (0, 0));
}

#[test]
fn an_aqara_door_sensors_contact_is_an_on_off_report_0_closed_1_open() {
    let (_s, events) = brand(
        "lumi-contact",
        "",
        r#"{ "at": "40s", "device": "d", "do": "report", "contact": true },
           { "at": "41s", "device": "d", "do": "report", "contact": false, "battery": 2900 }"#,
    );
    assert_eq!(
        measure_lines(&events),
        vec![
            "0x00124B0000000009 on_off_state off",
            "0x00124B0000000009 voltage 2.9 V",
            "0x00124B0000000009 on_off_state on",
        ]
    );
}

#[test]
fn an_aqara_motion_sensor_reports_the_occupied_bit_and_the_raw_lux_never_no_motion() {
    let (_s, events) = brand(
        "lumi-motion",
        "",
        r#"{ "at": "40s", "device": "d", "do": "report", "motion": true, "illuminance": 150,
             "battery": 3000 }"#,
    );
    assert_eq!(
        measure_lines(&events),
        vec![
            "0x00124B0000000009 voltage 3 V",
            "0x00124B0000000009 motion true",
            // The ZCL's logarithm of 150: the model's reading takes the raw value instead.
            "0x00124B0000000009 luminosity 1 lx",
        ]
    );
}

#[test]
fn an_aqara_leak_sensor_is_enrolled_and_sends_a_zone_notification() {
    let (s, events) = brand(
        "lumi-leak",
        "",
        r#"{ "at": "40s", "device": "d", "do": "report", "water_leak": true, "battery": 2900 }"#,
    );
    assert!(events.iter().any(|e| {
        e.line()
            .ends_with("none (the device reports by itself), enrolled (water leak)")
    }));
    assert_eq!(
        measure_lines(&events),
        vec![
            "0x00124B0000000009 voltage 2.9 V",
            "0x00124B0000000009 alarm true",
            "0x00124B0000000009 tamper false",
        ]
    );
    assert_eq!(s.ncp.borrow().devices[0].setup_requests(), (0, 0));
}

#[test]
fn an_aqara_mini_switch_sends_on_off_for_the_aq2_and_multistate_for_the_b1acn01() {
    let press = |name: &str| {
        format!(r#"{{ "at": "40s", "device": "d", "do": "report", "action": "{name}" }}"#)
    };
    let (_s, events) = brand("lumi-button", "", &press("single"));
    assert_eq!(
        measure_lines(&events),
        vec!["0x00124B0000000009 on_off_state on"]
    );
    // A click count and a multistate value are the radio's hidden kinds: nothing shown.
    let (_s, events) = brand("lumi-button", "", &press("double"));
    assert!(measure_lines(&events).is_empty());
    assert_eq!(support::measures(&events)[0].measures[0].kind, "clicks");
    let (_s, events) = brand(
        "lumi-button",
        r#", "model": "lumi.remote.b1acn01""#,
        &press("hold"),
    );
    assert_eq!(support::measures(&events)[0].measures[0].kind, "multistate");
}

#[test]
fn a_radiator_valve_refuses_the_battery_percentage_and_reports_its_voltage_in_100_mv() {
    let (_s, events) = brand(
        "radiator-valve",
        "",
        r#"{ "at": "40s", "device": "d", "do": "report", "temperature": 19.5, "setpoint": 20.0,
             "battery": 2900 }"#,
    );
    assert!(
        events
            .iter()
            .any(|e| e.line().ends_with("battery, thermostat"))
    );
    assert_eq!(
        measure_lines(&events),
        vec![
            "0x00124B0000000009 local_temperature 19.5 °C",
            "0x00124B0000000009 setpoint 20 °C",
            "0x00124B0000000009 voltage 2.9 V",
        ]
    );
}

#[test]
fn the_odace_dimmer_answers_on_endpoint_3_and_the_legrand_shutter_needs_its_code() {
    let (_s, events) = brand(
        "odace-dimmer",
        "",
        r#"{ "at": "40s", "device": "d", "do": "report", "on_off_state": "on" }"#,
    );
    assert!(
        events
            .iter()
            .any(|e| e.line().ends_with("on_off_state, light_brightness"))
    );
    let on_endpoint_3 = support::measures(&events)
        .iter()
        .any(|m| m.endpoint == 3 && m.lines()[0].ends_with("on_off_state on"));
    assert!(on_endpoint_3, "{events:?}");
    let (_s, events) = brand(
        "legrand-shutter",
        "",
        r#"{ "at": "40s", "device": "d", "do": "report", "position": 60 }"#,
    );
    assert!(
        events
            .iter()
            .any(|e| e.line().ends_with("shutter_position"))
    );
    assert_eq!(
        measure_lines(&events),
        vec!["0x00124B0000000009 shutter_position 60 %"]
    );
}
