//! `NativeHost` (spec 041, R3.2): the SDK's `Host` over the home, as a recipe sees it: the views, the zones, and the statuses of `order`.

mod support;

use serde_json::json;
use solite_core::devices::Id;
use solite_core::orders::{MAX_UNATTENDED, OrderRequest, prepare};
use solite_core::radio::zcl::Command;
use solite_core::recipes::native::{NativeHost, RecipeName};
use solite_recipe_sdk::{EventValue, Host, Level, OrderStatus};
use support::*;

fn names() -> RecipeName {
    RecipeName {
        id: "motion-light".into(),
        name: "Motion Light".into(),
    }
}

#[test]
fn an_equipment_is_seen_with_its_bindings_and_found_by_an_id_in_capitals() {
    let mut rig = Rig::new();
    let g = rig.garage();
    let recipe = names();
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    let light = host.equipment(&g.light.to_uppercase()).unwrap();
    assert_eq!(light.id, g.light, "the id comes back in lower case");
    assert_eq!((light.kind.as_str(), light.enabled), ("light_onoff", true));
    assert_eq!(light.zone_id, g.zone);
    let state = light
        .data_bindings
        .iter()
        .find(|b| b.alias == "state")
        .unwrap();
    assert_eq!(state.category.as_deref(), Some("on_off_state"));
    assert_eq!(state.device_id.as_deref(), Some(g.relay_device.as_str()));
    assert_eq!(state.value, EventValue::Bool(false));
    assert!(light.order_bindings.iter().any(|b| b.alias == "state"));
    assert!(host.equipment("not an id").is_none());
    assert!(
        host.equipment(&g.zone).is_none(),
        "a zone is not an equipment"
    );
}

#[test]
fn a_zone_reads_its_motion_and_its_equipments_enabled_ones_only() {
    let mut rig = Rig::new();
    let g = rig.garage();
    rig.report(&motion(PIR, true));
    let recipe = names();
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    let zone = host.zone_data(&g.zone).unwrap();
    assert!(zone.motion);
    assert_eq!(zone.motion_sensors, 1);
    assert_eq!(
        host.zone_equipment_ids(&g.zone),
        [g.motion_equipment.clone(), g.light.clone()]
    );
    assert!(
        host.zone_data("11111111-2222-4333-8444-555555555555")
            .is_none()
    );
    assert!(host.zone_data("nonsense").is_none());
    assert!(host.zone_equipment_ids("nonsense").is_empty());
    drop(host);
    let (status, _) = rig.put(
        &format!("/api/v1/equipments/{}", g.motion_equipment),
        json!({"enabled": false}),
    );
    assert_eq!(status, 200);
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    assert_eq!(host.zone_equipment_ids(&g.zone), [g.light]);
}

#[test]
fn an_order_is_sent_through_the_one_binding_it_names_and_each_refusal_has_its_status() {
    let mut rig = Rig::new();
    let g = rig.garage();
    let recipe = names();
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    let binding = host.equipment(&g.light).unwrap().order_bindings[0]
        .id
        .clone();
    // Sent: in the queue, with its command.
    assert_eq!(
        host.order(&g.light, &binding, &json!("ON")),
        OrderStatus::Sent
    );
    // A binding that is not on the equipment, an equipment that is not there: no binding.
    let ghost = "11111111-2222-4333-8444-555555555555";
    assert_eq!(
        host.order(&g.light, ghost, &json!("ON")),
        OrderStatus::NoBinding
    );
    assert_eq!(
        host.order(ghost, &binding, &json!("ON")),
        OrderStatus::NoBinding
    );
    assert_eq!(
        host.order(&g.light, "nonsense", &json!("ON")),
        OrderStatus::NoBinding
    );
    // A value the device has no command for.
    assert_eq!(
        host.order(&g.light, &binding, &json!("sideways")),
        OrderStatus::Refused
    );
    drop(host);
    assert_eq!(rig.sent(), [Command::On]);
    // The same order given again takes the place of the one that waits.
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    for value in ["OFF", "ON", "OFF"] {
        assert_eq!(
            host.order(&g.light, &binding, &json!(value)),
            OrderStatus::Sent
        );
    }
    drop(host);
    assert_eq!(rig.sent(), [Command::Off]);
    // The queue of recipe orders is full after MAX_UNATTENDED: the next is dropped.
    let order = prepare(&rig.home, &g.light, "state", &json!("OFF")).unwrap();
    for n in 0..MAX_UNATTENDED {
        let other = OrderRequest {
            alias: format!("state_{n}"),
            ..order.clone()
        };
        rig.home.orders().push_unattended(other, rig.now).unwrap();
    }
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    assert_eq!(
        host.order(&g.light, &binding, &json!("OFF")),
        OrderStatus::QueueFull
    );
    drop(host);
    assert_eq!(rig.sent().len(), MAX_UNATTENDED);
    // A disabled equipment: nothing sent, nothing said.
    let (status, _) = rig.put(
        &format!("/api/v1/equipments/{}", g.light),
        json!({"enabled": false}),
    );
    assert_eq!(status, 200);
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    assert_eq!(
        host.order(&g.light, &binding, &json!("ON")),
        OrderStatus::Disabled
    );
    drop(host);
    assert_eq!(rig.sent(), []);
}

#[test]
fn the_lines_a_recipe_logs_are_kept_in_order_until_taken() {
    let rig = Rig::new();
    let recipe = names();
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    host.log(Level::Warn, "first");
    host.log(Level::Info, "second");
    assert_eq!(
        host.take_lines(),
        [
            (Level::Warn, "first".to_string()),
            (Level::Info, "second".to_string())
        ]
    );
    assert!(host.take_lines().is_empty());
}

#[test]
fn a_recipe_orders_low_and_high_by_binding_unprotected_and_never_through_prepare() {
    // Spec 094: a recipe orders by binding id, so it drives `low` and `high` directly: both on,
    // two ordinary parallel requests, no refusal (Sowel's rule, stated).
    let mut rig = Rig::new();
    let zone = rig.zone("Attic");
    let low = rig.relay(0x7A);
    let high = rig.relay(0x7B);
    let id = rig.equipment("Ventilation", "vmc", &zone, &[&low]);
    let (_, body) = rig.get(&format!("/api/v1/devices/{high}"));
    let order = body["orders"][0]["id"].as_str().unwrap().to_string();
    let (status, _) = rig.post(
        &format!("/api/v1/equipments/{id}/order-bindings"),
        json!({"deviceOrderId": order, "alias": "high"}),
    );
    assert_eq!(status, 201);
    let recipe = names();
    let host = NativeHost::new(&rig.home, Id::ROOT_ZONE, &recipe, rig.now, rig.now);
    let view = host.equipment(&id).unwrap();
    for alias in ["low", "high"] {
        let binding = view
            .order_bindings
            .iter()
            .find(|b| b.alias == alias)
            .unwrap()
            .id
            .clone();
        assert_eq!(host.order(&id, &binding, &json!("ON")), OrderStatus::Sent);
    }
    drop(host);
    let mut requests = Vec::new();
    while let Some(queued) = rig.home.orders().take(rig.now) {
        requests.push(queued.request);
    }
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.ordered, None);
        assert!(request.source.is_some(), "a recipe's order");
        assert_eq!(request.commands.len(), 1);
    }
}
