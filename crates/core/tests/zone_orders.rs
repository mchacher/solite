//! A zone's orders (spec 072): the route's checks, the targets of a zone and the zones under it,
//! the orders sent one at a time outside the home's lock, with their bounds. The radio loop is
//! played by a thread that takes the queue as the box's does (a recorder, and one test against the
//! simulated radio).

mod former_home;
mod ring_mem;
mod support;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use former_home::{From, former_home};
use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, handle_stream, zone_order_response};
use solite_core::home::Home;
use solite_core::orders::{
    MAX_ZONE_ORDER_TARGETS, OrderQueue, OrderRunner, ZoneOrderCount, ZoneOrderTicket,
};
use solite_core::radio::zcl::Command;
use solite_core::radio::{NetworkSettings, Radio};
use solite_sim::{Harness, Kind, Ncp, SimDevice, harness};
use support::{HOST, PORT, Rig, T0, eui};

// ---- The route ----

/// What the route gives: the ticket, or the status and text of the refusal.
fn route(
    rig: &mut Rig,
    zone: &str,
    key: &str,
    body: &str,
) -> Result<ZoneOrderTicket, (u16, String)> {
    let path = format!("/api/v1/zones/{zone}/orders/{key}");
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
        Reply::ZoneOrder(ticket) => Ok(ticket),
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

// ---- The radio loop ----

#[derive(Clone, Copy)]
enum Radio4 {
    /// Every order succeeds.
    Answers,
    /// An order to the device of this last byte fails.
    Fails(u8),
    /// An order is taken and never answered.
    Silent,
}

/// What the radio loop got: (device's last byte, command), in the order they were taken.
type Sent = Vec<(u8, Command)>;

struct Loop {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Sent>,
}

impl Loop {
    fn start(queue: OrderQueue, mode: Radio4) -> Loop {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let mut sent = Sent::new();
            let mut held = Vec::new();
            while !flag.load(Ordering::SeqCst) {
                let Some(queued) = queue.take(T0) else {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                };
                let mut failed = false;
                for c in &queued.request.commands {
                    sent.push((c.eui64[7], c.command));
                    failed |= matches!(mode, Radio4::Fails(last) if last == c.eui64[7]);
                }
                match mode {
                    Radio4::Silent => held.push(queued),
                    _ => {
                        if let Some(reply) = queued.reply {
                            reply.send(if failed {
                                Err("radio failure".to_string())
                            } else {
                                Ok(())
                            });
                        }
                        queue.done();
                    }
                }
            }
            sent
        });
        Loop { stop, thread }
    }

    fn finish(self) -> Sent {
        self.stop.store(true, Ordering::SeqCst);
        self.thread.join().unwrap()
    }
}

/// The route, then the orders sent against a radio loop of this mode: the answer and what was sent.
fn send(mut rig: Rig, zone: &str, key: &str, body: &str, mode: Radio4) -> (Value, Sent) {
    let ticket = route(&mut rig, zone, key, body).expect("the route takes it");
    let home = Mutex::new(rig.home);
    let queue = home.lock().unwrap().orders().clone();
    let radio = Loop::start(queue, mode);
    let response = zone_order_response(&home, ticket, T0);
    let sent = radio.finish();
    assert_eq!(response.status, 200);
    (serde_json::from_str(&response.body.unwrap()).unwrap(), sent)
}

fn counts(executed: usize, errors: usize) -> Value {
    json!({ "executed": executed, "errors": errors })
}

// ---- The home ----

fn light(rig: &mut Rig, zone: &str, last: u8) -> String {
    let relay = rig.relay(last);
    rig.equipment(&format!("Light {last:02x}"), "light_onoff", zone, &[&relay])
}

fn child(rig: &mut Rig, parent: &str, name: &str) -> String {
    let (status, body) = rig.post("/api/v1/zones", json!({ "name": name, "parentId": parent }));
    assert_eq!(status, 201, "{body}");
    body["id"].as_str().unwrap().to_string()
}

fn dimmer(rig: &mut Rig, zone: &str, last: u8) -> String {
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
    let device = rig.device(last);
    rig.equipment("Lamp", "light_dimmable", zone, &[&device])
}

fn cluster_device(rig: &mut Rig, last: u8, model: &str, cluster: u16) -> String {
    let e = eui(last);
    rig.home.devices.announced(e, 0x8C, rig.now);
    rig.home
        .devices
        .identified(e, Some("TEST"), Some(model), rig.now, &mut *rig.random)
        .unwrap();
    rig.home
        .devices
        .reporting_configured(e, &[cluster], rig.now, &mut *rig.random)
        .unwrap();
    rig.device(last)
}

fn shutter(rig: &mut Rig, zone: &str, last: u8) -> String {
    let device = cluster_device(rig, last, "SHT01", 0x0102);
    rig.equipment("Shutter", "shutter", zone, &[&device])
}

fn thermostat(rig: &mut Rig, zone: &str, last: u8) -> String {
    let device = cluster_device(rig, last, "THM01", 0x0201);
    rig.equipment("Thermostat", "thermostat", zone, &[&device])
}

// ---- The orders sent ----

#[test]
fn all_lights_off_in_a_room_with_two_lights_sends_off_to_both() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    light(&mut rig, &zone, 0x71);
    light(&mut rig, &zone, 0x72);
    let (answer, sent) = send(rig, &zone, "allLightsOff", "", Radio4::Answers);
    assert_eq!(answer, counts(2, 0));
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|(_, c)| *c == Command::Off));
}

/// The relay made an equipment with the bindings its proposal gives for this type (spec 118).
fn as_proposed(rig: &mut Rig, zone: &str, last: u8, kind: &str) {
    let relay = rig.relay(last);
    let (_, body) = rig.get(&format!("/api/v1/devices/{relay}/equipment-proposal"));
    let others = body["otherTypes"].as_array().unwrap();
    let chosen = others.iter().find(|o| o["type"] == kind).unwrap_or(&body);
    let (status, equipment) = rig.post(
        "/api/v1/equipments",
        json!({"name": format!("Relay {last}"), "type": chosen["type"], "zoneId": zone}),
    );
    assert_eq!(status, 201, "{equipment}");
    let id = equipment["id"].as_str().unwrap().to_string();
    for (list, route) in [
        ("dataBindings", "data-bindings"),
        ("orderBindings", "order-bindings"),
    ] {
        for binding in chosen[list].as_array().unwrap() {
            let path = format!("/api/v1/equipments/{id}/{route}");
            let (status, answer) = rig.post(&path, binding.clone());
            assert_eq!(status, 201, "{answer}");
        }
    }
}

#[test]
fn a_relay_is_among_the_lights_only_when_the_person_says_it_is_one() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    as_proposed(&mut rig, &zone, 0x71, "switch");
    as_proposed(&mut rig, &zone, 0x72, "light_onoff");
    let (answer, sent) = send(rig, &zone, "allLightsOn", "", Radio4::Answers);
    assert_eq!(answer, counts(1, 0));
    assert_eq!(sent.iter().map(|(d, _)| *d).collect::<Vec<_>>(), [0x72]);
}

#[test]
fn a_light_in_a_sub_room_is_sent_too() {
    let mut rig = Rig::new();
    let zone = rig.zone("Maison");
    let sub = child(&mut rig, &zone, "Chambre");
    let subsub = child(&mut rig, &sub, "Placard");
    light(&mut rig, &zone, 0x71);
    light(&mut rig, &sub, 0x72);
    light(&mut rig, &subsub, 0x73);
    let other = rig.zone("Garage");
    light(&mut rig, &other, 0x74);
    let (answer, sent) = send(rig, &zone, "allLightsOn", "", Radio4::Answers);
    assert_eq!(answer, counts(3, 0));
    let mut devices: Vec<u8> = sent.iter().map(|(d, _)| *d).collect();
    devices.sort_unstable();
    assert_eq!(devices, vec![0x71, 0x72, 0x73], "the other zone's is left");
}

#[test]
fn a_disabled_light_and_a_light_with_no_light_toggle_are_skipped_and_not_counted() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    light(&mut rig, &zone, 0x71);
    let disabled = light(&mut rig, &zone, 0x72);
    let (status, body) = rig.put(
        &format!("/api/v1/equipments/{disabled}"),
        json!({ "enabled": false }),
    );
    assert_eq!(status, 200, "{body}");
    // A light made of a sensor: no order of the category.
    let sensor = rig.sensor(0x73);
    let (status, body) = rig.post(
        "/api/v1/equipments",
        json!({ "name": "Odd", "type": "light_onoff", "zoneId": zone, "deviceIds": [sensor] }),
    );
    assert_eq!(status, 201, "{body}");
    let (answer, sent) = send(rig, &zone, "allLightsOn", "", Radio4::Answers);
    assert_eq!(answer, counts(1, 0));
    assert_eq!(sent, vec![(0x71, Command::On)]);
}

#[test]
fn every_channel_sends_to_both_light_toggle_bindings_of_a_two_channel_light() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let one = rig.relay(0x71);
    let two = rig.relay(0x72);
    let id = rig.equipment("Two channels", "light_onoff", &zone, &[&one]);
    let (_, device) = rig.get(&format!("/api/v1/devices/{two}"));
    let order = device["orders"][0]["id"].as_str().unwrap().to_string();
    let (status, body) = rig.post(
        &format!("/api/v1/equipments/{id}/order-bindings"),
        json!({ "deviceOrderId": order, "alias": "state_2" }),
    );
    assert_eq!(status, 201, "{body}");
    let (answer, sent) = send(rig, &zone, "allLightsOff", "", Radio4::Answers);
    assert_eq!(answer, counts(2, 0));
    let mut devices: Vec<u8> = sent.iter().map(|(d, _)| *d).collect();
    devices.sort_unstable();
    assert_eq!(devices, vec![0x71, 0x72]);
    assert!(sent.iter().all(|(_, c)| *c == Command::Off));
}

#[test]
fn all_shutters_close_sends_the_first_shutter_move_of_each_shutter() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    shutter(&mut rig, &zone, 0x7C);
    shutter(&mut rig, &zone, 0x7D);
    let (answer, sent) = send(rig, &zone, "allShuttersClose", "", Radio4::Answers);
    assert_eq!(answer, counts(2, 0));
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|(_, c)| *c == Command::ShutterClose));
}

#[test]
fn the_awnings_orders_reach_the_awning_only_and_not_the_shutter() {
    // Spec 091: an awning is a type with rules; `allAwnings*` were already routed to it.
    for (key, command) in [
        ("allAwningsRetract", Command::ShutterOpen),
        ("allAwningsStop", Command::ShutterStop),
        ("allAwningsExtend", Command::ShutterClose),
    ] {
        let mut rig = Rig::new();
        let zone = rig.zone("Terrace");
        shutter(&mut rig, &zone, 0x7C);
        let device = cluster_device(&mut rig, 0x7D, "SHT01", 0x0102);
        rig.equipment("Awning", "awning", &zone, &[&device]);
        let (answer, sent) = send(rig, &zone, key, "", Radio4::Answers);
        assert_eq!(answer, counts(1, 0), "{key}");
        assert_eq!(sent, vec![(0x7D, command)], "{key}");
    }
}

#[test]
fn all_lights_brightness_is_sent_with_a_value_and_a_400_without_one() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    dimmer(&mut rig, &zone, 0x7B);
    light(&mut rig, &zone, 0x71);
    assert_eq!(
        route(&mut rig, &zone, "allLightsBrightness", "{}").err(),
        Some((
            400,
            "Zone order 'allLightsBrightness' requires a value in the request body".to_string()
        ))
    );
    let (answer, sent) = send(
        rig,
        &zone,
        "allLightsBrightness",
        r#"{"value":200}"#,
        Radio4::Answers,
    );
    assert_eq!(
        answer,
        counts(1, 0),
        "a plain on/off light has no brightness"
    );
    assert_eq!(sent, vec![(0x7B, Command::MoveToLevel(200))]);
}

#[test]
fn all_thermostats_setpoint_writes_the_setpoint_of_each_thermostat() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    thermostat(&mut rig, &zone, 0x7D);
    thermostat(&mut rig, &zone, 0x7E);
    let (answer, sent) = send(
        rig,
        &zone,
        "allThermostatsSetpoint",
        r#"{"value":21}"#,
        Radio4::Answers,
    );
    assert_eq!(answer, counts(2, 0));
    assert!(
        sent.iter()
            .all(|(_, c)| *c == Command::WriteHeatingSetpoint(2100))
    );
}

#[test]
fn a_refused_order_is_an_error_and_the_others_are_sent() {
    // A value the order refuses: counted in errors, nothing sent.
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    dimmer(&mut rig, &zone, 0x7B);
    dimmer(&mut rig, &zone, 0x7C);
    let (answer, sent) = send(
        rig,
        &zone,
        "allLightsBrightness",
        r#"{"value":12.5}"#,
        Radio4::Answers,
    );
    assert_eq!(answer, counts(0, 2));
    assert!(sent.is_empty());
    // The radio's failure of one: the others go on.
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    for last in [0x71, 0x72, 0x73] {
        light(&mut rig, &zone, last);
    }
    let (answer, sent) = send(rig, &zone, "allLightsOn", "", Radio4::Fails(0x72));
    assert_eq!(answer, counts(2, 1));
    assert_eq!(sent.len(), 3);
}

#[test]
fn four_lights_are_sent_one_after_the_other_and_never_busy() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    for last in 0x71..=0x74 {
        light(&mut rig, &zone, last);
    }
    let (answer, sent) = send(rig, &zone, "allLightsOff", "", Radio4::Answers);
    assert_eq!(answer, counts(4, 0));
    assert_eq!(sent.len(), 4);
}

#[test]
fn over_32_targets_only_32_are_sent_and_the_extra_one_is_an_error() {
    let mut rig = Rig::new();
    let zone = rig.zone("Maison");
    for last in 1..=33u8 {
        light(&mut rig, &zone, last);
    }
    let (answer, sent) = send(rig, &zone, "allLightsOn", "", Radio4::Answers);
    assert_eq!(MAX_ZONE_ORDER_TARGETS, 32);
    assert_eq!(answer, counts(32, 1));
    assert_eq!(sent.len(), 32);
}

/// A home of four lights and a ticket, for the tests of the radio that never answers.
fn four_lights() -> (Arc<Mutex<Home>>, ZoneOrderTicket) {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    for last in 0x71..=0x74 {
        light(&mut rig, &zone, last);
    }
    let ticket = route(&mut rig, &zone, "allLightsOn", "").unwrap();
    (Arc::new(Mutex::new(rig.home)), ticket)
}

#[test]
fn past_the_deadline_the_rest_are_errors_and_the_answer_comes_within_it() {
    let (home, ticket) = four_lights();
    let queue = home.lock().unwrap().orders().clone();
    let radio = Loop::start(queue, Radio4::Silent);
    let started = Instant::now();
    let count = ticket.run(&home, T0, 300);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(
        count,
        ZoneOrderCount {
            executed: 0,
            errors: 4
        }
    );
    assert_eq!(radio.finish().len(), 1, "only the first was sent");
}

#[test]
fn the_home_is_not_locked_while_an_answer_is_awaited() {
    let (home, ticket) = four_lights();
    let queue = home.lock().unwrap().orders().clone();
    let radio = Loop::start(queue, Radio4::Silent);
    let running = {
        let home = Arc::clone(&home);
        thread::spawn(move || ticket.run(&home, T0, 1_500))
    };
    // The order is queued, and its answer awaited: another request takes the home meanwhile.
    let until = Instant::now() + Duration::from_secs(3);
    while home.lock().unwrap().orders().is_empty() && Instant::now() < until {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(home.lock().unwrap().orders().len(), 1);
    let served = home.try_lock().is_ok();
    assert!(served, "the home is free while the radio is awaited");
    running.join().unwrap();
    radio.finish();
}

#[test]
fn the_keys_of_types_the_box_lacks_answer_zero_and_a_non_mode_heater_value_is_a_400() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    light(&mut rig, &zone, 0x71);
    for (key, body) in [
        ("allHeatersMode", r#"{"value":"eco"}"#),
        ("allAwningsRetract", ""),
        ("allThermostatsPowerOn", ""),
    ] {
        let rig = {
            let mut fresh = Rig::new();
            let zone = fresh.zone("Salon");
            light(&mut fresh, &zone, 0x71);
            let _ = &zone;
            fresh
        };
        let id = rig.home.zones().list().last().unwrap().id.to_string();
        let (answer, sent) = send(rig, &id, key, body, Radio4::Answers);
        assert_eq!(answer, counts(0, 0), "{key}");
        assert!(sent.is_empty());
    }
    assert_eq!(
        route(&mut rig, &zone, "allHeatersMode", r#"{"value":"warm"}"#).err(),
        Some((
            400,
            "Zone order 'allHeatersMode' requires a heater mode".to_string()
        ))
    );
}

#[test]
fn the_route_checks_in_order_zone_key_then_value() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let unknown = "11111111-1111-4111-8111-111111111111";
    assert_eq!(
        route(&mut rig, unknown, "allLightsOn", "").err(),
        Some((404, "Zone not found".to_string()))
    );
    // The zone is checked before the key.
    assert_eq!(
        route(&mut rig, unknown, "nope", "").err(),
        Some((404, "Zone not found".to_string()))
    );
    assert_eq!(
        route(&mut rig, &zone, "nope", "").err(),
        Some((400, "Invalid zone order key: nope".to_string()))
    );
    for key in ["allLightsBrightness", "allThermostatsSetpoint"] {
        assert_eq!(
            route(&mut rig, &zone, key, "{}").err(),
            Some((
                400,
                format!("Zone order '{key}' requires a value in the request body")
            ))
        );
    }
    // The key is checked before the value.
    assert_eq!(
        route(&mut rig, &zone, "allHeatersMode", r#"{"value":"warm"}"#).err(),
        Some((
            400,
            "Zone order 'allHeatersMode' requires a heater mode".to_string()
        ))
    );
}

#[test]
fn the_answer_is_sowels_executed_and_errors() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    light(&mut rig, &zone, 0x71);
    let ticket = route(&mut rig, &zone, "allLightsOn", "").unwrap();
    let home = Mutex::new(rig.home);
    let queue = home.lock().unwrap().orders().clone();
    let radio = Loop::start(queue, Radio4::Answers);
    let response = zone_order_response(&home, ticket, T0);
    radio.finish();
    assert_eq!(response.status, 200);
    assert_eq!(
        response.body.as_deref(),
        Some(r#"{"executed":1,"errors":0}"#)
    );
}

// ---- Against the simulated radio ----

fn scripted() -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut n = 0u8;
    move |buffer: &mut [u8]| {
        n = n.wrapping_add(1);
        buffer.fill(n);
        buffer[0] = 1;
        Ok(())
    }
}

fn sim_relay(last: u8, nwk: u16) -> SimDevice {
    let mut wire = eui(last);
    wire.reverse();
    let mut device = SimDevice::of_kind(Kind::Relay, wire, None, None);
    device.nwk = nwk;
    device.auto_join = true;
    device
}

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

#[test]
fn two_lights_go_off_through_the_runner_and_the_simulated_radio() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    light(&mut rig, &zone, 0x7A);
    light(&mut rig, &zone, 0x7B);
    let ticket = route(&mut rig, &zone, "allLightsOff", "").unwrap();
    let home = Mutex::new(rig.home);
    let queue = home.lock().unwrap().orders().clone();
    // The queue's clock follows the simulated radio's, which the radio thread moves.
    let time = Arc::new(AtomicU64::new(T0));
    let clock = Arc::clone(&time);
    queue.set_clock(Arc::new(move || clock.load(Ordering::SeqCst)));
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let (queue_in, time_in) = (queue.clone(), Arc::clone(&time));
    let radio = thread::spawn(move || {
        let mut h = paired(vec![sim_relay(0x7A, 0x2001), sim_relay(0x7B, 0x2002)]);
        let mut runner = OrderRunner::new();
        while !flag.load(Ordering::SeqCst) {
            let now = T0 + h.clock.get();
            time_in.store(now, Ordering::SeqCst);
            h.radio.poll_pairing().unwrap();
            runner.step(&mut h.radio, &queue_in, now);
            thread::sleep(Duration::from_millis(1));
        }
        let sent = h
            .ncp
            .borrow()
            .sent
            .iter()
            .filter(|m| m.profile == 0x0104 && m.cluster == 0x0006 && m.message[0] & 0x03 == 0x01)
            .count();
        let _: &Radio<_, _> = &h.radio;
        sent
    });
    let response = zone_order_response(&home, ticket, T0);
    stop.store(true, Ordering::SeqCst);
    let sent = radio.join().unwrap();
    assert_eq!(
        response.body.as_deref(),
        Some(r#"{"executed":2,"errors":0}"#)
    );
    assert_eq!(sent, 2);
}

#[test]
fn two_zone_orders_at_once_both_send_everything_a_busy_queue_is_retried() {
    // Two clients tap "all lights on" together: each request holds one of the queue's two slots at
    // a time, a third push meets a full queue and waits for a slot instead of counting an error.
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    for last in 0x71..=0x74 {
        light(&mut rig, &zone, last);
    }
    let first = route(&mut rig, &zone, "allLightsOn", "").unwrap();
    let second = route(&mut rig, &zone, "allLightsOn", "").unwrap();
    let third = route(&mut rig, &zone, "allLightsOn", "").unwrap();
    let home = Arc::new(Mutex::new(rig.home));
    let queue = home.lock().unwrap().orders().clone();
    let radio = Loop::start(queue, Radio4::Answers);
    let runs: Vec<_> = [first, second, third]
        .into_iter()
        .map(|ticket| {
            let home = Arc::clone(&home);
            thread::spawn(move || ticket.run(&home, T0, 30_000))
        })
        .collect();
    for run in runs {
        assert_eq!(
            run.join().unwrap(),
            ZoneOrderCount {
                executed: 4,
                errors: 0
            }
        );
    }
    assert_eq!(radio.finish().len(), 12);
}

#[test]
fn a_rooms_brightness_reaches_every_dimmer_of_a_light_once() {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let lamp = dimmer(&mut rig, &zone, 0x71);
    let second = dimmer(&mut rig, &zone, 0x72);
    // The second lamp's device moves under the first equipment: one light, two modules.
    let (status, _) = rig.delete(&format!("/api/v1/equipments/{second}"));
    assert_eq!(status, 204);
    let device = rig.device(0x72);
    let (_, body) = rig.get(&format!("/api/v1/devices/{device}"));
    for order in body["orders"].as_array().unwrap() {
        let alias = format!("{}_2", order["key"].as_str().unwrap());
        let (status, body) = rig.post(
            &format!("/api/v1/equipments/{lamp}/order-bindings"),
            json!({"deviceOrderId": order["id"], "alias": alias}),
        );
        assert_eq!(status, 201, "{body}");
    }
    let (answer, sent) = send(
        rig,
        &zone,
        "allLightsBrightness",
        r#"{"value":127}"#,
        Radio4::Answers,
    );
    assert_eq!(answer, counts(2, 0));
    assert_eq!(
        sent,
        [
            (0x71, Command::MoveToLevel(127)),
            (0x72, Command::MoveToLevel(127))
        ]
    );
}

// ---- A room with every kind of relay (spec 126) ----

/// A light, a plug, a valve and a thermostat that also has a relay bound: the room's id.
fn mixed_room(rig: &mut Rig) -> String {
    let zone = rig.zone("Salon");
    light(rig, &zone, 0x71);
    let plug = rig.relay(0x72);
    rig.equipment("Pump", "switch", &zone, &[&plug]);
    let valve = rig.relay(0x73);
    rig.equipment("Valve", "water_valve", &zone, &[&valve]);
    let thm = cluster_device(rig, 0x74, "THM01", 0x0201);
    let relay = rig.relay(0x75);
    rig.equipment("Heating", "thermostat", &zone, &[&thm, &relay]);
    zone
}

#[test]
fn the_rooms_orders_reach_what_they_did_with_every_kind_of_relay() {
    for (key, body, reached) in [
        ("allLightsOn", "", vec![0x71]),
        ("allLightsOff", "", vec![0x71]),
        ("allThermostatsPowerOn", "", vec![]),
        ("allThermostatsPowerOff", "", vec![]),
        ("allThermostatsSetpoint", r#"{"value":20}"#, vec![0x74]),
    ] {
        let mut rig = Rig::new();
        let zone = mixed_room(&mut rig);
        let (answer, sent) = send(rig, &zone, key, body, Radio4::Answers);
        assert_eq!(answer, counts(reached.len(), 0), "{key}");
        assert_eq!(
            sent.iter().map(|(d, _)| *d).collect::<Vec<u8>>(),
            reached,
            "{key}"
        );
    }
}

#[test]
fn the_room_counts_one_light_and_one_valve_among_its_relays() {
    let mut rig = Rig::new();
    let zone = mixed_room(&mut rig);
    let room = rig.get("/api/v1/zones/aggregation").1[&zone].clone();
    assert_eq!(room["lightsTotal"], json!(1), "{room}");
    assert_eq!(room["waterValvesTotal"], json!(1), "{room}");
}

/// Spec 126: a thermostat with an on/off of its own (both clusters), bound by the form under
/// `power` as Sowel names it, is reached by the room's heating; one bound under `state`, as an
/// equipment made before, is not.
#[test]
fn the_rooms_heating_switches_a_thermostats_own_on_off_bound_under_power() {
    for (alias, reached) in [("power", 1), ("state", 0)] {
        let mut rig = Rig::new();
        let zone = rig.zone("Salon");
        let e = eui(0x76);
        rig.home.devices.announced(e, 0x8C, rig.now);
        rig.home
            .devices
            .identified(e, Some("TEST"), Some("THM02"), rig.now, &mut *rig.random)
            .unwrap();
        rig.home
            .devices
            .reporting_configured(e, &[0x0006, 0x0201], rig.now, &mut *rig.random)
            .unwrap();
        let device = rig.device(0x76);
        let equipment = rig.equipment("Heating", "thermostat", &zone, &[]);
        let order = rig
            .home
            .devices
            .list()
            .iter()
            .find(|d| *d.device.id.to_string() == device)
            .and_then(|d| {
                d.orders
                    .iter()
                    .find(|o| o.category.as_deref() == Some("toggle_power"))
            })
            .unwrap()
            .id
            .to_string();
        let (status, body) = rig.post(
            &format!("/api/v1/equipments/{equipment}/order-bindings"),
            json!({ "deviceOrderId": order, "alias": alias }),
        );
        assert_eq!(status, 201, "{body}");
        let (answer, _) = send(rig, &zone, "allThermostatsPowerOn", "", Radio4::Answers);
        assert_eq!(answer, counts(reached, 0), "{alias}");
    }
}

/// Spec 126: the relay of a plug bound by hand under `power` beside a thermostat is the plug's: the
/// room's heating never cuts it.
#[test]
fn the_rooms_heating_leaves_a_plugs_relay_bound_under_power_alone() {
    for key in ["allThermostatsPowerOn", "allThermostatsPowerOff"] {
        let mut rig = Rig::new();
        let zone = rig.zone("Salon");
        let thm = cluster_device(&mut rig, 0x74, "THM01", 0x0201);
        let equipment = rig.equipment("Heating", "thermostat", &zone, &[&thm]);
        let relay = rig.relay(0x75);
        let (_, body) = rig.get(&format!("/api/v1/devices/{relay}"));
        let order = body["orders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["category"] == "toggle_power")
            .unwrap();
        let (status, body) = rig.post(
            &format!("/api/v1/equipments/{equipment}/order-bindings"),
            json!({ "deviceOrderId": order["id"], "alias": "power" }),
        );
        assert_eq!(status, 201, "{body}");
        let (answer, sent) = send(rig, &zone, key, "", Radio4::Answers);
        assert_eq!(answer, counts(0, 0), "{key}");
        assert!(sent.is_empty(), "{key}");
    }
}

/// Spec 126: the same orders on a home written before it, from its files and from its backup.
#[test]
fn the_rooms_orders_reach_the_same_equipments_in_a_home_stored_before() {
    for from in [From::Files, From::Backup] {
        for (key, body, reached) in [
            ("allLightsOn", "", vec![support::RELAY]),
            ("allLightsOff", "", vec![support::RELAY]),
            ("allThermostatsPowerOn", "", vec![]),
            ("allThermostatsPowerOff", "", vec![]),
            ("allThermostatsSetpoint", r#"{"value":20}"#, vec![0x74]),
        ] {
            let mut rig = former_home(from);
            let zones = rig.get("/api/v1/zones").1.to_string();
            let zone = rig
                .home
                .zones()
                .list()
                .iter()
                .find(|z| *z.name == *"Garage");
            let zone = zone.unwrap_or_else(|| panic!("{zones}")).id.to_string();
            let (answer, sent) = send(rig, &zone, key, body, Radio4::Answers);
            assert_eq!(answer, counts(reached.len(), 0), "{from:?} {key}");
            assert_eq!(
                sent.iter().map(|(d, _)| *d).collect::<Vec<u8>>(),
                reached,
                "{from:?} {key}"
            );
        }
    }
}
