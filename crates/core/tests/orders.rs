//! Orders (spec 011): the route's validation and the values Sowel's rules give, the commands per
//! device, the queue and the runner against the simulated radio, with fake time.

mod support;

use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, handle_stream};
use solite_core::home::Home;
use solite_core::orders::{
    DEADLINE_MS, DeviceCommand, OrderQueue, OrderRequest, OrderRunner, commands_for,
};
use solite_core::radio::zcl::Command;
use solite_core::radio::{NetworkSettings, Radio};
use solite_sim::{Harness, Kind, Ncp, SentMessage, SimDevice, harness};
use support::{HOST, PORT, Rig, T0, eui};

/// What an order gives: the commands queued, or the status and text of the refusal.
fn commands(
    rig: &mut Rig,
    equipment: &str,
    alias: &str,
    body: &str,
) -> Result<Vec<Command>, (u16, String)> {
    let path = format!("/api/v1/equipments/{equipment}/orders/{alias}");
    let reply = handle_stream(
        &mut rig.home,
        &Request {
            method: "POST",
            path: &path,
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: body.as_bytes(),
        },
        rig.now,
        &mut *rig.random,
    );
    match reply {
        Reply::Order(_wait) => {
            let queued = rig
                .home
                .orders()
                .take(rig.now)
                .expect("the order is queued");
            Ok(queued.request.commands.iter().map(|c| c.command).collect())
        }
        Reply::Whole(response) => {
            let body: Value = serde_json::from_str(&response.body.unwrap_or_default()).unwrap();
            Err((
                response.status,
                body["error"].as_str().unwrap_or("").to_string(),
            ))
        }
        other => panic!("unexpected {other:?}"),
    }
}

/// A home with one relay in an equipment: the equipment's id.
fn light() -> (Rig, String) {
    let mut rig = Rig::new();
    let zone = rig.zone("Garage");
    let relay = rig.relay(0x7A);
    let id = rig.equipment("Light", "light_onoff", &zone, &[&relay]);
    (rig, id)
}

#[test]
fn the_state_values_follow_sowels_rules_and_anything_else_is_a_400() {
    let (mut rig, id) = light();
    let on = Ok(vec![Command::On]);
    let off = Ok(vec![Command::Off]);
    let toggle = Ok(vec![Command::Toggle]);
    for body in [
        r#"{"value":true}"#,
        r#"{"value":"ON"}"#,
        r#"{"value":" On "}"#,
        r#"{"value":"true"}"#,
        r#"{"value":"1"}"#,
        r#"{"value":1}"#,
        r#"{"value":""}"#,
        r#"{"value":null}"#,
        r#"{}"#,
        "",
        r#"{"other":3}"#,
    ] {
        assert_eq!(commands(&mut rig, &id, "state", body), on, "{body:?}");
    }
    for body in [
        r#"{"value":false}"#,
        r#"{"value":"off"}"#,
        r#"{"value":"0"}"#,
        r#"{"value":0}"#,
        r#"{"value":"FALSE"}"#,
    ] {
        assert_eq!(commands(&mut rig, &id, "state", body), off, "{body:?}");
    }
    assert_eq!(
        commands(&mut rig, &id, "state", r#"{"value":"Toggle"}"#),
        toggle
    );
    for body in [
        r#"{"value":3}"#,
        r#"{"value":"x"}"#,
        r#"{"value":[true]}"#,
        r#"{"value":1.5}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "state", body),
            Err((400, "Invalid value for state".to_string())),
            "{body:?}"
        );
    }
    // A body that is not a JSON object is refused as everywhere else.
    assert_eq!(
        commands(&mut rig, &id, "state", "[1]"),
        Err((400, "Invalid JSON".to_string()))
    );
}

/// A dimmable light: the relay's state and the brightness (clusters 0x0006 and 0x0008).
fn dimmer(rig: &mut Rig, last: u8) -> String {
    let e = eui(last);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("DIM01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0006, 0x0008], rig.now, &mut *rig.random)
        .unwrap();
    rig.device(last)
}

#[test]
fn the_brightness_takes_a_whole_number_from_0_to_255_and_255_counts_as_254() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let device = dimmer(&mut rig, 0x7B);
    let id = rig.equipment("Lamp", "light_dimmable", &zone, &[&device]);
    for (body, level) in [
        (r#"{"value":0}"#, 0),
        (r#"{"value":254}"#, 254),
        (r#"{"value":255}"#, 254),
        (r#"{"value":"200"}"#, 200),
        (r#"{"value":200.0}"#, 200),
    ] {
        assert_eq!(
            commands(&mut rig, &id, "brightness", body),
            Ok(vec![Command::MoveToLevel(level)]),
            "{body:?}"
        );
    }
    for body in [
        r#"{"value":12.5}"#,
        r#"{"value":-1}"#,
        r#"{"value":256}"#,
        r#"{"value":"a"}"#,
        r#"{"value":true}"#,
        r#"{}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "brightness", body),
            Err((400, "Invalid value for brightness".to_string())),
            "{body:?}"
        );
    }
}

/// A shutter: the Window Covering cluster (spec 050).
fn shutter(rig: &mut Rig, last: u8) -> String {
    let e = eui(last);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("SHT01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0102], rig.now, &mut *rig.random)
        .unwrap();
    rig.device(last)
}

fn shutter_equipment() -> (Rig, String) {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let device = shutter(&mut rig, 0x7C);
    let id = rig.equipment("Shutter", "shutter", &zone, &[&device]);
    (rig, id)
}

#[test]
fn a_shutters_state_open_close_and_stop_are_commands_up_down_and_stop() {
    let (mut rig, id) = shutter_equipment();
    for (body, command) in [
        (r#"{"value":"OPEN"}"#, Command::ShutterOpen),
        (r#"{"value":"CLOSE"}"#, Command::ShutterClose),
        (r#"{"value":"STOP"}"#, Command::ShutterStop),
        (r#"{"value":" close "}"#, Command::ShutterClose),
    ] {
        assert_eq!(
            commands(&mut rig, &id, "state", body),
            Ok(vec![command]),
            "{body:?}"
        );
    }
}

#[test]
fn a_shutters_position_counts_from_open_and_goes_to_the_lift_percentage_of_100_minus_it() {
    let (mut rig, id) = shutter_equipment();
    for (body, lift) in [
        (r#"{"value":25}"#, 75),
        (r#"{"value":0}"#, 100),
        (r#"{"value":100}"#, 0),
        (r#"{"value":"40"}"#, 60),
    ] {
        assert_eq!(
            commands(&mut rig, &id, "position", body),
            Ok(vec![Command::GoToLiftPercentage(lift)]),
            "{body:?}"
        );
    }
}

#[test]
fn a_shutter_refuses_a_wrong_move_or_position() {
    let (mut rig, id) = shutter_equipment();
    for body in [
        r#"{"value":"UP"}"#,
        r#"{"value":""}"#,
        r#"{"value":true}"#,
        r#"{}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "state", body),
            Err((400, "Invalid value for state".to_string())),
            "{body:?}"
        );
    }
    for body in [
        r#"{"value":120}"#,
        r#"{"value":-1}"#,
        r#"{"value":12.5}"#,
        r#"{"value":"a"}"#,
        r#"{}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "position", body),
            Err((400, "Invalid value for position".to_string())),
            "{body:?}"
        );
    }
}

#[test]
fn an_unknown_equipment_a_disabled_one_and_an_unknown_alias_are_refused_with_sowels_texts() {
    let (mut rig, id) = light();
    let unknown = "11111111-2222-4333-8444-555555555555";
    assert_eq!(
        commands(&mut rig, unknown, "state", r#"{"value":true}"#),
        Err((404, "Equipment not found".to_string()))
    );
    assert_eq!(
        commands(&mut rig, &id, "nothing", r#"{"value":true}"#),
        Err((404, "Order alias not found: nothing".to_string()))
    );
    let (status, _) = rig.put(
        &format!("/api/v1/equipments/{id}"),
        json!({"enabled": false}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        commands(&mut rig, &id, "state", r#"{"value":true}"#),
        Err((400, "Equipment is disabled".to_string()))
    );
    // A route that takes POST only.
    let (status, _) = rig.get(&format!("/api/v1/equipments/{id}/orders/state"));
    assert_eq!(status, 405);
}

#[test]
fn two_devices_under_one_alias_give_two_commands_each_with_its_own_address_and_endpoint() {
    let mut rig = Rig::new();
    let zone = rig.zone("Garage");
    let (first, second) = (rig.relay(0x7A), rig.relay(0x7B));
    let one = rig.equipment("One", "light_onoff", &zone, &[&first]);
    let two = rig.equipment("Two", "light_onoff", &zone, &[&second]);
    // The API binds one order per alias in an equipment: the two bindings come from two.
    let binding = |id: &str| rig.home.equipments().get(id).unwrap().order_bindings[0].clone();
    let bindings = [binding(&one), binding(&two)];
    // The registry knows the first one's route; the second's is not known yet.
    rig.home
        .devices
        .set_route(&solite_core::radio::RouteUpdate {
            eui64: eui(0x7A),
            nwk: 0x1234,
            endpoint: Some(3),
        });
    let list = commands_for(&rig.home.devices, &bindings, "state", &json!("off")).unwrap();
    assert_eq!(
        list,
        vec![
            DeviceCommand {
                eui64: eui(0x7A),
                nwk: Some(0x1234),
                endpoint: 3,
                command: Command::Off
            },
            DeviceCommand {
                eui64: eui(0x7B),
                nwk: None,
                endpoint: 1,
                command: Command::Off
            },
        ]
    );
}

// ---- The queue and the runner, against the simulated radio ----

fn scripted() -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut n = 0u8;
    move |buffer: &mut [u8]| {
        n = n.wrapping_add(1);
        buffer.fill(n);
        // Valid extended PAN and PAN.
        buffer[0] = 1;
        Ok(())
    }
}

fn relay(last: u8, nwk: u16) -> SimDevice {
    let mut wire = eui(last);
    wire.reverse();
    let mut device = SimDevice::of_kind(Kind::Relay, wire, None, None);
    device.nwk = nwk;
    device.auto_join = true;
    device
}

/// A radio with these relays paired (each one's route is known to the radio).
fn paired(devices: Vec<SimDevice>) -> Harness {
    let mut ncp = Ncp::recording();
    ncp.devices = devices;
    let mut h = harness(ncp);
    h.radio.identify().unwrap();
    h.radio
        .start_network(
            &NetworkSettings::default(),
            None,
            false,
            &mut scripted(),
            &mut |_| Ok(()),
        )
        .unwrap();
    h.radio.permit_join(180).unwrap();
    let end = h.clock.get() + 60_000;
    loop {
        h.radio.poll_pairing().unwrap();
        if !h.radio.pairing_busy() || h.clock.get() >= end {
            break;
        }
    }
    h
}

fn request(commands: Vec<DeviceCommand>) -> OrderRequest {
    OrderRequest {
        equipment: solite_core::devices::Id::ROOT_ZONE,
        alias: "state".to_string(),
        value: serde_json::Value::Null,
        source: None,
        commands,
        ordered: None,
    }
}

fn to(last: u8, nwk: Option<u16>, command: Command) -> DeviceCommand {
    DeviceCommand {
        eui64: eui(last),
        nwk,
        endpoint: 1,
        command,
    }
}

/// Polls the radio and steps the runner until `until` is true or `ms` of fake time passed.
fn run<T: solite_core::radio::RadioTransport, C: FnMut() -> u64>(
    radio: &mut Radio<T, C>,
    runner: &mut OrderRunner,
    queue: &OrderQueue,
    clock: &std::cell::Cell<u64>,
    ms: u64,
) {
    let end = clock.get() + ms;
    while clock.get() < end {
        radio.poll_pairing().unwrap();
        runner.step(radio, queue, T0 + clock.get());
    }
}

fn command_sends(h: &Harness) -> Vec<SentMessage> {
    h.ncp
        .borrow()
        .sent
        .iter()
        .filter(|m| m.profile == 0x0104 && m.cluster == 0x0006 && m.message[0] & 0x03 == 0x01)
        .cloned()
        .collect()
}

#[test]
fn an_order_pushed_by_the_core_without_a_waiter_is_executed_through_the_same_queue() {
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let now = T0 + h.clock.get();
    // The core's own order: no HTTP, no reply slot.
    queue
        .push_unattended(request(vec![to(0x7A, None, Command::On)]), now)
        .unwrap();
    assert_eq!(queue.len(), 1);
    run(&mut h.radio, &mut runner, &queue, &h.clock, 500);
    let sent = command_sends(&h);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].message[2], 0x01, "On");
    assert_eq!(
        sent[0].destination, 0x2001,
        "the address came from the radio's own cache"
    );
    assert!(queue.is_empty());
    assert!(!runner.busy());
}

#[test]
fn an_order_goes_to_two_devices_in_parallel_and_succeeds_when_one_answers() {
    let mut h = paired(vec![relay(0x7A, 0x2001), relay(0x7B, 0x2002)]);
    // The second relay never answers.
    h.ncp.borrow_mut().devices[1].silent = true;
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let wait = queue
        .push_waited(
            request(vec![
                to(0x7A, None, Command::On),
                to(0x7B, None, Command::On),
            ]),
            T0 + h.clock.get(),
        )
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 13_000);
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    // Both were sent at once; the silent one again after 2 s.
    let sent = command_sends(&h);
    assert_eq!(sent.iter().filter(|m| m.destination == 0x2001).count(), 1);
    assert_eq!(sent.iter().filter(|m| m.destination == 0x2002).count(), 2);
}

#[test]
fn eight_devices_that_answer_at_once_have_each_their_order_once() {
    // Each says that it took the order and reports its state, and the radio tells something more,
    // while the next orders are sent: three callbacks an order, more than the radio's queue holds.
    let devices = 0..8u8;
    let mut h = paired(
        devices
            .clone()
            .map(|n| relay(0x70 + n, 0x2001 + u16::from(n)))
            .collect(),
    );
    h.ncp.borrow_mut().callback_first = true;
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let commands = devices.map(|n| to(0x70 + n, None, Command::On)).collect();
    let wait = queue
        .push_waited(request(commands), T0 + h.clock.get())
        .unwrap();
    let start = h.clock.get();
    while !queue.is_empty() && h.clock.get() < start + 13_000 {
        run(&mut h.radio, &mut runner, &queue, &h.clock, 1);
    }
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    let took = h.clock.get() - start;
    assert!(took < 1_000, "{took} ms: an answer was lost");
    run(&mut h.radio, &mut runner, &queue, &h.clock, 13_000);
    let sent = command_sends(&h);
    assert_eq!(sent.len(), 8, "none is sent again");
}

#[test]
fn nobody_answering_is_a_502_text_after_one_retry_and_the_last_failure_wins() {
    let mut h = paired(vec![relay(0x7A, 0x2001), relay(0x7B, 0x2002)]);
    h.ncp.borrow_mut().devices[0].silent = true;
    // The second one refuses with an error status: not retried.
    h.ncp.borrow_mut().devices[1].refuse_commands = Some(0x81);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let wait = queue
        .push_waited(
            request(vec![
                to(0x7A, None, Command::On),
                to(0x7B, None, Command::On),
            ]),
            T0 + h.clock.get(),
        )
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 13_000);
    assert_eq!(
        wait.wait(std::time::Duration::from_millis(1)),
        Err("device refused the command (status 0x81)".to_string())
    );
    // Reversed: the silent device is the last one, so its reason is the answer.
    let mut h = paired(vec![relay(0x7A, 0x2001), relay(0x7B, 0x2002)]);
    h.ncp.borrow_mut().devices[1].silent = true;
    h.ncp.borrow_mut().devices[0].refuse_commands = Some(0x81);
    let mut runner = OrderRunner::new();
    let wait = queue
        .push_waited(
            request(vec![
                to(0x7A, None, Command::On),
                to(0x7B, None, Command::On),
            ]),
            T0 + h.clock.get(),
        )
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 13_000);
    assert_eq!(
        wait.wait(std::time::Duration::from_millis(1)),
        Err("device did not answer".to_string())
    );
}

#[test]
fn a_third_order_is_busy_and_an_order_past_its_deadline_or_without_a_waiter_is_never_sent() {
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let now = T0 + h.clock.get();
    let on = || request(vec![to(0x7A, None, Command::On)]);

    // At most 2 orders in the system, waiting or being sent.
    let _first = queue.push_waited(on(), now).unwrap();
    let _second = queue.push_waited(on(), now).unwrap();
    assert!(queue.push_waited(on(), now).is_err());
    // The core's own orders have their own bound (spec 012, R8.3): this is not one of them.
    // The first is taken: it counts until it is done.
    runner.step(&mut h.radio, &queue, now);
    assert!(runner.busy());
    assert!(queue.push_waited(on(), now).is_err());
    run(&mut h.radio, &mut runner, &queue, &h.clock, 1_000);
    assert!(queue.is_empty());
    let sent = command_sends(&h).len();
    assert_eq!(sent, 2, "both orders were sent, one after the other");

    // An order whose deadline passed before it was taken is dropped, never sent; its waiter is
    // told the device did not answer.
    let late = queue.push_waited(on(), T0 + h.clock.get()).unwrap();
    assert!(queue.take(T0 + h.clock.get() + DEADLINE_MS).is_none());
    let late = {
        drop(late);
        queue.push_waited(on(), T0 + h.clock.get()).unwrap()
    };
    h.clock.set(h.clock.get() + DEADLINE_MS + 1);
    run(&mut h.radio, &mut runner, &queue, &h.clock, 200);
    assert_eq!(command_sends(&h).len(), sent);
    assert_eq!(
        late.wait(std::time::Duration::from_millis(1)),
        Err("device did not answer".to_string())
    );
    assert!(queue.is_empty());

    // An order whose waiter is gone is dropped without being sent.
    let gone = queue.push_waited(on(), T0 + h.clock.get()).unwrap();
    drop(gone);
    run(&mut h.radio, &mut runner, &queue, &h.clock, 500);
    assert_eq!(command_sends(&h).len(), sent);
    assert!(queue.is_empty());
}

#[test]
fn the_route_of_a_device_is_kept_in_devices_json_beside_sowels_fields_and_not_in_the_api() {
    use solite_core::devices::{Devices, parse_list};
    use solite_core::radio::RouteUpdate;
    let mut rig = Rig::new();
    let relay = rig.relay(0x7A);
    // Unknown: nothing written, nothing in the device API.
    assert!(!rig.home.devices.to_json().unwrap().contains("\"nwk\""));
    rig.home.devices.clear_changes();
    rig.home.devices.set_route(&RouteUpdate {
        eui64: eui(0x7A),
        nwk: 0x2001,
        endpoint: Some(2),
    });
    // A new address is a change of definitions: it is written at once.
    assert_eq!(rig.home.devices.changes(), (true, false));
    let stored = rig.home.devices.to_json().unwrap();
    assert!(
        stored.contains("\"nwk\":8193") && stored.contains("\"endpoint\":2"),
        "{stored}"
    );
    // The cursor that writes the file chunk by chunk writes the same.
    let item = rig.home.devices.get(&relay).unwrap();
    let chunk = serde_json::to_string(&solite_core::devices::stored_item(item)).unwrap();
    assert!(
        chunk.contains("\"nwk\":8193") && chunk.contains("\"endpoint\":2"),
        "{chunk}"
    );
    let back = Devices::from_list(parse_list(&stored).unwrap());
    let route = back.get(&relay).unwrap().route;
    assert_eq!((route.nwk, route.endpoint), (Some(0x2001), Some(2)));
    // A message that tells the same again changes nothing; one that tells no endpoint keeps it.
    rig.home.devices.clear_changes();
    rig.home.devices.set_route(&RouteUpdate {
        eui64: eui(0x7A),
        nwk: 0x2001,
        endpoint: None,
    });
    assert_eq!(rig.home.devices.changes(), (false, false));
    // A file written before spec 011 has no route.
    let old = stored.replace(",\"nwk\":8193,\"endpoint\":2", "");
    assert!(parse_list(&old).unwrap()[0].route.nwk.is_none());
    // The device API never shows it.
    let (status, body) = rig.get(&format!("/api/v1/devices/{relay}"));
    assert_eq!(status, 200);
    assert!(body.get("nwk").is_none() && body.get("endpoint").is_none());
}

#[test]
fn a_third_order_over_the_route_is_a_503_busy_and_the_queue_frees_as_orders_are_done() {
    let (mut rig, id) = light();
    let path = format!("/api/v1/equipments/{id}/orders/state");
    let ask = |rig: &mut Rig| {
        handle_stream(
            &mut rig.home,
            &Request {
                method: "POST",
                path: &path,
                host: Some(HOST),
                port: PORT,
                reach: Reach::Loopback,
                content_type: Some("application/json"),
                authorization: None,
                content_length: None,
                body: br#"{"value":true}"#,
            },
            rig.now,
            &mut *rig.random,
        )
    };
    let waits: Vec<Reply> = (0..2).map(|_| ask(&mut rig)).collect();
    assert!(waits.iter().all(|r| matches!(r, Reply::Order(_))));
    let Reply::Whole(response) = ask(&mut rig) else {
        panic!("a third order is refused");
    };
    assert_eq!(response.status, 503);
    assert_eq!(response.body.as_deref(), Some(r#"{"error":"Busy"}"#));
    // One taken and done: there is room again.
    assert!(rig.home.orders().take(rig.now).is_some());
    assert!(matches!(ask(&mut rig), Reply::Order(_)));
}

// ---- Late answers, the end of the deadline, radio failures ----

/// A Default Response to the command whose frame was sent, as the device would send it.
fn default_response(sent: &SentMessage, status: u8) -> Vec<u8> {
    vec![0x18, sent.message[1], 0x0B, sent.message[2], status]
}

/// Runs by steps of 100 ms until `done` or `ms` passed.
fn run_until(
    h: &mut Harness,
    runner: &mut OrderRunner,
    queue: &OrderQueue,
    ms: u64,
    mut done: impl FnMut(&Harness) -> bool,
) {
    let end = h.clock.get() + ms;
    while h.clock.get() < end && !done(h) {
        h.radio.poll_pairing().unwrap();
        runner.step(&mut h.radio, queue, T0 + h.clock.get());
    }
}

fn silent_relay_with_an_order() -> (
    Harness,
    OrderRunner,
    OrderQueue,
    solite_core::orders::OrderWait,
) {
    let h = paired(vec![relay(0x7A, 0x2001)]);
    h.ncp.borrow_mut().devices[0].silent = true;
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let wait = queue
        .push_waited(
            request(vec![to(0x7A, None, Command::On)]),
            T0 + h.clock.get(),
        )
        .unwrap();
    (h, OrderRunner::new(), queue, wait)
}

#[test]
fn an_answer_to_the_first_attempt_that_comes_during_the_pause_is_a_success_and_nothing_is_sent_again()
 {
    let (mut h, mut runner, queue, wait) = silent_relay_with_an_order();
    let start = h.clock.get();
    // 5 s without an answer, then the 2 s pause: 6 s in, the retry is not sent yet.
    run_until(&mut h, &mut runner, &queue, 6_000, |_| false);
    assert!(h.clock.get() >= start + 6_000);
    let sent = command_sends(&h);
    assert_eq!(sent.len(), 1);
    h.ncp
        .borrow_mut()
        .inject(0x2001, 0x0104, 0x0006, 1, &default_response(&sent[0], 0));
    run_until(&mut h, &mut runner, &queue, 8_000, |_| false);
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    assert_eq!(command_sends(&h).len(), 1, "no retry after the answer");
}

#[test]
fn an_answer_to_the_first_attempt_that_comes_during_the_second_is_a_success() {
    let (mut h, mut runner, queue, wait) = silent_relay_with_an_order();
    run_until(&mut h, &mut runner, &queue, 12_000, |h| {
        command_sends(h).len() == 2
    });
    let sent = command_sends(&h);
    assert_eq!(sent.len(), 2);
    assert_ne!(
        sent[0].message[1], sent[1].message[1],
        "one TSN per attempt"
    );
    h.ncp
        .borrow_mut()
        .inject(0x2001, 0x0104, 0x0006, 1, &default_response(&sent[0], 0));
    run_until(&mut h, &mut runner, &queue, 8_000, |_| false);
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    assert_eq!(command_sends(&h).len(), 2);
}

#[test]
fn an_order_taken_with_less_than_an_answer_wait_before_its_deadline_is_not_sent() {
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let wait = queue
        .push_waited(
            request(vec![to(0x7A, None, Command::On)]),
            T0 + h.clock.get(),
        )
        .unwrap();
    // The runner takes it with 0.3 s left.
    let late = T0 + h.clock.get() + DEADLINE_MS - 300;
    for _ in 0..10 {
        h.radio.poll_pairing().unwrap();
        runner.step(&mut h.radio, &queue, late);
    }
    assert_eq!(command_sends(&h).len(), 0);
    assert_eq!(
        wait.wait(std::time::Duration::from_millis(1)),
        Err("device did not answer".to_string())
    );
    assert!(queue.is_empty());
}

#[test]
fn a_radio_that_fails_while_sending_fails_that_command_with_a_reason_and_polling_goes_on() {
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let wait = queue
        .push_waited(
            request(vec![to(0x7A, None, Command::On)]),
            T0 + h.clock.get(),
        )
        .unwrap();
    // The radio takes the frames but no longer answers its commands.
    h.ncp.borrow_mut().mode = solite_sim::Mode::DeafToCommands;
    run_until(&mut h, &mut runner, &queue, 2_000, |_| false);
    let Err(reason) = wait.wait(std::time::Duration::from_millis(1)) else {
        panic!("the order cannot succeed");
    };
    assert!(reason.starts_with("radio error: "), "{reason}");
    assert!(queue.is_empty());
}

fn post_order_typed(
    rig: &mut Rig,
    path: &str,
    content_type: Option<&str>,
    streaming: bool,
) -> Reply {
    let request = Request {
        method: "POST",
        path,
        host: Some(HOST),
        port: PORT,
        reach: Reach::Loopback,
        content_type,
        authorization: None,
        content_length: None,
        body: br#"{"value":true}"#,
    };
    if streaming {
        handle_stream(&mut rig.home, &request, rig.now, &mut *rig.random)
    } else {
        Reply::Whole(solite_core::api::handle(
            &mut rig.home,
            &request,
            rig.now,
            &mut *rig.random,
        ))
    }
}

#[test]
fn the_plain_handler_answers_501_to_an_order_and_queues_nothing() {
    let (mut rig, id) = light();
    let path = format!("/api/v1/equipments/{id}/orders/state");
    let Reply::Whole(response) = post_order_typed(&mut rig, &path, Some("application/json"), false)
    else {
        panic!("whole");
    };
    assert_eq!(response.status, 501);
    assert_eq!(
        response.body.as_deref(),
        Some(r#"{"error":"Orders need the streaming handler"}"#)
    );
    assert!(rig.home.orders().is_empty());
}

#[test]
fn an_order_with_another_content_type_is_a_415_and_nothing_is_queued() {
    let (mut rig, id) = light();
    let path = format!("/api/v1/equipments/{id}/orders/state");
    for content_type in [
        Some("text/plain"),
        Some("application/x-www-form-urlencoded"),
        None,
    ] {
        let Reply::Whole(response) = post_order_typed(&mut rig, &path, content_type, true) else {
            panic!("an order was queued for {content_type:?}");
        };
        assert_eq!(response.status, 415);
        assert_eq!(
            response.body.as_deref(),
            Some(r#"{"error":"Unsupported Media Type"}"#)
        );
        assert!(rig.home.orders().is_empty());
    }
    // Parameters and case are allowed.
    let reply = post_order_typed(
        &mut rig,
        &path,
        Some("Application/JSON; charset=utf-8"),
        true,
    );
    assert!(matches!(reply, Reply::Order(_)));
}

#[test]
fn the_deadline_of_an_order_of_the_api_is_counted_on_the_queues_monotonic_clock() {
    let (mut rig, id) = light();
    let path = format!("/api/v1/equipments/{id}/orders/state");
    // The host's clock reads 5 s; the wall clock (`rig.now`) is far ahead of it.
    rig.home.orders().set_clock(std::sync::Arc::new(|| 5_000));
    let reply = post_order_typed(&mut rig, &path, Some("application/json"), true);
    assert!(matches!(reply, Reply::Order(_)));
    // Taken at the wall clock's time it would be long past its deadline (5 s + 12 s)...
    assert!(rig.home.orders().take(rig.now).is_none());
    let reply = post_order_typed(&mut rig, &path, Some("application/json"), true);
    assert!(matches!(reply, Reply::Order(_)));
    // ...on the monotonic clock it is taken.
    assert!(rig.home.orders().take(5_000 + DEADLINE_MS - 1).is_some());
}

// ---- Orders of the core and orders of the API (spec 012, R4, R8.3) ----

fn tagged(tag: &str) -> OrderRequest {
    OrderRequest {
        equipment: solite_core::devices::Id::ROOT_ZONE,
        alias: tag.to_string(),
        value: serde_json::Value::Null,
        source: None,
        commands: Vec::new(),
        ordered: None,
    }
}

/// Takes every order in the queue, in the order the runner would.
fn drained(queue: &OrderQueue, now: u64) -> Vec<String> {
    std::iter::from_fn(|| {
        let queued = queue.take(now)?;
        Some(queued.request.alias)
    })
    .collect()
}

#[test]
fn three_orders_of_the_core_and_two_of_the_api_are_all_accepted_and_the_api_goes_first() {
    let queue = OrderQueue::new();
    let now = T0;
    queue.push_unattended(tagged("u1"), now).unwrap();
    queue.push_unattended(tagged("u2"), now).unwrap();
    let h1 = queue.push_waited(tagged("h1"), now).unwrap();
    queue.push_unattended(tagged("u3"), now).unwrap();
    let h2 = queue.push_waited(tagged("h2"), now).unwrap();
    // Two of the API in the system: a third is busy, whatever the core has queued.
    assert!(queue.push_waited(tagged("h3"), now).is_err());
    assert_eq!(queue.len(), 5);
    assert_eq!(queue.unattended_len(), 3);
    // The API's orders first, each kind in the order it was queued.
    assert_eq!(drained(&queue, now), ["h1", "h2", "u1", "u2", "u3"]);
    drop((h1, h2));
    assert!(queue.is_empty());
}

#[test]
fn the_thirty_third_order_of_the_core_is_dropped_and_the_api_is_not_affected() {
    let queue = OrderQueue::new();
    for n in 0..32 {
        queue.push_unattended(tagged(&format!("u{n}")), T0).unwrap();
    }
    assert!(queue.push_unattended(tagged("u32"), T0).is_err());
    assert_eq!(queue.unattended_len(), 32);
    // The API still has its two places.
    let _a = queue.push_waited(tagged("h1"), T0).unwrap();
    let _b = queue.push_waited(tagged("h2"), T0).unwrap();
    assert!(queue.push_waited(tagged("h3"), T0).is_err());
    // One taken: the core has room again once it is sent (the API's go first).
    let first = queue.take(T0).unwrap();
    assert_eq!(first.request.alias, "h1");
    drop(first);
    let second = queue.take(T0).unwrap();
    assert_eq!(second.request.alias, "h2");
    drop(second);
    let third = queue.take(T0).unwrap();
    assert_eq!(third.request.alias, "u0");
    drop(third);
    queue.push_unattended(tagged("u32"), T0).unwrap();
}

#[test]
fn an_order_of_the_api_arriving_while_a_core_order_is_sent_goes_before_the_next_core_order() {
    let mut h = paired(vec![relay(0x7B, 0x2002)]);

    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let now = || T0 + h.clock.get();
    // A core order is being sent, another one to the same device (its other output) waits.
    queue
        .push_unattended(request(vec![to(0x7B, None, Command::On)]), now())
        .unwrap();
    let next = OrderRequest {
        alias: "other".to_string(),
        ..request(vec![DeviceCommand {
            endpoint: 2,
            ..to(0x7B, None, Command::Off)
        }])
    };
    queue.push_unattended(next, now()).unwrap();
    runner.step(&mut h.radio, &queue, now());
    assert!(runner.busy());
    // An order of the API arrives meanwhile.
    let wait = queue
        .push_waited(request(vec![to(0x7B, None, Command::Toggle)]), now())
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 13_000);
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    // The relay got the API's `Toggle` first, then the core's `Off`.
    let to_b: Vec<u8> = command_sends(&h).iter().map(|m| m.message[2]).collect();
    assert_eq!(to_b, [0x01, 0x02, 0x00]);
    assert!(queue.is_empty());
}

#[test]
fn an_order_of_the_api_that_waits_behind_a_core_order_past_its_deadline_is_a_device_did_not_answer()
{
    let mut h = paired(vec![relay(0x7A, 0x2001), relay(0x7B, 0x2002)]);
    h.ncp.borrow_mut().devices[0].silent = true;
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    queue
        .push_unattended(
            request(vec![to(0x7A, None, Command::On)]),
            T0 + h.clock.get(),
        )
        .unwrap();
    runner.step(&mut h.radio, &queue, T0 + h.clock.get());
    assert!(runner.busy());
    let wait = queue
        .push_waited(
            request(vec![to(0x7B, None, Command::On)]),
            T0 + h.clock.get(),
        )
        .unwrap();
    // The silent send takes the radio past the API order's 12 s.
    h.clock.set(h.clock.get() + DEADLINE_MS + 1);
    run(&mut h.radio, &mut runner, &queue, &h.clock, 200);
    assert_eq!(
        wait.wait(std::time::Duration::from_millis(1)),
        Err("device did not answer".to_string())
    );
    assert_eq!(
        command_sends(&h)
            .iter()
            .filter(|m| m.destination == 0x2002)
            .count(),
        0,
        "never sent"
    );
}

// ---- Spec 013: the end of an order is an event ----

/// A client of the home's hub, listening to `equipments`.
fn listening(home: &Home) -> (solite_core::live::LiveHandle, u64) {
    let hub = home.live();
    let id = hub.connect().unwrap();
    assert!(hub.subscribe(id, r#"{"type":"subscribe","topics":["equipments"]}"#));
    (hub, id)
}

fn events_of(hub: &solite_core::live::LiveHandle, id: u64) -> Vec<Value> {
    hub.take_batch(id)
        .map(|text| serde_json::from_str::<Vec<Value>>(&text).unwrap())
        .unwrap_or_default()
}

/// POSTs an order of the API; the wait for its answer.
fn api_order(rig: &mut Rig, equipment: &str, body: &str) -> solite_core::orders::OrderWait {
    let path = format!("/api/v1/equipments/{equipment}/orders/state");
    let reply = handle_stream(
        &mut rig.home,
        &Request {
            method: "POST",
            path: &path,
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: body.as_bytes(),
        },
        rig.now,
        &mut *rig.random,
    );
    match reply {
        Reply::Order(wait) => wait,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn an_order_of_the_api_acknowledged_is_an_executed_event_without_a_source() {
    let (mut rig, light) = light();
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let (hub, client) = listening(&rig.home);
    let queue = rig.home.orders().clone();
    let wait = api_order(&mut rig, &light, r#"{"value":true}"#);
    let mut runner = OrderRunner::new();
    run_until(&mut h, &mut runner, &queue, 3_000, |_| false);
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    let events = events_of(&hub, client);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["type"], "equipment.order.executed");
    assert_eq!(events[0]["equipmentId"], light.as_str());
    assert_eq!(events[0]["orderAlias"], "state");
    assert_eq!(events[0]["value"], true);
    assert!(events[0].get("source").is_none(), "{events:?}");
}

#[test]
fn an_order_that_fails_is_a_failed_event_with_the_error_of_the_502() {
    let (mut rig, light) = light();
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let (hub, client) = listening(&rig.home);
    let queue = rig.home.orders().clone();
    let wait = api_order(&mut rig, &light, r#"{"value":"off"}"#);
    h.ncp.borrow_mut().mode = solite_sim::Mode::DeafToCommands;
    let mut runner = OrderRunner::new();
    run_until(&mut h, &mut runner, &queue, 3_000, |_| false);
    let Err(reason) = wait.wait(std::time::Duration::from_millis(1)) else {
        panic!("the order cannot succeed");
    };
    let events = events_of(&hub, client);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["type"], "equipment.order.failed");
    assert_eq!(events[0]["equipmentId"], light.as_str());
    assert_eq!(events[0]["orderAlias"], "state");
    assert_eq!(events[0]["value"], "off", "the value as it was given");
    assert_eq!(events[0]["error"], reason.as_str());
    assert!(events[0].get("source").is_none());
}

#[test]
fn an_order_of_a_recipe_carries_its_source_and_the_value_on_or_off() {
    let mut rig = Rig::new();
    let garage = rig.garage();
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let (hub, client) = listening(&rig.home);
    let instance = rig.garage_instance(&garage, json!({}));
    let queue = rig.home.orders().clone();
    let mut runner = OrderRunner::new();
    run_until(&mut h, &mut runner, &queue, 3_000, |_| false);
    let events = events_of(&hub, client);
    assert_eq!(events.len(), 1, "{events:?}");
    let event = &events[0];
    assert_eq!(event["type"], "equipment.order.executed");
    assert_eq!(event["equipmentId"], garage.light.as_str());
    assert_eq!(event["orderAlias"], "state");
    assert_eq!(event["value"], "OFF", "the recipe's sync at its start");
    assert_eq!(
        event["source"],
        json!({"kind": "recipe", "instanceId": instance,
               "recipeName": "Motion Light", "recipeId": "motion-light"})
    );
}

#[test]
fn an_order_dropped_at_its_deadline_is_a_failed_event_device_did_not_answer() {
    let (mut rig, light) = light();
    let (hub, client) = listening(&rig.home);
    let queue = rig.home.orders().clone();
    let wait = api_order(&mut rig, &light, r#"{"value":true}"#);
    // Nobody takes it before its deadline.
    assert!(queue.take(rig.now + DEADLINE_MS + 1).is_none());
    let events = events_of(&hub, client);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["type"], "equipment.order.failed");
    assert_eq!(events[0]["error"], "device did not answer");
    assert_eq!(events[0]["equipmentId"], light.as_str());
    assert_eq!(
        wait.wait(std::time::Duration::from_millis(1)),
        Err("device did not answer".to_string())
    );
}

// ---- Spec 031: the colour orders ----

/// A colour bulb: the state, the brightness, the colour temperature and the colour (clusters
/// 0x0006, 0x0008 and 0x0300).
fn colour_light(rig: &mut Rig, last: u8) -> String {
    let e = eui(last);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("CLR01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0006, 0x0008, 0x0300], rig.now, &mut *rig.random)
        .unwrap();
    rig.device(last)
}

fn colour_equipment() -> (Rig, String) {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let device = colour_light(&mut rig, 0x7C);
    let id = rig.equipment("Lamp", "light_color", &zone, &[&device]);
    (rig, id)
}

fn invalid(alias: &str) -> Result<Vec<Command>, (u16, String)> {
    Err((400, format!("Invalid value for {alias}")))
}

#[test]
fn the_colour_temperature_takes_a_whole_number_of_mireds_from_150_to_500() {
    let (mut rig, id) = colour_equipment();
    for (body, mireds) in [
        (r#"{"value":250}"#, 250),
        (r#"{"value":"300"}"#, 300),
        (r#"{"value":150}"#, 150),
        (r#"{"value":500}"#, 500),
        (r#"{"value":370.0}"#, 370),
    ] {
        assert_eq!(
            commands(&mut rig, &id, "color_temp", body),
            Ok(vec![Command::MoveToColorTemperature(mireds)]),
            "{body:?}"
        );
    }
    for body in [
        r#"{"value":149}"#,
        r#"{"value":501}"#,
        r#"{"value":300.5}"#,
        r#"{"value":"abc"}"#,
        r#"{"value":{}}"#,
        r#"{"value":null}"#,
        r#"{"value":true}"#,
        r#"{}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "color_temp", body),
            invalid("color_temp"),
            "{body:?}"
        );
    }
}

#[test]
fn a_colour_with_x_and_y_is_a_move_to_color() {
    let (mut rig, id) = colour_equipment();
    assert_eq!(
        commands(&mut rig, &id, "color", r#"{"value":{"x":0.2,"y":0.6}}"#),
        Ok(vec![Command::MoveToColor { x: 13107, y: 39321 }])
    );
    // The largest valid value is 0xFEFF.
    assert_eq!(
        commands(&mut rig, &id, "color", r#"{"value":{"x":1,"y":0}}"#),
        Ok(vec![Command::MoveToColor { x: 0xFEFF, y: 0 }])
    );
}

#[test]
fn a_colour_with_hue_and_saturation_is_a_move_to_hue_and_saturation() {
    let (mut rig, id) = colour_equipment();
    assert_eq!(
        commands(
            &mut rig,
            &id,
            "color",
            r#"{"value":{"hue":120,"saturation":100}}"#
        ),
        Ok(vec![Command::MoveToHueSaturation {
            hue: 85,
            saturation: 254
        }])
    );
    assert_eq!(
        commands(
            &mut rig,
            &id,
            "color",
            r#"{"value":{"hue":360,"saturation":0}}"#
        ),
        Ok(vec![Command::MoveToHueSaturation {
            hue: 254,
            saturation: 0
        }])
    );
}

#[test]
fn a_colour_with_both_forms_is_a_move_to_color_and_other_fields_are_ignored() {
    let (mut rig, id) = colour_equipment();
    assert_eq!(
        commands(
            &mut rig,
            &id,
            "color",
            r#"{"value":{"x":0.2,"y":0.6,"hue":120,"saturation":100,"z":3}}"#
        ),
        Ok(vec![Command::MoveToColor { x: 13107, y: 39321 }])
    );
    // An incomplete or invalid XY pair beside a valid hue and saturation: the hue and saturation.
    for body in [
        r#"{"value":{"x":0.2,"hue":120,"saturation":100}}"#,
        r#"{"value":{"x":1.5,"y":0,"hue":120,"saturation":100}}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "color", body),
            Ok(vec![Command::MoveToHueSaturation {
                hue: 85,
                saturation: 254
            }]),
            "{body:?}"
        );
    }
}

#[test]
fn a_colour_that_is_incomplete_out_of_range_or_not_an_object_is_a_400() {
    let (mut rig, id) = colour_equipment();
    for body in [
        r#"{"value":{"x":0.2}}"#,
        r#"{"value":{"y":0.2}}"#,
        r#"{"value":{"x":1.5,"y":0}}"#,
        r#"{"value":{"x":-0.1,"y":0}}"#,
        r#"{"value":{"x":"0.2","y":0.6}}"#,
        r#"{"value":{"hue":10}}"#,
        r#"{"value":{"hue":361,"saturation":10}}"#,
        r#"{"value":{"hue":10,"saturation":101}}"#,
        r#"{"value":{}}"#,
        r#"{"value":null}"#,
        r#"{"value":"red"}"#,
        r#"{"value":5}"#,
        r#"{}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "color", body),
            invalid("color"),
            "{body:?}"
        );
    }
}

#[test]
fn state_and_brightness_on_the_colour_bulb_are_unchanged() {
    let (mut rig, id) = colour_equipment();
    assert_eq!(
        commands(&mut rig, &id, "state", r#"{"value":true}"#),
        Ok(vec![Command::On])
    );
    assert_eq!(
        commands(&mut rig, &id, "brightness", r#"{"value":200}"#),
        Ok(vec![Command::MoveToLevel(200)])
    );
}

fn colour_sim(last: u8, nwk: u16) -> SimDevice {
    let mut wire = eui(last);
    wire.reverse();
    let mut device = SimDevice::of_kind(Kind::ColorLight, wire, None, None);
    device.nwk = nwk;
    device.auto_join = true;
    device
}

/// The Color Control commands the host sent, in order.
fn colour_sends(h: &Harness) -> Vec<SentMessage> {
    h.ncp
        .borrow()
        .sent
        .iter()
        .filter(|m| m.profile == 0x0104 && m.cluster == 0x0300 && m.message[0] & 0x03 == 0x01)
        .cloned()
        .collect()
}

#[test]
fn a_colour_order_is_sent_to_a_bulb_that_is_off_and_the_simulated_bulb_applies_it() {
    let mut h = paired(vec![colour_sim(0x7C, 0x2002)]);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let wait = queue
        .push_waited(
            request(vec![to(
                0x7C,
                None,
                Command::MoveToColor { x: 13107, y: 39321 },
            )]),
            T0 + h.clock.get(),
        )
        .unwrap();
    let mut runner = OrderRunner::new();
    let mut events = Vec::new();
    let end = h.clock.get() + 3_000;
    while h.clock.get() < end {
        events.extend(h.radio.poll_pairing().unwrap());
        runner.step(&mut h.radio, &queue, T0 + h.clock.get());
    }
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    let sent = colour_sends(&h);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].message[2..],
        [0x07, 0x33, 0x33, 0x99, 0x99, 0x00, 0x00, 0x00, 0x00]
    );
    // The read-back tells the colour was applied and the bulb is still off.
    let measures: Vec<(&str, solite_core::radio::measures::Value)> = events
        .iter()
        .filter_map(|e| match e {
            solite_core::radio::PairingEvent::Measures(m) => Some(m.measures.clone()),
            _ => None,
        })
        .flatten()
        .map(|m| (m.kind, m.value))
        .collect();
    use solite_core::radio::measures::Value as Measured;
    assert!(
        measures.contains(&("color_x", Measured::Number(0.2))),
        "{measures:?}"
    );
    assert!(
        measures.contains(&("color_y", Measured::Number(0.6))),
        "{measures:?}"
    );
    assert!(
        measures.contains(&("on_off_state", Measured::Bool(false))),
        "{measures:?}"
    );
}

#[test]
fn a_bulb_that_refuses_a_colour_command_is_a_502_with_the_status_and_a_silent_one_did_not_answer() {
    let command = Command::MoveToColorTemperature(250);
    let mut h = paired(vec![colour_sim(0x7C, 0x2002)]);
    h.ncp.borrow_mut().devices[0].refuse_commands = Some(0x81);
    let queue = Home::new(T0).orders().clone();
    let wait = queue
        .push_waited(request(vec![to(0x7C, None, command)]), T0 + h.clock.get())
        .unwrap();
    let mut runner = OrderRunner::new();
    run_until(&mut h, &mut runner, &queue, 3_000, |_| false);
    assert_eq!(
        wait.wait(std::time::Duration::from_millis(1)),
        Err("device refused the command (status 0x81)".to_string())
    );

    let mut h = paired(vec![colour_sim(0x7C, 0x2002)]);
    h.ncp.borrow_mut().devices[0].silent = true;
    let queue = Home::new(T0).orders().clone();
    let wait = queue
        .push_waited(request(vec![to(0x7C, None, command)]), T0 + h.clock.get())
        .unwrap();
    let mut runner = OrderRunner::new();
    run_until(&mut h, &mut runner, &queue, 14_000, |_| false);
    assert_eq!(
        wait.wait(std::time::Duration::from_millis(1)),
        Err("device did not answer".to_string())
    );
}

/// A thermostat: the Thermostat cluster (spec 051).
fn thermostat_equipment() -> (Rig, String) {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let e = eui(0x7D);
    rig.home.devices.announced(e, 0x8D, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some("THM01"), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[0x0201], rig.now, &mut *rig.random)
        .unwrap();
    let device = rig.device(0x7D);
    let id = rig.equipment("Thermostat", "thermostat", &zone, &[&device]);
    (rig, id)
}

#[test]
fn a_thermostats_setpoint_is_a_write_of_the_heating_setpoint_in_hundredths() {
    let (mut rig, id) = thermostat_equipment();
    for (body, hundredths) in [
        (r#"{"value":20.5}"#, 2050),
        (r#"{"value":5}"#, 500),
        (r#"{"value":30}"#, 3000),
        (r#"{"value":19}"#, 1900),
    ] {
        assert_eq!(
            commands(&mut rig, &id, "setpoint", body),
            Ok(vec![Command::WriteHeatingSetpoint(hundredths)]),
            "{body:?}"
        );
    }
}

#[test]
fn a_thermostat_refuses_a_setpoint_out_of_5_to_30_or_not_a_number() {
    let (mut rig, id) = thermostat_equipment();
    for body in [
        r#"{"value":4}"#,
        r#"{"value":31}"#,
        r#"{"value":"a"}"#,
        r#"{"value":true}"#,
        r#"{}"#,
    ] {
        assert_eq!(
            commands(&mut rig, &id, "setpoint", body),
            Err((400, "Invalid value for setpoint".to_string())),
            "{body:?}"
        );
    }
}

// ---- A gate's press (spec 091): the runner tells the queue which `command` orders succeeded ----

/// A request of an order on this alias, for this equipment.
fn request_on(equipment: solite_core::devices::Id, alias: &str, last: u8) -> OrderRequest {
    OrderRequest {
        equipment,
        alias: alias.to_string(),
        value: serde_json::Value::Null,
        source: None,
        commands: vec![to(last, None, Command::On)],
        ordered: None,
    }
}

#[test]
fn a_gates_command_with_no_value_on_a_boolean_relay_is_a_single_on() {
    let mut rig = Rig::new();
    let zone = rig.zone("Gate");
    let relay = rig.relay(0x7A);
    let gate = rig.equipment("Gate", "gate", &zone, &[&relay]);
    assert_eq!(
        commands(&mut rig, &gate, "command", "{}"),
        Ok(vec![Command::On])
    );
    assert_eq!(
        commands(&mut rig, &gate, "command", r#"{"value":null}"#),
        Ok(vec![Command::On])
    );
}

#[test]
fn a_successful_order_on_command_reaches_the_queues_finished_list_and_the_list_is_emptied_by_a_read()
 {
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let gate = solite_core::devices::Id::from_random([7; 16]);
    let wait = queue
        .push_waited(request_on(gate, "command", 0x7A), T0 + h.clock.get())
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 500);
    // The relay answered by default: the order succeeded.
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    assert_eq!(queue.take_finished_commands(), vec![gate]);
    assert!(queue.take_finished_commands().is_empty());
}

#[test]
fn an_order_on_another_alias_leaves_the_finished_list_empty_as_before() {
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let id = solite_core::devices::Id::from_random([8; 16]);
    let wait = queue
        .push_waited(request_on(id, "state", 0x7A), T0 + h.clock.get())
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 500);
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    assert!(queue.take_finished_commands().is_empty());
}

#[test]
fn a_failed_order_on_command_leaves_nothing_in_the_finished_list() {
    let mut h = paired(vec![relay(0x7A, 0x2001)]);
    h.ncp.borrow_mut().devices[0].refuse_commands = Some(0x81);
    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let gate = solite_core::devices::Id::from_random([9; 16]);
    let wait = queue
        .push_waited(request_on(gate, "command", 0x7A), T0 + h.clock.get())
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 500);
    assert!(wait.wait(std::time::Duration::from_millis(1)).is_err());
    assert!(queue.take_finished_commands().is_empty());
}

#[test]
fn the_finished_list_never_grows_past_max_orders_and_drops_the_oldest() {
    let queue = OrderQueue::new();
    let ids: Vec<_> = (1..=5u8)
        .map(|n| solite_core::devices::Id::from_random([n; 16]))
        .collect();
    for id in &ids {
        queue.note_command_done(*id);
    }
    let kept = queue.take_finished_commands();
    assert_eq!(kept.len(), solite_core::orders::MAX_ORDERS);
    assert_eq!(kept, ids[ids.len() - solite_core::orders::MAX_ORDERS..]);
}

// ---- Spec 094: a ventilation's `speed` order ----

use solite_core::equipments::OrderBinding;
use solite_core::orders::{OrderStep, OrderedSteps, prepare, prepare_speed};

fn on_off(commands: &[DeviceCommand]) -> Vec<(u8, bool)> {
    commands
        .iter()
        .map(|c| {
            let relay = c.eui64[7];
            let on = match c.command {
                Command::On => true,
                Command::Off => false,
                ref other => panic!("{other:?}"),
            };
            (relay, on)
        })
        .collect()
}

fn id_of(rig: &mut Rig, device: &str, list: &str, key: &str) -> String {
    let (_, body) = rig.get(&format!("/api/v1/devices/{device}"));
    body[list]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["key"] == key)
        .map(|d| d["id"].as_str().unwrap().to_string())
        .unwrap()
}

/// Binds the device's `state` order under `alias` (and its data too) in the equipment.
fn bind_relay(rig: &mut Rig, equipment: &str, device: &str, alias: &str) {
    let order = id_of(rig, device, "orders", "state");
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{equipment}/order-bindings"),
        json!({"deviceOrderId": order, "alias": alias}),
    );
    assert_eq!(status, 201, "{body}");
}

/// The equipment's order bindings plus a second relay's under an alias that is taken. An alias
/// is unique in an equipment (the API refuses it, a load repairs it), so such a role is built by
/// hand and goes through `prepare_speed`, the function `prepare` calls.
fn with_also(rig: &mut Rig, equipment: &str, extra: &[(u8, &str)]) -> Vec<OrderBinding> {
    let mut bindings = rig
        .home
        .equipments()
        .get(equipment)
        .unwrap()
        .order_bindings
        .clone();
    for (last, alias) in extra {
        let device = rig.relay(*last);
        let order = id_of(rig, &device, "orders", "state");
        bindings.push(OrderBinding {
            id: solite_core::devices::Id::from_random([*last; 16]),
            device_order_id: solite_core::devices::Id::parse(&order).unwrap(),
            alias: solite_core::equipments::Alias::new(alias),
        });
    }
    bindings
}

fn speed_of(
    rig: &Rig,
    id: &str,
    bindings: &[OrderBinding],
    value: Value,
) -> Result<OrderRequest, (u16, String)> {
    let equipment = solite_core::devices::Id::parse(id).unwrap();
    prepare_speed(&rig.home.devices, bindings, equipment, &value).map_err(|e| (e.status, e.message))
}

/// A ventilation of relays 0x7A (`low`) and, when `two`, 0x7B (`high`): its id and the rig.
fn vmc_rig(two: bool) -> (Rig, String) {
    let mut rig = Rig::new();
    let zone = rig.zone("Attic");
    let low = rig.relay(0x7A);
    let id = rig.equipment("Ventilation", "vmc", &zone, &[&low]);
    if two {
        let high = rig.relay(0x7B);
        bind_relay(&mut rig, &id, &high, "high");
    }
    (rig, id)
}

fn speed(rig: &Rig, id: &str, value: Value) -> Result<OrderRequest, (u16, String)> {
    prepare(&rig.home, id, "speed", &value).map_err(|e| (e.status, e.message))
}

fn queued_count(rig: &Rig) -> usize {
    rig.home.orders().len()
}

#[test]
fn a_speed_order_on_two_relays_is_one_ordered_request_break_before_make() {
    let (rig, id) = vmc_rig(true);
    let request = speed(&rig, &id, json!("v2")).unwrap();
    assert_eq!(request.alias, "speed");
    assert_eq!(request.value, json!("v2"));
    assert_eq!(on_off(&request.commands), [(0x7A, false), (0x7B, true)]);
    let step = |high, value| OrderStep {
        high,
        value,
        commands: 1,
    };
    assert_eq!(
        request.ordered,
        OrderedSteps::new(&[step(false, false), step(true, true)])
    );
    assert_eq!(queued_count(&rig), 0, "prepare queues nothing");
}

#[test]
fn off_and_v1_are_the_steps_of_sowels_plan_whatever_the_present_state() {
    let (rig, id) = vmc_rig(true);
    let off = speed(&rig, &id, json!("off")).unwrap();
    assert_eq!(on_off(&off.commands), [(0x7B, false), (0x7A, false)]);
    let v1 = speed(&rig, &id, json!(true)).unwrap();
    assert_eq!(v1.value, json!("v1"));
    assert_eq!(on_off(&v1.commands), [(0x7B, false), (0x7A, true)]);
}

#[test]
fn a_role_bound_to_two_devices_is_one_step_with_two_commands_after_the_other_roles_break() {
    let (mut rig, id) = vmc_rig(true);
    let bindings = with_also(&mut rig, &id, &[(0x7C, "low")]);
    let request = speed_of(&rig, &id, &bindings, json!("v1")).unwrap();
    assert_eq!(
        on_off(&request.commands),
        [(0x7B, false), (0x7A, true), (0x7C, true)]
    );
    let steps = request.ordered.unwrap();
    assert_eq!(
        steps
            .as_slice()
            .iter()
            .map(|s| (s.alias(), s.commands))
            .collect::<Vec<_>>(),
        [("high", 1), ("low", 2)]
    );
}

#[test]
fn a_gone_device_is_skipped_and_a_role_with_every_device_gone_is_a_step_with_no_command() {
    let (mut rig, id) = vmc_rig(true);
    let mut bindings = with_also(&mut rig, &id, &[(0x7C, "low")]);
    // A binding whose device order does not exist any more: its command is skipped.
    let gone = |n: u8| solite_core::devices::Id::from_random([n; 16]);
    let first_low = bindings.iter_mut().find(|b| b.alias == "low").unwrap();
    first_low.device_order_id = gone(9);
    let request = speed_of(&rig, &id, &bindings, json!("v1")).unwrap();
    assert_eq!(on_off(&request.commands), [(0x7B, false), (0x7C, true)]);
    // Every device of `low` gone: a step with no command; the order is still prepared.
    for binding in bindings.iter_mut().filter(|b| b.alias == "low") {
        binding.device_order_id = gone(8);
    }
    let request = speed_of(&rig, &id, &bindings, json!("v1")).unwrap();
    assert_eq!(on_off(&request.commands), [(0x7B, false)]);
    let steps = request.ordered.unwrap();
    assert_eq!(
        steps
            .as_slice()
            .iter()
            .map(|s| (s.alias(), s.value, s.commands))
            .collect::<Vec<_>>(),
        [("high", false, 1), ("low", true, 0)]
    );
}

#[test]
fn v2_without_a_high_relay_is_a_400_and_nothing_is_queued() {
    let (rig, id) = vmc_rig(false);
    assert_eq!(
        speed(&rig, &id, json!("v2")).map(|_| ()),
        Err((
            400,
            "This VMC has no high-speed relay: V2 is unavailable".to_string()
        ))
    );
    assert_eq!(queued_count(&rig), 0);
    // One relay: off and on.
    let off = speed(&rig, &id, json!(false)).unwrap();
    assert_eq!(on_off(&off.commands), [(0x7A, false)]);
    let on = speed(&rig, &id, json!("on")).unwrap();
    assert_eq!(on_off(&on.commands), [(0x7A, true)]);
}

#[test]
fn a_missing_low_binding_is_a_404_before_the_break_step_is_resolved_and_nothing_is_queued() {
    let mut rig = Rig::new();
    let zone = rig.zone("Attic");
    let id = rig.equipment("Ventilation", "vmc", &zone, &[]);
    let high = rig.relay(0x7B);
    bind_relay(&mut rig, &id, &high, "high");
    assert_eq!(
        speed(&rig, &id, json!("v2")).map(|_| ()),
        Err((404, "Order alias not found: low".to_string()))
    );
    assert_eq!(
        speed(&rig, &id, json!("v1")).map(|_| ()),
        Err((404, "Order alias not found: low".to_string()))
    );
    // `off` with a `low` missing and a `high` present: the `high` break step would come first.
    assert_eq!(
        speed(&rig, &id, json!("off")).map(|_| ()),
        Err((404, "Order alias not found: low".to_string()))
    );
    assert_eq!(queued_count(&rig), 0);
}

#[test]
fn a_relay_order_that_is_not_boolean_is_a_400_before_anything_is_sent() {
    let mut rig = Rig::new();
    let zone = rig.zone("Attic");
    let id = rig.equipment("Ventilation", "vmc", &zone, &[]);
    let dim = dimmer(&mut rig, 0x7D);
    let order = id_of(&mut rig, &dim, "orders", "brightness");
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/order-bindings"),
        json!({"deviceOrderId": order, "alias": "low"}),
    );
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        speed(&rig, &id, json!("v1")).map(|_| ()),
        Err((400, "Invalid value for low".to_string()))
    );
    assert_eq!(queued_count(&rig), 0);
}

#[test]
fn a_disabled_ventilation_is_a_400_an_unknown_one_a_404_and_a_wrong_speed_a_400() {
    let (mut rig, id) = vmc_rig(true);
    assert_eq!(
        speed(&rig, "no-such-equipment", json!("v1")).map(|_| ()),
        Err((404, "Equipment not found".to_string()))
    );
    for value in [json!(null), json!(3), json!("fast")] {
        let error = speed(&rig, &id, value).unwrap_err();
        assert_eq!(error.0, 400);
        assert!(error.1.starts_with("Invalid VMC speed: "), "{error:?}");
        assert!(error.1.ends_with(" (expected off, v1 or v2)"), "{error:?}");
    }
    assert!(speed(&rig, &id, json!("V2 ")).is_ok(), "spaces and case");
    let (status, _) = rig.put(
        &format!("/api/v1/equipments/{id}"),
        json!({"enabled": false}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        speed(&rig, &id, json!("v1")).map(|_| ()),
        Err((400, "Equipment is disabled".to_string()))
    );
}

#[test]
fn an_order_on_low_or_high_or_on_any_other_alias_is_the_ordinary_parallel_request() {
    let (rig, id) = vmc_rig(true);
    for alias in ["low", "high"] {
        let request = prepare(&rig.home, &id, alias, &json!(true)).unwrap();
        assert_eq!(request.ordered, None, "{alias}");
        assert_eq!(request.commands.len(), 1);
        assert_eq!(request.alias, alias);
        assert_eq!(request.value, json!(true), "the value as given");
    }
    // `speed` on a type that is not a ventilation is an ordinary alias.
    let (mut rig, light) = light();
    assert_eq!(
        prepare(&rig.home, &light, "speed", &json!(1))
            .map(|_| ())
            .map_err(|e| (e.status, e.message)),
        Err((404, "Order alias not found: speed".to_string()))
    );
    let _ = &mut rig;
    assert_eq!(
        prepare(&rig.home, &light, "state", &json!(1))
            .unwrap()
            .ordered,
        None
    );
}

#[test]
fn a_ventilation_with_eight_order_bindings_is_one_request_of_at_most_eight_commands() {
    let (mut rig, id) = vmc_rig(true);
    let more: Vec<(u8, &str)> = vec![
        (0x7C, "low"),
        (0x7D, "low"),
        (0x7E, "low"),
        (0x7F, "high"),
        (0x80, "high"),
        (0x81, "high"),
    ];
    let bindings = with_also(&mut rig, &id, &more);
    assert_eq!(bindings.len(), 8);
    let request = speed_of(&rig, &id, &bindings, json!("off")).unwrap();
    assert_eq!(request.commands.len(), 8);
    assert_eq!(
        request
            .ordered
            .unwrap()
            .as_slice()
            .iter()
            .map(|s| usize::from(s.commands))
            .sum::<usize>(),
        8
    );
}

// ---- Spec 094: the runner sends an ordered request one command at a time ----

use std::time::Duration;

/// A ventilation of relays 0x7A (`low`, 0x2001) and 0x7B (`high`, 0x2002) with the radio they
/// are paired on, and a client of the home's events.
struct Vent {
    rig: Rig,
    id: String,
    h: Harness,
    runner: OrderRunner,
    hub: solite_core::live::LiveHandle,
    client: u64,
}

fn vent() -> Vent {
    let (rig, id) = vmc_rig(true);
    let h = paired(vec![relay(0x7A, 0x2001), relay(0x7B, 0x2002)]);
    let (hub, client) = listening(&rig.home);
    Vent {
        rig,
        id,
        h,
        runner: OrderRunner::new(),
        hub,
        client,
    }
}

/// A request with the radio's own addresses (the rig's relays all have the same address).
fn on_radio(mut request: OrderRequest) -> OrderRequest {
    for command in &mut request.commands {
        command.nwk = None;
    }
    request
}

impl Vent {
    fn speed(&mut self, value: Value) -> solite_core::orders::OrderWait {
        let request = on_radio(speed(&self.rig, &self.id, value).unwrap());
        self.push(request)
    }

    fn push(&mut self, request: OrderRequest) -> solite_core::orders::OrderWait {
        self.rig
            .home
            .orders()
            .push_waited(request, T0 + self.h.clock.get())
            .unwrap()
    }

    fn queue(&self) -> OrderQueue {
        self.rig.home.orders().clone()
    }

    fn run(&mut self, ms: u64) {
        let queue = self.queue();
        run_until(&mut self.h, &mut self.runner, &queue, ms, |_| false);
    }

    /// Runs until `count` commands were sent (or 3 s passed).
    fn run_to_sends(&mut self, count: usize) {
        let queue = self.queue();
        run_until(&mut self.h, &mut self.runner, &queue, 3_000, |h| {
            command_sends(h).len() >= count
        });
    }

    /// Who got which command, in the order sent: (relay's address, on).
    fn sends(&self) -> Vec<(u16, bool)> {
        command_sends(&self.h)
            .iter()
            .map(|m| (m.destination, m.message[2] == 0x01))
            .collect()
    }

    fn silent(&mut self, relay: usize) {
        self.h.ncp.borrow_mut().devices[relay].silent = true;
    }

    /// The device answers the command last sent to it, with a Default Response of this status.
    fn answer(&mut self, destination: u16, status: u8) {
        let sent = command_sends(&self.h)
            .iter()
            .rev()
            .find(|m| m.destination == destination)
            .cloned()
            .unwrap();
        self.h.ncp.borrow_mut().inject(
            destination,
            0x0104,
            0x0006,
            1,
            &default_response(&sent, status),
        );
    }

    /// The events since the last call: (type, alias, value, flags) as written.
    fn events(&self) -> Vec<Value> {
        events_of(&self.hub, self.client)
    }
}

fn shown(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|e| {
            let mut text = format!(
                "{} {} {}",
                e["type"].as_str().unwrap(),
                e["orderAlias"].as_str().or(e["alias"].as_str()).unwrap(),
                e["value"]
            );
            if let Some(part) = e.get("partOf") {
                text += &format!(" partOf={part}");
            }
            if e.get("composite").is_some() {
                text += " composite";
            }
            if let Some(error) = e.get("error") {
                text += &format!(" error={error}");
            }
            text
        })
        .collect()
}

const WAIT: Duration = Duration::from_millis(1);

#[test]
fn the_second_step_is_sent_only_when_the_first_was_answered_and_the_events_follow_sowels() {
    let mut v = vent();
    // `v1`: `high` off (0x2002), then `low` on (0x2001). The first relay stays silent for now.
    v.silent(1);
    let wait = v.speed(json!("v1"));
    v.run(1_500);
    assert_eq!(v.sends(), [(0x2002, false)], "the make is not sent yet");
    assert!(v.events().is_empty());
    v.answer(0x2002, 0);
    v.run(1_500);
    assert_eq!(v.sends(), [(0x2002, false), (0x2001, true)]);
    assert_eq!(wait.wait(WAIT), Ok(()));
    let events = v.events();
    assert_eq!(
        shown(&events),
        [
            "equipment.order.executed high false partOf=\"speed\"",
            "equipment.order.executed low true partOf=\"speed\"",
            "equipment.order.executed speed \"v1\" composite",
            "equipment.data.changed speed \"v1\"",
        ]
    );
    // The data event has no `previous`; the summary carries the equipment and no source.
    assert!(events[3].get("previous").is_none(), "{events:?}");
    assert_eq!(events[2]["equipmentId"], v.id.as_str());
    assert!(events[2].get("source").is_none());
    assert!(events[0].get("composite").is_none());
}

#[test]
fn a_failure_at_the_first_step_sends_nothing_more_and_is_a_failed_event_on_the_role_only() {
    let mut v = vent();
    v.silent(1);
    let wait = v.speed(json!("v1"));
    v.run_to_sends(1);
    v.answer(0x2002, 0x81);
    v.run(1_000);
    let result = wait.wait(WAIT);
    let reason = result.unwrap_err();
    assert!(reason.starts_with("device refused the command"), "{reason}");
    assert_eq!(v.sends(), [(0x2002, false)], "the make is never sent");
    let events = v.events();
    assert_eq!(
        shown(&events),
        [format!(
            "equipment.order.failed high false error={:?}",
            reason
        )]
    );
    assert!(v.queue().is_empty());
}

#[test]
fn a_failure_at_the_second_step_is_not_a_success_though_one_device_took_the_order() {
    let mut v = vent();
    v.silent(0);
    let wait = v.speed(json!("v1"));
    v.run_to_sends(2);
    assert_eq!(v.sends(), [(0x2002, false), (0x2001, true)]);
    v.answer(0x2001, 0x81);
    v.run(1_000);
    let reason = wait.wait(WAIT).unwrap_err();
    assert!(reason.starts_with("device refused the command"), "{reason}");
    assert_eq!(
        shown(&v.events()),
        [
            "equipment.order.executed high false partOf=\"speed\"".to_string(),
            format!("equipment.order.failed low true error={reason:?}"),
            "equipment.order.executed high false composite".to_string(),
        ],
        "no failed event on speed, no summary, no data event"
    );
}

#[test]
fn a_deadline_that_passes_between_the_steps_never_sends_the_make_step() {
    let mut v = vent();
    v.silent(1);
    let wait = v.speed(json!("v1"));
    v.run_to_sends(1);
    // The break is acknowledged, and the order's 12 s are over when the runner reads it.
    v.answer(0x2002, 0);
    v.h.radio.poll_pairing().unwrap();
    let queue = v.queue();
    v.runner
        .step(&mut v.h.radio, &queue, T0 + v.h.clock.get() + DEADLINE_MS);
    assert_eq!(
        wait.wait(WAIT),
        Err("device did not answer".to_string()),
        "the make was never sent"
    );
    assert_eq!(v.sends(), [(0x2002, false)]);
    assert_eq!(
        shown(&v.events()),
        [
            "equipment.order.executed high false partOf=\"speed\"",
            "equipment.order.executed high false composite",
        ]
    );
}

#[test]
fn a_step_list_longer_than_the_commands_fails_the_order_and_sends_nothing() {
    let mut v = vent();
    let equipment = solite_core::devices::Id::parse(&v.id).unwrap();
    let request = OrderRequest {
        equipment,
        alias: "speed".to_string(),
        value: json!("v1"),
        source: None,
        commands: Vec::new(),
        ordered: OrderedSteps::new(&[OrderStep {
            high: false,
            value: true,
            commands: 2,
        }]),
    };
    let wait = v.push(request);
    v.run(500);
    assert_eq!(wait.wait(WAIT), Err("Invalid ordered request".to_string()));
    assert!(v.sends().is_empty());
    assert!(!v.runner.busy());
}

#[test]
fn a_wait_dropped_after_the_first_step_stops_the_order_before_the_second() {
    let mut v = vent();
    v.silent(1);
    let wait = v.speed(json!("v1"));
    v.run_to_sends(1);
    drop(wait);
    v.answer(0x2002, 0);
    v.run(1_500);
    assert_eq!(v.sends(), [(0x2002, false)]);
    assert!(v.queue().is_empty());
    assert!(!v.runner.busy());
}

#[test]
fn an_ordered_request_with_no_command_is_done_and_its_summary_and_speed_are_told() {
    let mut v = vent();
    let equipment = solite_core::devices::Id::parse(&v.id).unwrap();
    let request = OrderRequest {
        equipment,
        alias: "speed".to_string(),
        value: json!("off"),
        source: None,
        commands: Vec::new(),
        ordered: OrderedSteps::new(&[OrderStep {
            high: false,
            value: false,
            commands: 0,
        }]),
    };
    let wait = v.push(request);
    v.run(500);
    assert_eq!(wait.wait(WAIT), Ok(()));
    assert!(v.sends().is_empty());
    assert_eq!(
        shown(&v.events()),
        [
            "equipment.order.executed speed \"off\" composite",
            "equipment.data.changed speed \"off\"",
        ]
    );
}

#[test]
fn an_unordered_order_of_two_devices_is_still_parallel_and_has_no_step_events() {
    let mut v = vent();
    let request = on_radio(prepare(&v.rig.home, &v.id, "low", &json!(true)).unwrap());
    let wait = v.push(request);
    v.run(1_000);
    assert_eq!(wait.wait(WAIT), Ok(()));
    let events = v.events();
    assert_eq!(shown(&events), ["equipment.order.executed low true"]);
    assert!(events[0].get("partOf").is_none() && events[0].get("composite").is_none());
}

#[test]
fn a_speed_order_is_one_request_against_the_bounds_of_the_api_and_of_the_core() {
    let v = vent();
    let queue = v.queue();
    let ordered = || on_radio(speed(&v.rig, &v.id, json!("v2")).unwrap());
    let _first = queue.push_waited(ordered(), T0).unwrap();
    let _second = queue.push_waited(ordered(), T0).unwrap();
    assert!(
        queue.push_waited(ordered(), T0).is_err(),
        "the third API order is busy"
    );
    assert_eq!(queue.len(), 2, "one request each, not one per step");
    // One per ventilation: a second order of the same one replaces the first.
    let of = |n: usize| OrderRequest {
        equipment: solite_core::devices::Id::from_random([u8::try_from(n).unwrap(); 16]),
        ..ordered()
    };
    for n in 0..solite_core::orders::MAX_UNATTENDED {
        queue.push_unattended(of(n), T0).unwrap();
    }
    assert!(queue.push_unattended(ordered(), T0).is_err());
}

#[test]
fn a_role_bound_to_two_devices_stops_when_one_refuses_and_the_next_make_is_never_sent() {
    let mut v = vent();
    let bindings = with_also(&mut v.rig, &v.id, &[(0x7C, "low")]);
    // Re-pair the third relay: a fresh radio with the three.
    v.h = paired(vec![
        relay(0x7A, 0x2001),
        relay(0x7B, 0x2002),
        relay(0x7C, 0x2003),
    ]);
    v.silent(2);
    // `v2`: `low` off on 0x7A and 0x7C, then `high` on 0x7B.
    let request = on_radio(speed_of(&v.rig, &v.id, &bindings, json!("v2")).unwrap());
    assert_eq!(
        on_off(&request.commands),
        [(0x7A, false), (0x7C, false), (0x7B, true)]
    );
    let wait = v.push(request);
    v.run_to_sends(2);
    v.answer(0x2003, 0x81);
    v.run(1_000);
    let reason = wait.wait(WAIT).unwrap_err();
    assert!(reason.starts_with("device refused the command"), "{reason}");
    assert_eq!(v.sends(), [(0x2001, false), (0x2003, false)]);
    assert_eq!(
        shown(&v.events()),
        [format!("equipment.order.failed low false error={reason:?}")]
    );
}

#[test]
fn the_api_order_overtakes_a_waiting_order_of_the_core_and_two_speed_orders_never_interleave() {
    let mut v = vent();
    // Order 1 (API, `v2`: 0x2001 off, 0x2002 on) is active, a mode's `low` on waits, then a
    // second API `off` arrives.
    v.silent(0);
    let first = v.speed(json!("v2"));
    v.run_to_sends(1);
    let mode_order = on_radio(prepare(&v.rig.home, &v.id, "low", &json!(true)).unwrap());
    v.rig
        .home
        .orders()
        .push_unattended(mode_order, T0 + v.h.clock.get())
        .unwrap();
    let second = v.speed(json!("off"));
    v.answer(0x2001, 0);
    v.h.ncp.borrow_mut().devices[0].silent = false;
    v.run(3_000);
    assert_eq!(first.wait(WAIT), Ok(()));
    assert_eq!(second.wait(WAIT), Ok(()));
    // Order 1's steps, then order 2's (`high` off, `low` off). The mode's `low` on came before the
    // second `off` of a person, which goes first: it is not sent, it would undo it.
    assert_eq!(
        v.sends(),
        [
            (0x2001, false),
            (0x2002, true),
            (0x2002, false),
            (0x2001, false),
        ]
    );
}

/// POSTs `speed` through the API's handler: the wait for the answer.
fn api_speed(v: &mut Vent, body: &str) -> solite_core::orders::OrderWait {
    let path = format!("/api/v1/equipments/{}/orders/speed", v.id);
    let reply = handle_stream(
        &mut v.rig.home,
        &Request {
            method: "POST",
            path: &path,
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: body.as_bytes(),
        },
        v.rig.now,
        &mut *v.rig.random,
    );
    match reply {
        Reply::Order(wait) => wait,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn the_speed_route_answers_200_success_or_502_with_the_reason() {
    let mut v = vent();
    let wait = api_speed(&mut v, r#"{"value":"v2"}"#);
    v.run(1_500);
    let ok = solite_core::api::order_response(wait);
    assert_eq!(ok.status, 200);
    assert_eq!(ok.body.as_deref(), Some(r#"{"success":true}"#));
    assert_eq!(v.sends(), [(0x2001, false), (0x2002, true)]);
    // A refusal of the first step: 502 with its reason, nothing after it sent.
    let mut v = vent();
    v.silent(0);
    let wait = api_speed(&mut v, r#"{"value":"v2"}"#);
    v.run_to_sends(1);
    v.answer(0x2001, 0x81);
    v.run(1_000);
    let failed = solite_core::api::order_response(wait);
    assert_eq!(failed.status, 502);
    assert!(
        failed
            .body
            .as_deref()
            .unwrap()
            .contains("device refused the command"),
        "{failed:?}"
    );
    assert_eq!(v.sends(), [(0x2001, false)]);
}

// ---- Two-output relays (spec 093) ----

/// The id of the data or order of a device with this key.
fn part_of(rig: &mut Rig, device: &str, list: &str, key: &str) -> String {
    let (status, body) = rig.get(&format!("/api/v1/devices/{device}"));
    assert_eq!(status, 200, "{body}");
    body[list]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["key"] == key)
        .unwrap_or_else(|| panic!("no {list} {key}"))["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// A light on/off bound the way the form binds it: this output's data and order under `state`.
fn light_on(rig: &mut Rig, device: &str, name: &str, key: &str) -> String {
    let zone = rig.zone(name);
    let (status, body) = rig.post(
        "/api/v1/equipments",
        json!({"name": name, "type": "light_onoff", "zoneId": zone}),
    );
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_str().unwrap().to_string();
    let data = part_of(rig, device, "data", key);
    let order = part_of(rig, device, "orders", key);
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/data-bindings"),
        json!({"deviceDataId": data, "alias": "state"}),
    );
    assert_eq!(status, 201, "{body}");
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/order-bindings"),
        json!({"deviceOrderId": order, "alias": "state"}),
    );
    assert_eq!(status, 201, "{body}");
    id
}

/// The commands an order queues, as (endpoint, command).
fn targets(rig: &mut Rig, equipment: &str, body: &str) -> Vec<(u8, Command)> {
    let path = format!("/api/v1/equipments/{equipment}/orders/state");
    let reply = handle_stream(
        &mut rig.home,
        &Request {
            method: "POST",
            path: &path,
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: body.as_bytes(),
        },
        rig.now,
        &mut *rig.random,
    );
    assert!(matches!(reply, Reply::Order(_)), "{reply:?}");
    let queued = rig.home.orders().take(rig.now).expect("queued");
    queued
        .request
        .commands
        .iter()
        .map(|c| (c.endpoint, c.command))
        .collect()
}

#[test]
fn an_order_bound_to_state_l2_goes_to_endpoint_2_whatever_the_route_says() {
    let mut rig = Rig::new();
    let duo = rig.duo(0x7C);
    let second = light_on(&mut rig, &duo, "Second", "state_l2");
    let first = light_on(&mut rig, &duo, "First", "state_l1");
    // The route holds endpoint 1, and a route of another endpoint changes nothing.
    assert_eq!(
        targets(&mut rig, &second, r#"{"value":true}"#),
        vec![(2, Command::On)]
    );
    assert_eq!(
        targets(&mut rig, &first, r#"{"value":false}"#),
        vec![(1, Command::Off)]
    );
    rig.home
        .devices
        .set_route(&solite_core::radio::RouteUpdate {
            eui64: eui(0x7C),
            nwk: 0x3001,
            endpoint: Some(3),
        });
    assert_eq!(
        targets(&mut rig, &second, r#"{"value":"toggle"}"#),
        vec![(2, Command::Toggle)]
    );
}

#[test]
fn an_order_bound_to_state_goes_to_the_route_endpoint_and_to_1_when_none_is_known() {
    let (mut rig, id) = light();
    assert_eq!(
        targets(&mut rig, &id, r#"{"value":true}"#),
        vec![(1, Command::On)]
    );
    rig.home
        .devices
        .set_route(&solite_core::radio::RouteUpdate {
            eui64: eui(0x7A),
            nwk: 0x3002,
            endpoint: Some(3),
        });
    assert_eq!(
        targets(&mut rig, &id, r#"{"value":true}"#),
        vec![(3, Command::On)]
    );
}

#[test]
fn an_invalid_value_for_an_output_is_a_400_with_the_alias() {
    let mut rig = Rig::new();
    let duo = rig.duo(0x7C);
    let first = light_on(&mut rig, &duo, "First", "state_l1");
    assert_eq!(
        commands(&mut rig, &first, "state", r#"{"value":"x"}"#),
        Err((400, "Invalid value for state".to_string()))
    );
}

#[test]
fn switching_the_second_output_of_a_simulated_duo_through_the_api_changes_state_l2_only() {
    use solite_core::radio::PairingEvent;
    // The device is paired through the radio, its events applied to the home as the host does.
    let mut device = SimDevice::of_kind(
        Kind::RelayDuo,
        [0x7C, 0x56, 0x34, 0x12, 0x00, 0x4B, 0x12, 0x00],
        None,
        None,
    );
    device.nwk = 0x2003;
    device.auto_join = true;
    let mut ncp = Ncp::recording();
    ncp.devices = vec![device];
    let mut h = harness(ncp);
    h.radio.identify().unwrap();
    h.radio
        .start_network(
            &NetworkSettings::default(),
            None,
            false,
            &mut scripted(),
            &mut |_| Ok(()),
        )
        .unwrap();
    h.radio.permit_join(180).unwrap();
    let mut rig = Rig::new();
    let end = h.clock.get() + 60_000;
    loop {
        let events: Vec<PairingEvent> = h.radio.poll_pairing().unwrap();
        for event in &events {
            rig.home
                .devices
                .apply(event, T0 + h.clock.get(), &mut *rig.random)
                .unwrap();
        }
        if !h.radio.pairing_busy() || h.clock.get() >= end {
            break;
        }
    }
    let duo = rig.device(0x7C);
    let second = light_on(&mut rig, &duo, "Second", "state_l2");

    // The order goes through the queue and the runner; the read-back reaches the registry.
    let path = format!("/api/v1/equipments/{second}/orders/state");
    let reply = handle_stream(
        &mut rig.home,
        &Request {
            method: "POST",
            path: &path,
            host: Some(HOST),
            port: PORT,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: br#"{"value":true}"#,
        },
        T0 + h.clock.get(),
        &mut *rig.random,
    );
    let Reply::Order(wait) = reply else {
        panic!("not an order: {reply:?}");
    };
    let queue = rig.home.orders().clone();
    let mut runner = OrderRunner::new();
    let end = h.clock.get() + 1_000;
    while h.clock.get() < end {
        let events: Vec<PairingEvent> = h.radio.poll_pairing().unwrap();
        for event in &events {
            rig.home
                .devices
                .apply(event, T0 + h.clock.get(), &mut *rig.random)
                .unwrap();
        }
        runner.step(&mut h.radio, &queue, T0 + h.clock.get());
    }
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    let item = rig.home.devices.by_eui64(&eui(0x7C)).unwrap();
    let value = |key: &str| {
        item.data
            .iter()
            .find(|d| &*d.key == key)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(value("state_l2"), json!(true));
    assert_eq!(value("state_l1"), Value::Null);
    // The On went to endpoint 2.
    let sent = command_sends(&h);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].destination_endpoint, 2);
}

// ---- One silent device and the others (audit 2026-12-29) ----

/// How many commands went to this node address.
fn sends_to(h: &Harness, nwk: u16) -> usize {
    command_sends(h)
        .iter()
        .filter(|m| m.destination == nwk)
        .count()
}

/// The commands sent to this node address, in order (0 off, 1 on).
fn commands_to(h: &Harness, nwk: u16) -> Vec<u8> {
    command_sends(h)
        .iter()
        .filter(|m| m.destination == nwk)
        .map(|m| m.message[2])
        .collect()
}

/// `count` paired relays 0x10, 0x11... at the addresses 0x2010, 0x2011...
fn many(count: u8) -> Harness {
    paired(
        (0..count)
            .map(|n| relay(0x10 + n, 0x2010 + u16::from(n)))
            .collect(),
    )
}

fn alias(n: u8) -> String {
    format!("state_{n}")
}

/// An order of its own alias for the relay `0x10 + n` of `many`.
fn order_for(n: u8, command: Command) -> OrderRequest {
    OrderRequest {
        alias: alias(n),
        ..request(vec![to(0x10 + n, None, command)])
    }
}

#[test]
fn a_silent_device_loses_and_delays_no_order_to_the_devices_behind_it() {
    let mut h = many(3);
    h.ncp.borrow_mut().devices[0].silent = true;
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    for n in 0..3 {
        queue
            .push_unattended(order_for(n, Command::Off), T0 + h.clock.get())
            .unwrap();
    }
    // The two others are served at once, the silent one still waited for.
    run(&mut h.radio, &mut runner, &queue, &h.clock, 1_000);
    assert_eq!((sends_to(&h, 0x2011), sends_to(&h, 0x2012)), (1, 1));
    assert!(runner.busy(), "the silent one is still waited for");
    run(&mut h.radio, &mut runner, &queue, &h.clock, 30_000);
    assert_eq!(sends_to(&h, 0x2010), 2, "one retry, no more");
    assert_eq!((sends_to(&h, 0x2011), sends_to(&h, 0x2012)), (1, 1));
    assert!(queue.is_empty() && !runner.busy());
}

#[test]
fn thirty_two_orders_with_fifteen_silent_devices_reach_every_other_device_once() {
    let mut h = many(32);
    for n in 0..15 {
        h.ncp.borrow_mut().devices[n].silent = true;
    }
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    let start = T0 + h.clock.get();
    // The silent ones first: the worst order.
    for n in 0..32 {
        queue
            .push_unattended(order_for(n, Command::On), start)
            .unwrap();
    }
    // Six at a time, 12 s each: the seventeen others are done in the third round.
    run(&mut h.radio, &mut runner, &queue, &h.clock, 40_000);
    for n in 15..32u16 {
        assert_eq!(sends_to(&h, 0x2010 + n), 1, "relay {n}");
    }
    for n in 0..15u16 {
        assert_eq!(sends_to(&h, 0x2010 + n), 2, "silent relay {n}");
    }
    assert!(queue.is_empty() && !runner.busy());
}

#[test]
fn an_order_of_the_api_is_sent_at_once_while_eight_silent_devices_are_waited_for() {
    let mut h = many(9);
    for n in 0..8 {
        h.ncp.borrow_mut().devices[n].silent = true;
    }
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    for n in 0..8 {
        queue
            .push_unattended(order_for(n, Command::On), T0 + h.clock.get())
            .unwrap();
    }
    run(&mut h.radio, &mut runner, &queue, &h.clock, 1_000);
    let wait = queue
        .push_waited(order_for(8, Command::On), T0 + h.clock.get())
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 1_000);
    assert_eq!(wait.wait(WAIT), Ok(()));
    assert_eq!(sends_to(&h, 0x2018), 1);
}

#[test]
fn two_orders_to_one_device_keep_their_order_and_the_second_waits_for_the_first() {
    let mut h = many(2);
    h.ncp.borrow_mut().devices[0].silent = true;
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    let now = T0 + h.clock.get();
    // Two aliases of one device: the second order does not replace the first.
    let second = OrderRequest {
        alias: "other".to_string(),
        ..request(vec![to(0x10, None, Command::Off)])
    };
    queue
        .push_unattended(order_for(0, Command::On), now)
        .unwrap();
    queue.push_unattended(second, now).unwrap();
    queue
        .push_unattended(order_for(1, Command::On), now)
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 4_000);
    assert_eq!(commands_to(&h, 0x2010), [1], "the second one waits");
    assert_eq!(commands_to(&h, 0x2011), [1], "another device does not");
    run(&mut h.radio, &mut runner, &queue, &h.clock, 30_000);
    assert_eq!(commands_to(&h, 0x2010), [1, 1, 0, 0]);
}

#[test]
fn an_order_nobody_waits_for_has_its_twelve_seconds_from_the_moment_it_is_taken() {
    let mut h = many(1);
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    let early = T0 + h.clock.get();
    queue
        .push_unattended(order_for(0, Command::On), early)
        .unwrap();
    // The radio starts a minute after the recipes gave their first orders.
    h.clock.set(h.clock.get() + 60_000);
    run(&mut h.radio, &mut runner, &queue, &h.clock, 1_000);
    assert_eq!(sends_to(&h, 0x2010), 1);
}

#[test]
fn an_older_order_of_the_core_never_lands_after_a_newer_one_of_the_same_alias() {
    let mut h = many(2);
    h.ncp.borrow_mut().devices[1].silent = true;
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    // The lamp is busy with another order: the recipe's OFF waits behind it.
    let other = OrderRequest {
        alias: "other".to_string(),
        ..request(vec![to(0x11, None, Command::On)])
    };
    queue.push_unattended(other, T0 + h.clock.get()).unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 1_000);
    queue
        .push_unattended(order_for(1, Command::Off), T0 + h.clock.get())
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 1_000);
    let wait = queue
        .push_waited(order_for(1, Command::On), T0 + h.clock.get())
        .unwrap();
    h.ncp.borrow_mut().devices[1].silent = false;
    run(&mut h.radio, &mut runner, &queue, &h.clock, 20_000);
    assert_eq!(wait.wait(WAIT), Ok(()));
    let sent = commands_to(&h, 0x2011);
    assert_eq!(sent.last(), Some(&1), "the newest order wins: {sent:?}");
    assert!(!sent.contains(&0), "the old OFF is not sent: {sent:?}");
    assert!(queue.is_empty());
}

/// What the lamp got when an order of a recipe waits behind another one and a person's comes then:
/// after the first one's `On`.
fn after_a_persons_order(waiting: Command, person: Command) -> Vec<(u16, u8)> {
    let mut wire = eui(0x11);
    wire.reverse();
    let mut lamp = SimDevice::of_kind(Kind::Dimmer, wire, None, None);
    lamp.nwk = 0x2011;
    lamp.auto_join = true;
    let mut h = paired(vec![lamp]);
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    let on_alias = |alias: &str, command| OrderRequest {
        alias: alias.to_string(),
        ..order_for(1, command)
    };
    let now = T0 + h.clock.get();
    queue
        .push_unattended(on_alias("first", Command::On), now)
        .unwrap();
    runner.step(&mut h.radio, &queue, now);
    queue
        .push_unattended(on_alias("state", waiting), now)
        .unwrap();
    let wait = queue
        .push_waited(on_alias("brightness", person), now)
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 20_000);
    assert_eq!(wait.wait(WAIT), Ok(()));
    assert!(queue.is_empty());
    let ncp = h.ncp.borrow();
    let sent = ncp
        .sent
        .iter()
        .filter(|m| m.profile == 0x0104 && m.destination == 0x2011 && m.message[0] & 0x03 == 0x01);
    sent.map(|m| (m.cluster, m.message[2])).skip(1).collect()
}

#[test]
fn a_persons_order_is_not_undone_by_an_older_one_of_a_recipe_on_another_alias() {
    let level = Command::MoveToLevel(200);
    let sent = after_a_persons_order(Command::Off, level);
    assert!(!sent.contains(&(0x0006, 0)), "the old OFF: {sent:?}");
    assert!(
        sent.iter().any(|(cluster, _)| *cluster == 0x0008),
        "{sent:?}"
    );
    // One that agrees still goes.
    let sent = after_a_persons_order(Command::On, level);
    assert_eq!(sent.last(), Some(&(0x0006, 1)), "{sent:?}");
}

#[test]
fn two_waiting_toggles_stay_two() {
    let queue = OrderQueue::new();
    let toggle = || request(vec![to(0x7A, None, Command::Toggle)]);
    queue.push_unattended(toggle(), T0).unwrap();
    queue.push_unattended(toggle(), T0).unwrap();
    assert_eq!(queue.unattended_len(), 2);
    let _wait = queue.push_waited(toggle(), T0).unwrap();
    assert_eq!(queue.unattended_len(), 2);
    // A toggle and a state do not replace each other either.
    let on = request(vec![to(0x7A, None, Command::On)]);
    queue.push_unattended(on, T0).unwrap();
    queue.push_unattended(toggle(), T0).unwrap();
    assert_eq!(queue.unattended_len(), 4);
}

#[test]
fn a_direct_order_on_the_other_relay_of_a_ventilation_waits_for_the_first() {
    let mut v = vent();
    v.silent(1);
    // A mode's two orders: `high` off, then `low` on. The relays are never commanded together.
    for (role, on) in [("high", false), ("low", true)] {
        let order = on_radio(prepare(&v.rig.home, &v.id, role, &json!(on)).unwrap());
        v.queue()
            .push_unattended(order, T0 + v.h.clock.get())
            .unwrap();
    }
    v.run(3_000);
    assert_eq!(v.sends(), [(0x2002, false)], "`low` waits for `high`");
    v.answer(0x2002, 0);
    v.run(1_000);
    assert_eq!(v.sends(), [(0x2002, false), (0x2001, true)]);
}

// ---- A radio that fails while the state is read back, or while an order is sent ----

/// A command answered by the relay while the radio is in `mode`: the radio reads the state back in
/// the same turn.
fn answered_while(mode: solite_sim::Mode) -> (Harness, OrderRunner, OrderQueue) {
    let (mut h, mut runner, queue, wait) = silent_relay_with_an_order();
    run_until(&mut h, &mut runner, &queue, 1_000, |h| {
        !command_sends(h).is_empty()
    });
    let sent = command_sends(&h);
    h.ncp
        .borrow_mut()
        .inject(0x2001, 0x0104, 0x0006, 1, &default_response(&sent[0], 0));
    h.ncp.borrow_mut().mode = mode;
    h.radio
        .poll_pairing()
        .expect("a state that cannot be read back ends nothing");
    runner.step(&mut h.radio, &queue, T0 + h.clock.get());
    assert_eq!(wait.wait(WAIT), Ok(()), "the device took the order");
    (h, runner, queue)
}

#[test]
fn a_state_the_radio_cannot_read_back_after_an_order_does_not_end_the_loop() {
    let (mut h, _, _) = answered_while(solite_sim::Mode::MuteOnCommands);
    h.ncp.borrow_mut().mode = solite_sim::Mode::Normal;
    h.radio.poll_pairing().expect("the link is alive");
}

#[test]
fn a_link_lost_while_the_state_is_read_back_is_the_error_of_the_next_poll() {
    let (mut h, _, _) = answered_while(solite_sim::Mode::DeafToCommands);
    let error = h.radio.poll_pairing().unwrap_err();
    assert_eq!(error.to_string(), "link lost");
}

#[test]
fn a_link_lost_while_an_order_is_sent_is_the_error_of_the_next_poll() {
    let mut h = many(1);
    let queue = Home::new(T0).orders().clone();
    let mut runner = OrderRunner::new();
    queue
        .push_unattended(order_for(0, Command::On), T0 + h.clock.get())
        .unwrap();
    h.ncp.borrow_mut().mode = solite_sim::Mode::DeafToCommands;
    runner.step(&mut h.radio, &queue, T0 + h.clock.get());
    h.radio.poll_pairing().expect("the order has the failure");
    assert!(
        h.radio.poll_pairing().is_err(),
        "a dead radio is not silent"
    );
}
