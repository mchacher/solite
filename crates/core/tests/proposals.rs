//! The proposals after a pairing (spec 063): the equipment a device suggests, and the recipes
//! that fit a room. The matching rules themselves are unit-tested beside them
//! (`home/proposals.rs`); here the routes.

mod support;

use serde_json::json;
use support::*;

const GHOST: &str = "11111111-2222-4333-8444-555555555555";

#[test]
fn a_relay_proposes_a_light_with_its_bindings() {
    let mut rig = Rig::new();
    let relay = rig.relay(0x31);
    let (status, body) = rig.get(&format!("/api/v1/devices/{relay}/equipment-proposal"));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["type"], "light_onoff");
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
