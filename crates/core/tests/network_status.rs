//! The active link in `GET /api/v1/system/resources` (spec 109 R6): `network: {link, speedMbps?}`,
//! Solite's own field, set by the box; absent on the Mac host.

use serde_json::{Value, json};
use solite_core::NetworkResources;
use solite_core::home::Home;
use solite_core::network::Link;

fn resources(home: &Home) -> Value {
    serde_json::to_value(home.resources(0)).unwrap()
}

#[test]
fn the_resources_have_no_network_until_the_box_sets_it() {
    let home = Home::new(0);
    assert!(resources(&home).get("network").is_none());
}

#[test]
fn the_status_on_ethernet_names_the_link_and_its_speed() {
    let mut home = Home::new(0);
    home.set_network(NetworkResources::of(Link::Ethernet, Some(100)));
    assert_eq!(
        resources(&home)["network"],
        json!({"link": "ethernet", "speedMbps": 100})
    );
    // Before the link is up, the speed is left out.
    home.set_network(NetworkResources::of(Link::Ethernet, None));
    assert_eq!(resources(&home)["network"], json!({"link": "ethernet"}));
}

#[test]
fn the_status_on_wifi_names_the_link_without_a_speed() {
    let mut home = Home::new(0);
    home.set_network(NetworkResources::of(Link::Wifi, Some(100)));
    assert_eq!(resources(&home)["network"], json!({"link": "wifi"}));
}
