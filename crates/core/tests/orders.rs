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
            rig.home.orders().done();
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
    rig.home.orders().done();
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
    }
}

/// Takes every order in the queue, in the order the runner would.
fn drained(queue: &OrderQueue, now: u64) -> Vec<String> {
    std::iter::from_fn(|| {
        let queued = queue.take(now)?;
        queue.done();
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
    queue.done();
    let second = queue.take(T0).unwrap();
    assert_eq!(second.request.alias, "h2");
    queue.done();
    let third = queue.take(T0).unwrap();
    assert_eq!(third.request.alias, "u0");
    queue.done();
    queue.push_unattended(tagged("u32"), T0).unwrap();
}

#[test]
fn an_order_of_the_api_arriving_while_a_core_order_is_sent_goes_before_the_next_core_order() {
    let mut h = paired(vec![relay(0x7A, 0x2001), relay(0x7B, 0x2002)]);

    let home = Home::new(T0);
    let queue = home.orders().clone();
    let mut runner = OrderRunner::new();
    let now = || T0 + h.clock.get();
    // A core order is being sent, another one waits.
    queue
        .push_unattended(request(vec![to(0x7A, None, Command::On)]), now())
        .unwrap();
    queue
        .push_unattended(request(vec![to(0x7B, None, Command::Off)]), now())
        .unwrap();
    runner.step(&mut h.radio, &queue, now());
    assert!(runner.busy());
    // An order of the API arrives meanwhile.
    let wait = queue
        .push_waited(request(vec![to(0x7B, None, Command::On)]), now())
        .unwrap();
    run(&mut h.radio, &mut runner, &queue, &h.clock, 13_000);
    assert_eq!(wait.wait(std::time::Duration::from_millis(1)), Ok(()));
    // The relay B got the API's `On` first, then the core's `Off`.
    let to_b: Vec<u8> = command_sends(&h)
        .iter()
        .filter(|m| m.destination == 0x2002)
        .map(|m| m.message[2])
        .collect();
    assert_eq!(to_b, [0x01, 0x00]);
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
        measures.contains(&("light_state", Measured::Bool(false))),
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
    rig.home.orders().done();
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
