//! What only shows once the fixes of 2026-12-29 are together (D171 to D174): the real scripts, the
//! order queue, the saved state and the radio's loop, through a box that was off, a radio slow to
//! start and a radio that restarts. The house is `engine.rs`'s.

use std::collections::VecDeque;

use solite_core::api::{Reach, Reply, Request, drain, handle_stream};
use solite_core::orders::{DEADLINE_MS, OrderResult, OrderWait};
use solite_core::recipes::script::SystemRuntimes;
use solite_sim::Mode;

use super::*;
use support::SharedFiles;

const SECOND: u64 = 1_000;
const SCHEDULE: &str = include_str!("../../../../recipes/scripts/schedule-on-off.js");
const TRIGGER: &str = include_str!("../../../../recipes/scripts/state-trigger-light.js");
/// 10:00:00 in Paris on the day of `T0` (10:12:03).
const TEN: u64 = T0 - (12 * MINUTE + 3 * SECOND + 120);
/// A quarter of an hour, in seconds.
const QUARTER: u64 = 900;
const OFF: u8 = 0;
const ON: u8 = 1;

/// How the box went off.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Went {
    /// Stopped: every file due is written.
    Cleanly,
    /// A crash: the files hold what the saver had written by then, and the clock is kept.
    Crash,
    /// A power cut: the same files, and no clock for the first 20 s.
    PowerCut,
}

/// What a test does while the loop runs, at a time of its plan.
type Act = Box<dyn FnOnce(&Hand)>;

fn at(seconds: u64, act: impl FnOnce(&Hand) + 'static) -> (u64, Act) {
    (seconds * SECOND, Box::new(act))
}

/// The house as a plan's act reaches it, from inside the loop. The loop must not be stopped to do so:
/// it would end the orders on the way.
#[derive(Clone)]
struct Hand {
    home: Arc<Mutex<Home>>,
    ncp: Rc<RefCell<Ncp>>,
    ids: Vec<String>,
    time: Rc<Cell<u64>>,
    fail_at: Rc<Cell<Option<u64>>>,
    waits: Rc<RefCell<Vec<OrderWait>>>,
}

/// An order that ended: when (ms of the plan), of which equipment, whether it was done.
type Ended = (u64, usize, bool);

impl Hand {
    /// The motion sensor of the garage says something.
    fn sees(&self, on: bool) {
        let now = T0 + self.time.get();
        let mut home = lock(&self.home);
        home.measures(&motion(PIR, on), now, &mut scripted())
            .unwrap();
        home.recompute(now);
    }

    fn silent(&self, relay: usize, silent: bool) {
        let relay = &mut self.ncp.borrow_mut().devices[relay];
        relay.silent = silent;
        relay.ignore_reads = if silent { u32::MAX } else { 0 };
    }

    /// The radio's link fails at its next read.
    fn radio_fails(&self) {
        self.fail_at.set(Some(0));
    }

    /// A request of a person, as an HTTP worker makes it.
    fn ask(&self, method: &str, path: &str, body: &serde_json::Value) -> Reply {
        let mut home = lock(&self.home);
        handle_stream(
            &mut home,
            &Request {
                method,
                path,
                host: Some("127.0.0.1:8080"),
                port: 8080,
                reach: Reach::Loopback,
                content_type: Some("application/json"),
                authorization: None,
                content_length: None,
                body: body.to_string().as_bytes(),
            },
            T0 + self.time.get(),
            &mut scripted(),
        )
    }

    /// The order of a person; `House::play` returns its answer.
    fn person(&self, equipment: usize, on: bool) {
        let path = format!("/api/v1/equipments/{}/orders/state", self.ids[equipment]);
        match self.ask("POST", &path, &json!({ "value": on })) {
            Reply::Order(wait) => self.waits.borrow_mut().push(wait),
            other => panic!("{}", drain(&mut lock(&self.home), other).status),
        }
    }

    /// The On/Off commands this relay got, in order (`House::got`).
    fn got(&self, relay: u16) -> Vec<u8> {
        on_off_commands(&self.ncp.borrow(), relay)
    }

    /// The state the home shows of this equipment.
    fn shows(&self, equipment: usize) -> serde_json::Value {
        let path = format!("/api/v1/equipments/{}", self.ids[equipment]);
        let reply = self.ask("GET", &path, &json!(null));
        let body = drain(&mut lock(&self.home), reply).body.unwrap();
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        body["dataBindings"][0]["value"].clone()
    }
}

impl Bench {
    /// The coprocessor reset and listened to by a new session, as the box does after a radio error
    /// and at its own start.
    fn restart_radio(&mut self) {
        let transport = Stopper {
            inner: SimTransport::new(
                Rc::clone(&self.ncp),
                Vec::new(),
                1,
                FakeClock {
                    time: Rc::clone(&self.time),
                },
            ),
            stop: Arc::clone(&self.stop),
            done: Rc::clone(&self.done),
            time: Rc::clone(&self.time),
            mirror: Arc::clone(&self.mirror),
            fail_at: Rc::clone(&self.fail_at),
        };
        *self.done.borrow_mut() = Box::new(|| false);
        self.ncp.borrow_mut().mode = Mode::Normal;
        let time = Rc::clone(&self.time);
        self.radio = Radio::new(transport, Box::new(move || time.get()));
        self.radio.identify().unwrap();
        self.radio.listen().unwrap();
        self.radio.set_following(false);
    }

    fn pass(&self, ms: u64) {
        self.time.set(self.time.get() + ms);
        self.mirror.store(self.time.get(), Ordering::SeqCst);
    }
}

fn load(rig: &mut Rig, script: &str) {
    rig.load_script(script, Arc::new(SystemRuntimes), Arc::new(|| 0))
        .unwrap();
}

impl House {
    /// Runs until this time of the day in Paris, in minutes after ten.
    fn run_until(&mut self, minutes: u64) {
        let at = TEN + minutes * MINUTE - T0;
        assert!(at > self.at, "that time is past");
        self.run(at - self.at);
    }

    /// The box goes off, and starts again `off` later with `script` installed: the recipes start at
    /// once, and the radio answers `radio` after them, as on the box. The loop has not run yet.
    fn back(mut self, went: Went, off: u64, script: &str, radio: u64) -> House {
        if went == Went::Cleanly {
            let now = T0 + self.at;
            let saver = &mut self.window.saver;
            saver.tick(&self.window.home, now, true).unwrap();
        }
        let storage = self.window.storage;
        let mut bench = self.window.bench;
        bench.pass(off);
        bench.wall.boot = bench.time.get();
        if went == Went::PowerCut {
            bench.wall.set_at = bench.wall.boot + 20 * SECOND;
        }
        let mut rig = Rig::new();
        rig.now = bench.wall.read();
        rig.home = load_home(&storage, rig.now).unwrap();
        rig.attach_recipes();
        load(&mut rig, script);
        let mut house = House::on(bench, rig, self.ids, storage);
        // The queue's clock is set before the recipes start.
        let queue_clock = fake_clocks(&house.window.bench).monotonic;
        house.queue().set_clock(queue_clock);
        {
            let mut stepped = house.recipes.borrow_mut();
            stepped.set_clocks();
            stepped.task.start_all(&*house.window.home);
        }
        let mut recipes = InLoop(Rc::clone(&house.recipes));
        for _ in 0..radio / SECOND {
            house.window.bench.pass(SECOND);
            recipes.after_turn(&house.window.home);
        }
        house.window.bench.restart_radio();
        house.at = house.window.bench.mirror.load(Ordering::SeqCst);
        house
    }

    fn hand(&self) -> Hand {
        Hand {
            home: Arc::clone(&self.window.home),
            ncp: Rc::clone(&self.window.bench.ncp),
            ids: self.ids.clone(),
            time: Rc::clone(&self.window.bench.time),
            fail_at: Rc::clone(&self.window.bench.fail_at),
            waits: Rc::default(),
        }
    }

    /// Runs `seconds` in one go, each act of the plan done at its time, the radio started again when
    /// its link fails. What the clients were told of the orders, and the answers of the persons'.
    fn play(&mut self, seconds: u64, plan: Vec<(u64, Act)>) -> (Vec<Ended>, Vec<OrderResult>) {
        let hand = self.hand();
        let waits = Rc::clone(&hand.waits);
        let ended: Rc<RefCell<Vec<Ended>>> = Rc::default();
        let (told, hub, client) = (Rc::clone(&ended), self.hub.clone(), self.client);
        let from = self.at;
        let mut plan = VecDeque::from(plan);
        *self.window.each.borrow_mut() = Box::new(move |now| {
            let now = now - from;
            while plan.front().is_some_and(|(at, _)| *at <= now) {
                let (_, act) = plan.pop_front().unwrap();
                act(&hand);
            }
            while let Some(batch) = hub.take_batch(client) {
                let events: Vec<serde_json::Value> = serde_json::from_str(&batch).unwrap();
                for event in events {
                    let done = match event["type"].as_str() {
                        Some("equipment.order.executed") => true,
                        Some("equipment.order.failed") => false,
                        _ => continue,
                    };
                    let id = event["equipmentId"].as_str().unwrap();
                    let equipment = hand.ids.iter().position(|i| i == id).unwrap();
                    told.borrow_mut().push((now, equipment, done));
                }
            }
        });
        self.at += seconds * SECOND;
        while let Err(error) = self.window.try_run(self.at, &[]) {
            assert!(matches!(error, engine::RunError::Radio(_)), "{error:?}");
            self.window.bench.restart_radio();
        }
        *self.window.each.borrow_mut() = Box::new(|_| ());
        let answers = waits.take().into_iter();
        let answers = answers.map(|w| w.wait(std::time::Duration::from_millis(1)));
        (ended.take(), answers.collect())
    }

    /// Every line of the instance's log, the core's included.
    fn log(&self, id: &str) -> String {
        let home = lock(&self.window.home);
        let lines = home.recipes().log(id, 20);
        let lines: Vec<&str> = lines.iter().map(|l| &*l.message).collect();
        lines.join("\n")
    }
}

// ---- 1. The box was off when it had to switch off ----

/// The garage's lamp under a window from 10:15 to 10:30, on, at 10:16.
fn window_running() -> (House, String) {
    let mut rig = Rig::new();
    let garage = rig.garage();
    load(&mut rig, SCHEDULE);
    rig.put("/api/v1/settings", json!({"home.timezone": "Europe/Paris"}));
    let (status, body) = rig.post(
        "/api/v1/recipe-instances",
        json!({"recipeId": "schedule-on-off", "params": {
            "zone": garage.zone, "equipments": [garage.light],
            "slot1_start_time": "10:15", "slot1_end_time": "10:30",
        }}),
    );
    assert_eq!(status, 201, "{body}");
    let mut house = House::of(rig, vec![garage.light], 1);
    house.run_until(16);
    assert_eq!(house.got(0), [ON]);
    (house, body["id"].as_str().unwrap().to_string())
}

/// The lamp on for five minutes since the gate opened, at 10:16.
fn timer_running() -> (House, String) {
    let mut rig = Rig::new();
    let garage = rig.garage();
    let device = rig.relay(RELAY + 1);
    let gate = rig.equipment("Gate", "switch", &garage.zone, &[&device]);
    load(&mut rig, TRIGGER);
    let (status, body) = rig.post(
        "/api/v1/recipe-instances",
        json!({"recipeId": "state-trigger-light", "params": {
            "zone": garage.zone, "trigger": gate, "stateValue": "true",
            "lights": [garage.light], "duration": "5m", "nightOnly": false,
        }}),
    );
    assert_eq!(status, 201, "{body}");
    let mut house = House::of(rig, vec![garage.light, gate], 2);
    house.run_until(15);
    house.speaks(1);
    house.run_until(16);
    assert_eq!(house.got(0), [ON]);
    (house, body["id"].as_str().unwrap().to_string())
}

/// What the lamp of a house got since it came back: ten seconds after its radio, and a quarter of
/// an hour on.
fn since_the_start(house: &mut House) -> (Vec<u8>, Vec<u8>) {
    let soon = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&soon);
    house.play(
        QUARTER,
        vec![at(10, move |h| *seen.borrow_mut() = h.got(0))],
    );
    (soon.take()[1..].to_vec(), house.got(0)[1..].to_vec())
}

#[test]
fn the_off_of_a_window_missed_while_the_box_was_off_waits_for_a_slow_radio() {
    for went in [Went::Cleanly, Went::Crash, Went::PowerCut] {
        for radio in [5, 30, 90] {
            let (house, id) = window_running();
            let mut house = house.back(went, 40 * MINUTE, SCHEDULE, radio * SECOND);
            let (soon, later) = since_the_start(&mut house);
            // After a power cut, not before the clock came.
            let clock = went != Went::PowerCut || radio > 20;
            assert!(!clock || soon == [OFF], "{went:?}, {radio} s");
            assert_eq!(later, [OFF], "{went:?}, {radio} s");
            assert!(!house.log(&id).contains("not confirmed"));
        }
        // The control: back inside the window, the same start sends nothing.
        let (house, _) = window_running();
        let mut house = house.back(went, 5 * MINUTE, SCHEDULE, 30 * SECOND);
        house.run(MINUTE);
        assert_eq!(house.got(0), [ON], "{went:?}");
    }
}

#[test]
fn the_off_of_a_missed_window_is_lost_after_a_radio_of_three_minutes_and_its_log_says_so() {
    let (house, id) = window_running();
    let mut house = house.back(Went::Cleanly, 40 * MINUTE, SCHEDULE, 180 * SECOND);
    // The two minutes an order waits are over: the lamp stays on.
    let (ended, _) = house.play(QUARTER, vec![]);
    assert_eq!(house.got(0), [ON]);
    assert!(matches!(ended[..], [(0..1_000, 0, false)]), "{ended:?}");
    let log = house.log(&id);
    assert!(log.contains("Fin de créneau manquée : arrêt"), "{log}");
    assert!(log.contains("Order not confirmed: Garage light state → OFF"));
    // The window counts as ended: the next start does not make up for it.
    assert!(house.instance(&id).0.contains("idle"));
    let mut house = house.back(Went::Cleanly, MINUTE, SCHEDULE, 5 * SECOND);
    assert_eq!(since_the_start(&mut house), (vec![], vec![]));
}

#[test]
fn the_off_of_a_missed_window_is_lost_when_the_box_starts_again_before_its_radio() {
    let (house, id) = window_running();
    // The radio does not start: the box saves its files and starts again.
    let house = house.back(Went::Cleanly, 40 * MINUTE, SCHEDULE, 30 * SECOND);
    let mut house = house.back(Went::Cleanly, SECOND, SCHEDULE, 5 * SECOND);
    assert_eq!(since_the_start(&mut house), (vec![], vec![]));
    let log = house.log(&id);
    assert!(log.contains("Fin de créneau manquée : arrêt"), "{log}");
    assert!(!log.contains("not confirmed"), "nothing tells it: {log}");
}

#[test]
fn the_off_of_a_timer_that_expired_while_the_box_was_off_waits_for_a_slow_radio() {
    for radio in [5, 30, 90] {
        let (house, id) = timer_running();
        let mut house = house.back(Went::Cleanly, 20 * MINUTE, TRIGGER, radio * SECOND);
        let got = since_the_start(&mut house);
        assert_eq!(got, (vec![OFF], vec![OFF]), "{radio} s");
        assert!(!house.log(&id).contains("not confirmed"));
        // After a power cut there is no clock yet: the whole duration runs again, then the OFF.
        let (house, _) = timer_running();
        let mut house = house.back(Went::PowerCut, 20 * MINUTE, TRIGGER, radio * SECOND);
        house.run(4 * MINUTE - radio * SECOND);
        assert_eq!(house.got(0), [ON]);
        house.run(2 * MINUTE);
        assert_eq!(house.got(0), [ON, OFF], "{radio} s");
    }
    // The control: back before its end, the timer goes on, and switches off at its time.
    let (house, _) = timer_running();
    let mut house = house.back(Went::Cleanly, MINUTE, TRIGGER, 30 * SECOND);
    house.run(10 * SECOND);
    assert_eq!(house.got(0), [ON]);
    house.run(5 * MINUTE);
    assert_eq!(house.got(0), [ON, OFF]);
}

#[test]
fn the_off_of_an_expired_timer_is_lost_after_a_radio_of_three_minutes_and_its_log_says_so() {
    let (house, id) = timer_running();
    let mut house = house.back(Went::Cleanly, 20 * MINUTE, TRIGGER, 180 * SECOND);
    assert_eq!(since_the_start(&mut house), (vec![], vec![]));
    let log = house.log(&id);
    assert!(log.contains("past deadline"), "{log}");
    assert!(log.contains("Order not confirmed: Garage light state → OFF"));
    assert!(!house.instance(&id).0.contains("expiresAt"));
}

// A fault, kept as it is until its fix: the lamp should be switched off, and this test turned round.
#[test]
fn known_fault_the_lamp_of_a_timer_that_expired_during_a_crash_stays_on() {
    let (house, id) = timer_running();
    // The start reads the timer, written at once, and the lamp as it was before it: a state is
    // written every ten minutes at most.
    let kept = house.window.storage.text(RECIPE_STATE_FILE).unwrap();
    assert!(kept.contains("expiresAt"), "{kept}");
    let mut house = house.back(Went::Crash, 20 * MINUTE, TRIGGER, 5 * SECOND);
    assert_eq!(house.hand().shows(0), json!(false));
    assert_eq!(since_the_start(&mut house), (vec![], vec![]));
    let log = house.log(&id);
    assert!(!log.contains("past deadline"), "nothing tells it: {log}");
    // The timer is forgotten: the lamp that says it is on changes nothing.
    assert!(!house.instance(&id).0.contains("expiresAt"));
    house.speaks(0);
    house.run(10 * MINUTE);
    assert_eq!(house.got(0), [ON]);
}

// ---- 2. The radio fails while that OFF is on the way ----

#[test]
fn an_off_on_the_way_when_the_radio_fails_is_lost_and_one_that_still_waits_is_not() {
    let (house, id) = window_running();
    let mut house = house.back(Went::Cleanly, 40 * MINUTE, SCHEDULE, 5 * SECOND);
    house.silent(0, true);
    // The lamp never had it, and is in reach again when the radio is.
    let (ended, _) = house.play(
        QUARTER,
        vec![at(2, |h| {
            h.radio_fails();
            h.silent(0, false);
        })],
    );
    assert_eq!(house.got(0), [ON, OFF], "sent once, never taken");
    assert!(matches!(ended[..], [(_, 0, false)]), "{ended:?}");
    let log = house.log(&id);
    let line = "Order not confirmed: Garage light state → OFF (radio error)";
    assert!(log.contains(line), "{log}");
    assert!(house.instance(&id).0.contains("idle"));

    // The control: the link fails before the order left the queue, and the OFF comes after.
    let (house, id) = window_running();
    let mut house = house.back(Went::Cleanly, 40 * MINUTE, SCHEDULE, 5 * SECOND);
    house.hand().radio_fails();
    let (ended, _) = house.play(QUARTER, vec![]);
    assert!(matches!(ended[..], [(_, 0, true)]), "{ended:?}");
    assert_eq!(house.got(0), [ON, OFF]);
    assert_eq!(house.hand().shows(0), json!(false));
    assert!(!house.log(&id).contains("not confirmed"));
}

// ---- 3. motion-light, three lamps, a radio restart ----

/// `motion-light` on three lamps, off, nobody there; the first one goes out of reach.
fn three_lamps() -> (House, String) {
    let mut rig = Rig::new();
    let garage = rig.garage();
    let mut lamps = vec![garage.light.clone()];
    for n in 1..3 {
        let relay = rig.relay(RELAY + n);
        let name = format!("Lamp {n}");
        lamps.push(rig.equipment(&name, "light_onoff", &garage.zone, &[&relay]));
    }
    let id = rig.garage_instance(&garage, json!({ "lights": lamps }));
    let mut house = House::of(rig, lamps, 3);
    house.run(10 * SECOND);
    for lamp in 0..3 {
        assert_eq!(house.got(lamp), [OFF], "at the start");
    }
    house.silent(0, true);
    (house, id)
}

#[test]
fn two_lamps_of_motion_light_are_switched_once_each_beside_a_silent_one_and_a_radio_restart() {
    // When the link fails: never, while the silent lamp is waited for, before its second try, after
    // it, and in the middle of its OFF. How many ON and OFF that lamp is sent.
    let cases = [
        (None, 2, 2),
        (Some(2), 1, 2),
        (Some(6), 1, 2),
        (Some(9), 2, 2),
        (Some(42), 2, 1),
    ];
    for (fails, ons, offs) in cases {
        let (mut house, id) = three_lamps();
        // Somebody for 20 s; the timeout of 20 s, then the OFF.
        let mut plan = vec![
            at(0, |h| h.sees(true)),
            at(20, |h| {
                assert_eq!((h.shows(1), h.shows(2)), (json!(true), json!(true)));
                h.sees(false);
            }),
            at(39, |h| assert_eq!(h.got(1), [OFF, ON], "not yet")),
            at(60, |h| h.silent(0, false)),
        ];
        if let Some(seconds) = fails {
            plan.push(at(seconds, |h| h.radio_fails()));
            plan.sort_by_key(|(at, _)| *at);
        }
        house.play(QUARTER, plan);
        for lamp in 1..3 {
            assert_eq!(house.got(lamp), [OFF, ON, OFF], "{fails:?}, lamp {lamp}");
            assert_eq!(house.hand().shows(lamp.into()), json!(false));
        }
        let first = [vec![OFF], vec![ON; ons], vec![OFF; offs]].concat();
        assert_eq!(house.got(0), first, "{fails:?}, the silent one");
        assert!(house.queue().is_empty());
        let log = house.log(&id);
        assert_eq!(log.matches("not confirmed").count(), 2, "{log}");
        assert!(!log.contains("manually"), "{log}");
    }
}

// A fault, kept as it is until its fix: the lamps should be switched off, and this test turned round.
#[test]
fn known_fault_the_lamps_whose_off_is_what_finds_the_radio_dead_stay_on() {
    // The coprocessor stops answering in a quiet moment: nothing is sent, so nothing says so until
    // the timeout's own orders. Its restart brings it back. `false`, the control: it never stops.
    for dies in [false, true] {
        let (mut house, id) = three_lamps();
        house.silent(0, false);
        let mut plan = vec![at(0, |h| h.sees(true)), at(10, |h| h.sees(false))];
        if dies {
            plan.push(at(15, |h| h.ncp.borrow_mut().mode = Mode::Silent));
        }
        let (ended, _) = house.play(QUARTER, plan);
        for lamp in 0..3 {
            let shown = house.hand().shows(lamp);
            assert_eq!(shown, json!(dies), "{ended:?}\n{}", house.log(&id));
        }
        let told = house.log(&id).matches("Order not confirmed").count();
        assert_eq!(told, if dies { 3 } else { 0 });
    }
}

#[test]
fn a_lamp_that_had_not_answered_when_the_radio_failed_stays_without_its_order() {
    // The control of the test above: the second lamp out of reach too when the link fails.
    let (mut house, _) = three_lamps();
    house.silent(1, true);
    house.play(
        15,
        vec![
            at(0, |h| h.sees(true)),
            at(2, |h| {
                h.radio_fails();
                h.silent(1, false);
            }),
        ],
    );
    assert_eq!(house.got(1), [OFF, ON], "sent once, never taken");
    let hand = house.hand();
    assert_eq!((hand.shows(1), hand.shows(2)), (json!(false), json!(true)));
}

// ---- 4. A mode orders eight silent devices, then a person orders ----

/// Ten relays, the first eight out of reach, and a mode that switches those eight off, just asked.
fn mode_on_eight_silent() -> House {
    let mut rig = Rig::new();
    rig.home
        .set_impact_storage(Arc::new(SharedFiles::default()));
    let zone = rig.zone("Garden");
    let ids: Vec<String> = (0..10)
        .map(|n| {
            let relay = rig.relay(RELAY + n);
            rig.equipment(&format!("Valve {n}"), "switch", &zone, &[&relay])
        })
        .collect();
    let (status, mode) = rig.post("/api/v1/modes", json!({"name": "Away"}));
    assert_eq!(status, 201, "{mode}");
    let mode = mode["id"].as_str().unwrap().to_string();
    let actions: Vec<_> = ids[..8]
        .iter()
        .map(
            |id| json!({"type": "order", "equipmentId": id, "orderAlias": "state", "value": false}),
        )
        .collect();
    let path = format!("/api/v1/modes/{mode}/impacts/{zone}");
    let (status, body) = rig.put(&path, json!({ "actions": actions }));
    assert_eq!(status, 200, "{body}");
    let house = House::of(rig, ids, 10);
    for relay in 0..8 {
        house.hand().silent(relay, true);
    }
    let path = format!("/api/v1/modes/{mode}/activate");
    let reply = house.hand().ask("POST", &path, &json!({}));
    let status = drain(&mut lock(&house.window.home), reply).status;
    assert_eq!(status, 200);
    assert_eq!(house.queue().unattended_len(), 8, "all given");
    house
}

/// When the order of this equipment ended, and how.
fn end_of(ended: &[Ended], equipment: usize) -> (u64, bool) {
    let mut of_it = ended.iter().filter(|e| e.1 == equipment);
    let (at, _, done) = *of_it.next().expect("told");
    assert_eq!(of_it.next(), None, "told once");
    (at, done)
}

#[test]
fn a_person_is_answered_within_a_second_while_a_mode_waits_for_eight_silent_devices() {
    let mut house = mode_on_eight_silent();
    // Another person's order, to a device out of reach, holds one of the API's two places.
    house.silent(8, true);
    let plan = vec![at(3, |h| h.person(8, true)), at(4, |h| h.person(9, true))];
    let (ended, answers) = house.play(60, plan);
    let (answered, done) = end_of(&ended, 9);
    assert!(done && answered <= 5 * SECOND, "{ended:?}");
    assert_eq!(house.got(9), [ON]);
    // The control: out of reach, "no" within the 12 s of an order, not at once.
    let (answered, done) = end_of(&ended, 8);
    let limits = 10 * SECOND..=3 * SECOND + DEADLINE_MS + 500;
    assert!(!done && limits.contains(&answered), "{ended:?}");
    assert_eq!(answers, [Err("device did not answer".to_string()), Ok(())]);
    // The mode's orders are all over, each sent twice as any, and the places are free again.
    for relay in 0..8 {
        assert_eq!(house.got(relay), [OFF, OFF], "{relay}");
        let (over, done) = end_of(&ended, relay.into());
        assert!(!done && over <= 25 * SECOND, "{ended:?}");
    }
    assert!(house.queue().is_empty());
}

#[test]
fn a_person_who_orders_one_of_the_eight_silent_devices_has_the_answer_in_time() {
    // One the mode's order is on the way to, and one whose order still waits.
    for (relay, sent) in [(0, vec![OFF, OFF]), (7, vec![])] {
        let mut house = mode_on_eight_silent();
        let (ended, answers) = house.play(60, vec![at(3, move |h| h.person(relay, true))]);
        let failed = Err("device did not answer".to_string());
        assert_eq!(answers, [failed], "{relay}: {ended:?}");
        let ends = ended.iter().filter(|e| e.1 == relay).map(|e| e.0);
        let last = ends.max().unwrap();
        assert!(last <= 3 * SECOND + DEADLINE_MS + 500, "{ended:?}");
        let got = house.got(relay as u16);
        assert_eq!(got[..sent.len()], sent, "{got:?}");
        assert!(!got[sent.len()..].contains(&OFF), "{got:?}");
    }
    // Back in reach before the mode's turn for it: the person's ON is the only order it gets.
    let mut house = mode_on_eight_silent();
    house.silent(7, false);
    let (ended, answers) = house.play(60, vec![at(3, |h| h.person(7, true))]);
    assert_eq!(answers, [Ok(())]);
    assert!(end_of(&ended, 7).0 <= 4 * SECOND, "{ended:?}");
    assert_eq!(house.got(7), [ON]);
}
