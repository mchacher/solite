//! The proposals after a pairing (spec 063): the equipment a device suggests, and the recipes
//! that fit a room. The matching rules themselves are unit-tested beside them
//! (`home/proposals.rs`); here the routes.

mod support;

use serde_json::json;
use support::*;

const GHOST: &str = "11111111-2222-4333-8444-555555555555";

#[test]
fn a_relay_proposes_a_switch_with_the_other_types_to_choose() {
    let mut rig = Rig::new();
    let relay = rig.relay(0x31);
    let (status, body) = rig.get(&format!("/api/v1/devices/{relay}/equipment-proposal"));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["type"], "switch");
    let others: Vec<&str> = body["otherTypes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["type"].as_str().unwrap())
        .collect();
    assert_eq!(others, ["light_onoff", "heater", "water_heater"]);
    for other in body["otherTypes"].as_array().unwrap() {
        assert_eq!(other["orderBindings"], body["orderBindings"]);
        assert_eq!(other["dataBindings"], body["dataBindings"]);
    }
    assert!(!body["name"].as_str().unwrap().is_empty());
    assert!(!body["dataBindings"].as_array().unwrap().is_empty());
    assert!(!body["orderBindings"].as_array().unwrap().is_empty());
    let first = &body["dataBindings"][0];
    assert!(first["deviceDataId"].is_string() && first["alias"].is_string());
}

#[test]
fn a_motion_sensor_proposes_a_sensor() {
    let mut rig = Rig::new();
    let sensor = rig.motion_sensor(0x32);
    let (status, body) = rig.get(&format!("/api/v1/devices/{sensor}/equipment-proposal"));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["type"], "sensor");
    assert!(body.get("otherTypes").is_none(), "{body}");
}

#[test]
fn an_unknown_device_is_404_and_the_route_takes_only_get() {
    let mut rig = Rig::new();
    let relay = rig.relay(0x33);
    let (status, _) = rig.get(&format!("/api/v1/devices/{GHOST}/equipment-proposal"));
    assert_eq!(status, 404);
    let (status, _) = rig.post(
        &format!("/api/v1/devices/{relay}/equipment-proposal"),
        json!({}),
    );
    assert_eq!(status, 405);
}

#[test]
fn a_catalogue_that_is_empty_proposes_no_recipe_and_an_unknown_zone_is_404() {
    let mut rig = Rig::new();
    let zone = rig.zone("Garage");
    let (status, body) = rig.get(&format!("/api/v1/zones/{zone}/recipe-proposals"));
    assert_eq!((status, body), (200, json!([])));
    let (status, _) = rig.get(&format!("/api/v1/zones/{GHOST}/recipe-proposals"));
    assert_eq!(status, 404);
    let (status, _) = rig.post(&format!("/api/v1/zones/{zone}/recipe-proposals"), json!({}));
    assert_eq!(status, 405);
}

#[test]
fn a_two_output_relay_proposes_a_switch_per_output_with_the_others_in_more() {
    let mut rig = Rig::new();
    let duo = rig.duo(0x34);
    let (status, body) = rig.get(&format!("/api/v1/devices/{duo}/equipment-proposal"));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["type"], "switch");
    assert_eq!(body["name"], "MINI-ZB2GS 5634 L1");
    let (_, device) = rig.get(&format!("/api/v1/devices/{duo}"));
    let id_of = |list: &str, key: &str| {
        device[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == key)
            .unwrap()["id"]
            .clone()
    };
    assert_eq!(
        body["dataBindings"],
        json!([{"deviceDataId": id_of("data", "state_l1"), "alias": "state"}])
    );
    assert_eq!(
        body["orderBindings"],
        json!([{"deviceOrderId": id_of("orders", "state_l1"), "alias": "state"}])
    );
    let more = body["more"].as_array().unwrap();
    assert_eq!(more.len(), 1);
    assert_eq!(more[0]["type"], "switch");
    assert_eq!(more[0]["name"], "MINI-ZB2GS 5634 L2");
    assert_eq!(
        more[0]["dataBindings"],
        json!([{"deviceDataId": id_of("data", "state_l2"), "alias": "state"}])
    );
    assert_eq!(
        more[0]["orderBindings"],
        json!([{"deviceOrderId": id_of("orders", "state_l2"), "alias": "state"}])
    );
    assert!(more[0].get("more").is_none());
    // Each output is chosen on its own, bound to its own keys.
    assert_eq!(
        more[0]["otherTypes"][1]["orderBindings"],
        more[0]["orderBindings"]
    );
    assert_eq!(more[0]["otherTypes"][1]["type"], "heater");
}

#[test]
fn a_single_output_relay_has_no_more_field() {
    let mut rig = Rig::new();
    let relay = rig.relay(0x35);
    let (status, body) = rig.get(&format!("/api/v1/devices/{relay}/equipment-proposal"));
    assert_eq!(status, 200, "{body}");
    assert!(body.get("more").is_none(), "{body}");
    assert_eq!(
        body.as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .len(),
        5,
        "type, name, dataBindings, orderBindings, otherTypes"
    );
}

// ---- The eighteen devices of spec 097 ----

/// Pairs a device as the coordinator's events do: its identification, then what was set up
/// (`ok` clusters) or, for an Aqara device, "reports by itself"; its zone enrollment if any.
fn pair(
    rig: &mut Rig,
    last: u8,
    (manufacturer, model): (&str, &str),
    ok: Option<&[u16]>,
    zone: Option<u16>,
    main_endpoint: u8,
) -> String {
    use solite_core::radio::{Enrollment, EnrollmentOutcome, PairingEvent};
    let e = eui(last);
    let enrollment = zone.map(|zone_type| Enrollment {
        zone_type: Some(zone_type),
        outcome: EnrollmentOutcome::Enrolled,
    });
    let events = [
        PairingEvent::Identified {
            eui64: e,
            manufacturer: Some(manufacturer.into()),
            model: Some(model.into()),
        },
        match ok {
            Some(ok) => PairingEvent::ReportingConfigured {
                eui64: e,
                ok: ok.to_vec(),
                failed: vec![],
                no_descriptor: false,
                enrollment,
                outputs: vec![],
                failed_outputs: vec![],
                main_endpoint,
            },
            None => PairingEvent::ReportsByItself {
                eui64: e,
                enrollment,
            },
        },
    ];
    for event in &events {
        rig.home
            .devices
            .apply(event, rig.now, &mut *rig.random)
            .unwrap();
    }
    rig.device(last)
}

#[test]
fn each_of_the_eighteen_devices_proposes_its_type() {
    use solite_core::radio::measures::REMOTE_ACTION;
    const POWER: u16 = 0x0001;
    const ON_OFF: u16 = 0x0006;
    const LEVEL: u16 = 0x0008;
    let mut rig = Rig::new();
    // (manufacturer, model), clusters set up (None: reports by itself), zone type, type, endpoint.
    #[allow(clippy::type_complexity)]
    let table: [((&str, &str), Option<&[u16]>, Option<u16>, &str, u8); 18] = [
        (
            ("eWeLink", "WB01"),
            Some(&[POWER, REMOTE_ACTION]),
            None,
            "button",
            1,
        ),
        (
            ("eWeLink", "TH01"),
            Some(&[POWER, 0x0402, 0x0405]),
            None,
            "sensor",
            1,
        ),
        (
            ("eWeLink", "MS01"),
            Some(&[POWER]),
            Some(0x000D),
            "sensor",
            1,
        ),
        (
            ("eWeLink", "DS01"),
            Some(&[POWER]),
            Some(0x0015),
            "sensor",
            1,
        ),
        (("SONOFF", "ZBMINIL2"), Some(&[ON_OFF]), None, "switch", 1),
        (("SONOFF", "S26R2ZB"), Some(&[ON_OFF]), None, "switch", 1),
        (("LUMI", "lumi.weather"), None, None, "sensor", 1),
        (("LUMI", "lumi.sensor_magnet.aq2"), None, None, "sensor", 1),
        (("LUMI", "lumi.sensor_motion.aq2"), None, None, "sensor", 1),
        (
            ("LUMI", "lumi.sensor_wleak.aq1"),
            None,
            Some(0x002A),
            "sensor",
            1,
        ),
        (("LUMI", "lumi.sensor_switch.aq2"), None, None, "button", 1),
        (
            ("Schneider Electric", "SMARTPLUG/1"),
            Some(&[ON_OFF, 0x0B04, 0x0702]),
            None,
            "switch",
            1,
        ),
        (
            ("Schneider Electric", "NHPB/SWITCH/1"),
            Some(&[ON_OFF]),
            None,
            "switch",
            1,
        ),
        (
            ("Schneider Electric", "NHPB/UNIDIM/1"),
            Some(&[ON_OFF, LEVEL]),
            None,
            "light_dimmable",
            3,
        ),
        (
            ("Schneider Electric", "iTRV"),
            Some(&[POWER, 0x0201]),
            None,
            "thermostat",
            1,
        ),
        (
            ("Legrand", "Connected outlet"),
            Some(&[ON_OFF, 0x0B04]),
            None,
            "switch",
            1,
        ),
        (
            ("Legrand", "Dimmer switch w/o neutral"),
            Some(&[ON_OFF, LEVEL]),
            None,
            "light_dimmable",
            1,
        ),
        (
            ("Legrand", "Shutter switch with neutral"),
            Some(&[0x0102]),
            None,
            "shutter",
            1,
        ),
    ];
    for (i, (identity, ok, zone, expected, endpoint)) in table.into_iter().enumerate() {
        let id = pair(&mut rig, 0x50 + i as u8, identity, ok, zone, endpoint);
        let (status, body) = rig.get(&format!("/api/v1/devices/{id}/equipment-proposal"));
        assert_eq!(status, 200, "{identity:?}: {body}");
        assert_eq!(body["type"], expected, "{identity:?}: {body}");
    }
}

#[test]
fn an_aqara_door_sensor_is_a_sensor_with_no_order_never_a_light() {
    let mut rig = Rig::new();
    let id = pair(
        &mut rig,
        0x70,
        ("LUMI", "lumi.sensor_magnet.aq2"),
        None,
        None,
        1,
    );
    let (_, device) = rig.get(&format!("/api/v1/devices/{id}"));
    assert_eq!(device["orders"], json!([]));
    let (_, body) = rig.get(&format!("/api/v1/devices/{id}/equipment-proposal"));
    assert_eq!(body["type"], "sensor");
}
