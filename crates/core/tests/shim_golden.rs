//! The golden file of the script shim (spec 088, R5). A hostile matrix runs through `ScriptRecipe`
//! at the `Recipe` trait level and records, for each case and each step, what the engine keeps
//! (the update: state text and listen set), the deadline, the lines the host logged and the error
//! (kind and text). The outcomes are compared with `fixtures/shim_golden.json`, which was recorded
//! at the code before the shim moved to Rust. The file is regenerated only by hand, with
//! `SHIM_GOLDEN_RECORD=1`; the build never writes it to make the test pass.
//!
//! The scripts observe themselves: each call of the API is wrapped by `T`, which logs its answer
//! or the class and text of its error, so what a script sees is part of what the host logs.

use std::cell::RefCell;
use std::sync::Arc;

use serde_json::{Value, json};
use solite_core::recipes::ScriptClock;
use solite_core::recipes::script::{ScriptRecipe, ScriptRuntimes, SystemRuntimes};
use solite_recipe_sdk::{
    Clock, DataBindingView, Deadline, EquipmentView, ErrorKind, Event, EventValue, Host, Level,
    OrderBindingView, OrderStatus, Recipe, Sunlight, ZoneData,
};

const T0: u64 = 1_795_252_323_120; // 2026-11-21T09:12:03.120Z
const ZONE: &str = "00000000-0000-0000-0000-000000000001";
const L1: &str = "00000000-0000-0000-0000-000000000011";
const L2: &str = "00000000-0000-0000-0000-000000000012";
const O1: &str = "00000000-0000-0000-0000-000000000021";
const S1: &str = "00000000-0000-0000-0000-000000000031";
const GOLDEN: &str = "tests/fixtures/shim_golden.json";

// ---- The host: a zone, two lights (one without an order), a sensor ----

struct Rec {
    logs: RefCell<Vec<(Level, String)>>,
    offset: i64,
    sun: Sunlight,
}

impl Host for Rec {
    fn equipment(&self, id: &str) -> Option<EquipmentView> {
        let (kind, data, orders): (&str, Vec<DataBindingView>, Vec<OrderBindingView>) = match id {
            L1 | L2 => (
                "light_onoff",
                vec![DataBindingView {
                    id: format!("{id}-d"),
                    alias: "state".into(),
                    category: Some("on_off_state".into()),
                    device_id: None,
                    key: None,
                    value: EventValue::Bool(false),
                }],
                if id == L1 {
                    vec![OrderBindingView {
                        id: "o1".into(),
                        alias: "state".into(),
                        category: Some("toggle_power".into()),
                    }]
                } else {
                    Vec::new()
                },
            ),
            O1 => (
                "sensor",
                vec![DataBindingView {
                    id: "o1-d".into(),
                    alias: "temperature".into(),
                    category: None,
                    device_id: None,
                    key: None,
                    value: EventValue::Number(21.5),
                }],
                Vec::new(),
            ),
            S1 => (
                "sensor",
                vec![DataBindingView {
                    id: "s1-d".into(),
                    alias: "motion".into(),
                    category: Some("motion".into()),
                    device_id: Some("0x01".into()),
                    key: Some("occupancy".into()),
                    value: EventValue::Bool(false),
                }],
                Vec::new(),
            ),
            _ => return None,
        };
        Some(EquipmentView {
            id: id.into(),
            name: format!("name-{id}"),
            kind: kind.into(),
            enabled: true,
            zone_id: ZONE.into(),
            data_bindings: data,
            order_bindings: orders,
        })
    }
    fn zone_equipment_ids(&self, _: &str) -> Vec<String> {
        vec![S1.into(), L1.into(), L2.into(), O1.into()]
    }
    fn zone_data(&self, id: &str) -> Option<ZoneData> {
        (id == ZONE).then_some(ZoneData {
            motion: true,
            luminosity: Some(42),
            motion_sensors: 2,
        })
    }
    fn sunlight(&self) -> Sunlight {
        self.sun.clone()
    }
    fn utc_offset_seconds(&self, _: u64) -> i64 {
        self.offset
    }
    fn order(&self, _: &str, _: &str, value: &Value) -> OrderStatus {
        if value.is_number() {
            OrderStatus::Refused
        } else if value.as_str() == Some("full") {
            OrderStatus::QueueFull
        } else {
            OrderStatus::Sent
        }
    }
    fn log(&self, level: Level, message: &str) {
        self.logs.borrow_mut().push((level, message.to_string()));
    }
}

// ---- Cases ----

#[derive(Clone)]
enum Op {
    Start(u32, Value),
    StartWith(u32, Value, String),
    Stop(u32),
    Event(u32, Event),
    Tick(u32),
    Refresh(u32, Value),
    Validate(Value),
    Deadline(u32),
}

#[derive(Clone)]
struct Step {
    op: Op,
    mono: u64,
    wall: u64,
}

struct Case {
    name: String,
    top: String,
    validate: Option<String>,
    body: String,
    steps: Vec<Step>,
    offset: i64,
    sun: Sunlight,
}

fn params() -> Value {
    json!({"zone": ZONE, "lights": [L1], "other": O1})
}

fn params2() -> Value {
    json!({"zone": ZONE, "lights": [L1, L2], "other": O1})
}

fn step(op: Op, mono: u64) -> Step {
    Step {
        op,
        mono,
        wall: T0 + mono,
    }
}

fn start(mono: u64) -> Step {
    step(Op::Start(1, params()), mono)
}

fn tick(mono: u64) -> Step {
    step(Op::Tick(1), mono)
}

fn equipment_event(equipment: &str, value: EventValue) -> Event {
    Event::Equipment {
        equipment: equipment.into(),
        alias: "state".into(),
        value,
    }
}

fn zone_event() -> Event {
    Event::Zone {
        zone: ZONE.into(),
        motion: false,
        luminosity: None,
    }
}

fn device_event() -> Event {
    Event::Device {
        device: "0x01".into(),
        key: "occupancy".into(),
        value: EventValue::Bool(true),
        was_active: Some(false),
    }
}

/// The steps most cases run: a start, the three kinds of event, two ticks an hour apart.
fn usual() -> Vec<Step> {
    vec![
        start(0),
        step(
            Op::Event(1, equipment_event(L1, EventValue::Bool(true))),
            1000,
        ),
        step(Op::Event(1, zone_event()), 1100),
        step(Op::Event(1, device_event()), 1200),
        tick(3_600_000),
        tick(7_200_000),
    ]
}

fn case(name: &str, body: &str, steps: Vec<Step>) -> Case {
    Case {
        name: name.to_string(),
        top: String::new(),
        validate: None,
        body: body.to_string(),
        steps,
        offset: 3600,
        sun: Sunlight::default(),
    }
}

/// Every script is this one: a recipe with a zone, a list of lights and one other equipment, whose
/// `start` runs `body` after the helpers.
fn source(case: &Case) -> String {
    let validate = case
        .validate
        .as_ref()
        .map(|v| format!("validate: {v},"))
        .unwrap_or_default();
    format!(
        r##"{top}
recipe({{api: 1, id: 'g', name: 'G', version: '1.0.0',
  slots: {{lights: {{type: 'equipment', name: 'L', list: true}}, other: {{type: 'equipment', name: 'O'}}}},
  {validate}
  start: function (api) {{
    function show(v) {{
      if (v === undefined) return 'undefined';
      if (typeof v === 'symbol') return 'symbol';
      if (typeof v === 'number' && v !== v) return 'NaN';
      if (typeof v === 'function') return 'fn';
      try {{ return JSON.stringify(v); }} catch (e) {{ return 'unshowable'; }}
    }}
    var cb = function () {{
      api.log('cb ' + arguments.length + ' ' + typeof this + ' ' + show(arguments[0]) + ' ' + show(arguments[1]));
    }};
    function T(label, f) {{
      try {{ api.log(label + ' => ' + show(f())); }}
      catch (e) {{ api.log(label + ' !! ' + ((e && e.name) || '?') + ': ' + (e && e.message)); }}
    }}
    {body}
  }}}});"##,
        top = case.top,
        body = case.body,
    )
}

const HOSTILE: &[&str] = &[
    r"'\ud800'",
    r"'a\udc00'",
    "{toString: function () { throw new Error('boom'); }}",
    "Symbol('s')",
    "null",
    "undefined",
    "7",
    "NaN",
    "''",
    "'a'.repeat(65)",
    "'lights'",
    "'zone'",
    "'state'",
    "'motion'",
    "BigInt(1)",
    "(function () { var o = {}; o.o = o; return o; })()",
    "function () {}",
    "'1s'",
];

/// Each group: the calls that take a value, `@@` standing for the hostile one.
const GROUPS: &[(&str, &[&str])] = &[
    (
        "on",
        &[
            "api.on(@@, 'state', cb)",
            "api.on('lights', @@, cb)",
            "api.on('lights', 'state', @@)",
        ],
    ),
    (
        "onZone",
        &["api.onZone(@@, cb)", "api.onZone('motion', @@)"],
    ),
    ("onMotionReport", &["api.onMotionReport(@@)"]),
    (
        "get",
        &[
            "api.get(@@, 'state')",
            "api.get('lights', @@)",
            "api.get('zone', @@)",
            "api.get('other', @@)",
        ],
    ),
    (
        "order",
        &[
            "api.order(@@, 'state', true)",
            "api.order('lights', @@, true)",
            "api.order('lights', 'state', @@)",
        ],
    ),
    ("after", &["api.after(@@, cb)", "api.after('1s', @@)"]),
    ("every", &["api.every(@@, cb)", "api.every('2s', @@)"]),
    ("at", &["api.at(@@, cb)", "api.at('10:30', @@)"]),
    (
        "cancel",
        &["[api.cancel(@@), api.cancel(t), api.cancel(t)]"],
    ),
    (
        "stateSet",
        &["api.state.set(@@, 1)", "api.state.set('k', @@)"],
    ),
    ("stateGet", &["api.state.get(@@)"]),
    ("stateDelete", &["api.state.delete(@@)"]),
    (
        "log",
        &["api.log(@@)", "console.warn(@@)", "console.error(@@)"],
    ),
];

fn hostile_cases(cases: &mut Vec<Case>) {
    for (group, calls) in GROUPS {
        for (i, hostile) in HOSTILE.iter().enumerate() {
            let setup = match *group {
                "cancel" => "var t = api.after('1h', cb);\n    ",
                "stateGet" | "stateDelete" => "api.state.set('k', 1); api.state.set('1', 2);\n    ",
                _ => "",
            };
            let body: String = calls
                .iter()
                .enumerate()
                .map(|(n, call)| {
                    format!(
                        "T('{group}{n}', function () {{ return {}; }});\n    ",
                        call.replace("@@", hostile)
                    )
                })
                .collect();
            cases.push(case(
                &format!("hostile/{group}/{i}"),
                &format!("{setup}{body}"),
                usual(),
            ));
        }
    }
    // `validate` and the home it is given.
    for (i, hostile) in HOSTILE.iter().enumerate() {
        let mut c = case("", "", vec![step(Op::Validate(params()), 0)]);
        c.name = format!("hostile/validate/{i}");
        c.validate = Some(format!(
            "function (params, home) {{ console.log(@@); \
             function t(f) {{ try {{ return JSON.stringify(f()); }} catch (e) {{ return e.name + ': ' + e.message; }} }} \
             return 'V' + [t(function () {{ return home.equipment(@@); }}), t(function () {{ return home.zone(@@); }}), \
             t(function () {{ return home.equipment(params.lights[0]); }}), t(function () {{ return home.zone(params.zone); }}), \
             t(function () {{ return home.equipment(params.other); }}), t(function () {{ return home.equipment('{S1}'); }}), \
             t(function () {{ return home.zone('nope'); }})].join(' | '); }}"
        ).replace("@@", hostile));
        cases.push(c);
    }
}

fn special_cases(cases: &mut Vec<Case>) {
    cases.push(case(
        "contract/callbacks",
        "api.after('1s', cb); api.every('2s', cb);
    api.on('lights', 'state', cb); api.onZone('motion', cb); api.onZone('luminosity', cb);
    api.onZone('motionSensors', cb); api.onMotionReport(cb);
    api.at('10:30', cb);",
        usual(),
    ));
    cases.push(case(
        "contract/then_seen_by_a_later_callback",
        "var ran = false;
    api.on('lights', 'state', function () { Promise.resolve().then(function () { ran = true; api.log('then ran'); }); api.log('first'); });
    api.on('lights', 'state', function () { api.log('second, then ran: ' + ran); });
    api.onZone('motion', function () { Promise.resolve().then(function () { api.log('then z'); }); api.log('z1'); });
    api.onZone('motion', function () { api.log('z2'); });",
        usual(),
    ));
    cases.push(case(
        "contract/dispatch",
        "api.on('lights', 'state', function (v, id) { api.log('a ' + show(v) + ' ' + id); api.on('lights', 'state', function () { api.log('late'); }); });
    api.on('lights', 'state', function (v, id) { api.log('b ' + show(v) + ' ' + id); });
    api.on('lights', 'other', function () { api.log('other alias'); });
    api.on('other', 'state', function () { api.log('other slot'); });",
        vec![
            start(0),
            step(Op::Event(1, equipment_event(L1, EventValue::Bool(true))), 1000),
            step(Op::Event(1, equipment_event(L2, EventValue::Bool(true))), 1100),
            step(Op::Event(1, equipment_event(O1, EventValue::Text("x".into()))), 1200),
            step(Op::Event(1, equipment_event(L1, EventValue::Null)), 1300),
            step(
                Op::Event(
                    1,
                    Event::Equipment {
                        equipment: L1.into(),
                        alias: "other".into(),
                        value: EventValue::Number(3.5),
                    },
                ),
                1400,
            ),
        ],
    ));
    // Timers.
    cases.push(case(
        "timers/huge_alone",
        "T('t', function () { return api.after(1e300, cb); });",
        vec![start(0), tick(3_600_000)],
    ));
    cases.push(case(
        "timers/huge_beside_a_nearer",
        "api.after('1s', function () { api.log('near'); }); T('t', function () { return api.after(1e300, cb); });",
        vec![start(0), tick(3_600_000), tick(7_200_000)],
    ));
    cases.push(case(
        "timers/every_huge",
        "T('t', function () { return api.every(1e300, cb); });",
        vec![start(0)],
    ));
    for ms in [
        "9007199254740991",
        "9007199254740992",
        "9007199254740993",
        "9007199254741000",
    ] {
        cases.push(case(
            &format!("timers/after_{ms}"),
            &format!("T('t', function () {{ return api.after({ms}, cb); }});"),
            vec![start(5000), tick(3_600_000)],
        ));
    }
    cases.push(case(
        "timers/sixteen_and_a_seventeenth",
        "for (var i = 0; i < 18; i++) { try { api.after('1h', cb); } catch (e) { api.log('fail ' + i + ' ' + e.name + ': ' + e.message); } }",
        vec![start(0), tick(3_600_000)],
    ));
    cases.push(case(
        "timers/mixed_kinds_to_sixteen",
        "var kinds = 0; for (var i = 0; i < 18; i++) { try { if (i % 3 === 0) api.after('1h', cb); else if (i % 3 === 1) api.every('1h', cb); else api.at('10:30', cb); } catch (e) { api.log('fail ' + i + ' ' + e.message); } }",
        vec![start(0), tick(3_600_000)],
    ));
    cases.push(case(
        "timers/cancel_forms",
        "var id = api.after('1h', cb);
    T('id', function () { return id; });
    T('string', function () { return api.cancel(String(id)); });
    T('fraction', function () { return api.cancel(1.5); });
    T('nan', function () { return api.cancel(NaN); });
    T('undefined', function () { return api.cancel(); });
    T('object', function () { return api.cancel({}); });
    T('real', function () { return api.cancel(id); });
    T('again', function () { return api.cancel(id); });
    T('next id', function () { return api.after('1h', cb); });
    T('every id', function () { return api.every('1h', cb); });
    T('at id', function () { return api.at('10:30', cb); });",
        vec![start(0), tick(3_600_000)],
    ));
    cases.push(case(
        "timers/cancelled_by_an_earlier_timer_of_the_same_tick",
        "var b;
    api.after('1s', function () { api.log('a'); T('cancel b', function () { return api.cancel(b); }); });
    b = api.after('1s', function () { api.log('b'); });
    api.after('1s', function () { api.log('c'); api.after(100, function () { api.log('added in the tick'); }); });",
        vec![start(0), tick(3_600_000), tick(7_200_000)],
    ));
    cases.push(case(
        "timers/every_behind_by_several_periods_fires_once",
        "api.every('1s', function () { api.log('every'); });",
        vec![
            start(0),
            tick(5500),
            tick(6000),
            tick(6499),
            tick(6500),
            tick(9000),
        ],
    ));
    cases.push(case(
        "timers/after_and_every_deadlines",
        "api.after(1500, function () { api.log('after'); }); api.every(2000, function () { api.log('every'); });",
        vec![start(100), tick(1500), tick(1700), tick(2100), tick(4100)],
    ));
    cases.push(case(
        "timers/timer_that_throws",
        "api.after('1s', function () { throw new Error('late'); }); api.after('1s', function () { api.log('after the throw'); });
    api.every('1s', function () { throw 'text'; });",
        vec![start(0), tick(3_600_000), tick(7_200_000)],
    ));
    // `at`.
    let mut c = case(
        "at/forms",
        "var forms = ['07:30', '7:30', '24:00', '07:60', '07:5', '07.5:30', ' 7:30', '07:30:00', '', '0x7:30', '1e1:00', '-1:30', '23:59', '00:00', 7, null, undefined];
    for (var i = 0; i < forms.length; i++) {
      (function (f, n) { T('at' + n, function () { return api.at(f, cb); }); })(forms[i], i);
    }",
        vec![start(0), tick(3_600_000)],
    );
    c.steps = vec![start(0)];
    cases.push(c);
    cases.push(case(
        "at/forms_split",
        "var forms = ['07:30', '7:30', '24:00', '07:60', '07:5', '07.5:30', ' 7:30', '07:30:00'];
    for (var i = 0; i < forms.length; i++) { try { api.cancel(api.at(forms[i], cb)); api.log('ok ' + i); } catch (e) { api.log('no ' + i + ' ' + e.message); } }",
        vec![start(0)],
    ));
    cases.push(case(
        "at/forms_split_2",
        "var forms = ['', '0x7:30', '1e1:00', '-1:30', '23:59', '00:00', 7, null, undefined];
    for (var i = 0; i < forms.length; i++) { try { api.cancel(api.at(forms[i], cb)); api.log('ok ' + i); } catch (e) { api.log('no ' + i + ' ' + e.message); } }",
        vec![start(0)],
    ));
    let mut c = case(
        "at/waits_for_the_clock",
        "api.at('10:30', function () { api.log('at fired'); });",
        Vec::new(),
    );
    c.steps = vec![
        Step {
            op: Op::Start(1, params()),
            mono: 0,
            wall: 0,
        },
        Step {
            op: Op::Tick(1),
            mono: 1000,
            wall: 0,
        },
        step(Op::Tick(1), 2000),
        step(Op::Tick(1), 3000),
        Step {
            op: Op::Tick(1),
            mono: 4000,
            wall: T0 + 20 * 60_000,
        },
        Step {
            op: Op::Tick(1),
            mono: 5000,
            wall: T0 + 24 * 3_600_000 + 20 * 60_000,
        },
        Step {
            op: Op::Tick(1),
            mono: 6000,
            wall: T0 + 25 * 3_600_000,
        },
    ];
    cases.push(c);
    let mut c = case(
        "at/starts_with_the_clock_set",
        "api.at('10:30', function () { api.log('at fired'); }); api.at('09:00', function () { api.log('nine'); });",
        Vec::new(),
    );
    c.steps = vec![
        start(0),
        Step {
            op: Op::Tick(1),
            mono: 1000,
            wall: T0 + 20 * 60_000,
        },
        Step {
            op: Op::Tick(1),
            mono: 2000,
            wall: T0 + 24 * 3_600_000,
        },
    ];
    cases.push(c);
    // `now()`.
    for (name, offset, sun, walls) in [
        (
            "now/paris",
            3600,
            Sunlight::default(),
            vec![
                T0,
                T0 + 14 * 3_600_000,
                T0 + 38 * 3_600_000,
                1_000_000_000_000,
                0,
            ],
        ),
        (
            "now/west_with_sun",
            -18_000,
            Sunlight {
                is_daylight: Some(true),
                sunrise: Some("2026-11-21T06:30:00.000Z".into()),
                sunset: Some("2026-11-21T16:00:00.000Z".into()),
            },
            vec![T0, T0 + 3 * 3_600_000, T0 + 10 * 3_600_000],
        ),
        (
            "now/night_sun_unknown",
            0,
            Sunlight {
                is_daylight: Some(false),
                sunrise: None,
                sunset: None,
            },
            vec![T0, 86_400_000 * 3 + 23 * 3_600_000 + 59 * 60_000],
        ),
    ] {
        let mut c = case(
            name,
            "api.onZone('motion', function () { api.log('now ' + show(api.now())); var n = api.now(); api.log(Object.keys(n).join(',') + ' ' + show(Date.now()) + ' ' + new Date().toISOString() + ' ' + typeof Date()); });
    T('at start', function () { return api.now(); });",
            Vec::new(),
        );
        c.offset = offset;
        c.sun = sun;
        c.steps = vec![start(0)];
        for (i, wall) in walls.iter().enumerate() {
            c.steps.push(Step {
                op: Op::Event(1, zone_event()),
                mono: 1000 * (i as u64 + 1),
                wall: *wall,
            });
        }
        cases.push(c);
    }
    let mut c = case(
        "now/clock_not_set",
        "api.onZone('motion', function () { api.log('now ' + show(api.now())); });
    T('at start', function () { return api.now(); });",
        Vec::new(),
    );
    c.steps = vec![
        Step {
            op: Op::Start(1, params()),
            mono: 0,
            wall: 0,
        },
        Step {
            op: Op::Event(1, zone_event()),
            mono: 1000,
            wall: 0,
        },
    ];
    cases.push(c);
    // The state.
    for (key_name, key, extra) in [
        ("ascii", "k", 8usize),
        ("e_acute", "\\u00e9", 9),
        ("euro", "\\u20ac", 10),
        ("emoji", "\\ud83d\\ude00", 11),
    ] {
        for total in [511usize, 512, 513] {
            cases.push(case(
                &format!("state/{key_name}_{total}"),
                &format!(
                    "T('set', function () {{ return api.state.set('{key}', 'x'.repeat({})); }});
    T('get', function () {{ return api.state.get('{key}').length; }});",
                    total - extra
                ),
                vec![start(0)],
            ));
        }
    }
    for total in [511usize, 512, 513] {
        // A value of three-byte characters and of two-byte ones, the rest ASCII.
        cases.push(case(
            &format!("state/wide_value_{total}"),
            &format!(
                "T('set', function () {{ return api.state.set('k', '\\u20ac'.repeat(60) + '\\u00e9'.repeat(30) + 'x'.repeat({})); }});",
                total - 8 - 180 - 60
            ),
            vec![start(0)],
        ));
    }
    cases.push(case(
        "state/replace_keeps_the_place_delete_and_reset",
        "api.state.set('a', 1); api.state.set('b', {n: [1, 2, {\"k\": 3}]}); api.state.set('c', 'x');
    api.state.set('a', 'again');
    T('delete b', function () { return api.state.delete('b'); });
    T('delete b again', function () { return api.state.delete('b'); });
    api.state.set('b', null);
    T('get a', function () { return api.state.get('a'); });
    T('get c', function () { return api.state.get('c'); });
    T('get missing', function () { return api.state.get('zz'); });
    T('number key', function () { api.state.set(12, true); return api.state.get('12'); });
    T('undefined key', function () { api.state.set(undefined, 4); return api.state.get('undefined'); });
    T('look-alikes', function () { api.state.set('d', {k: 1}); api.state.set('k', '\"k\":2'); return [api.state.get('k'), api.state.get('d')]; });
    T('quote key', function () { api.state.set('a\"b', 1); return [api.state.get('a\"b'), api.state.delete('a\"b')]; });
    T('undefined value', function () { return api.state.set('u', undefined); });
    T('function value', function () { return api.state.set('u', cb); });
    T('toJSON value', function () { return api.state.set('j', {toJSON: function () { return 'from toJSON'; }}); });
    T('nan value', function () { api.state.set('nan', NaN); return api.state.get('nan'); });",
        vec![start(0), step(Op::Event(1, zone_event()), 1000)],
    ));
    cases.push(case(
        "state/lone_surrogates",
        "T('set', function () { return api.state.set('\\ud800', '\\udc00 a \\ud83d'); });
    T('get', function () { return [api.state.get('\\ud800'), api.state.get('\\ufffd')]; });
    T('pair', function () { api.state.set('ok', '\\ud83d\\ude00'); return api.state.get('ok'); });",
        vec![start(0)],
    ));
    cases.push(case(
        "state/refused_set_leaves_the_state",
        "api.state.set('a', 'x'.repeat(480));
    T('over', function () { return api.state.set('b', 'y'.repeat(100)); });
    T('over replace', function () { return api.state.set('a', 'z'.repeat(600)); });
    T('shrink', function () { return api.state.set('a', 'w'); });
    T('now fits', function () { return api.state.set('b', 'y'.repeat(100)); });",
        vec![start(0)],
    ));
    for (name, state) in [
        ("keys_in_javascript_order", r#"{"b":1,"2":1.0,"a":"x"}"#),
        ("not_an_object", "[1,2]"),
        ("garbage", "{\"a\":"),
        ("a_string", "\"text\""),
        ("null", "null"),
        (
            "escaped_surrogates",
            r#"{"a":"\ud800","\udc00":1,"ok":"😀"}"#,
        ),
        ("nested", r#"{"a":{"k":1,"d":[1,{"k":2}]},"k":"\"k\":2"}"#),
        ("empty", "{}"),
        ("unicode_key", r#"{"é":1,"€":"é"}"#),
    ] {
        cases.push(case(
            &format!("state/restore_{name}"),
            "T('keys', function () { return [api.state.get('b'), api.state.get('2'), api.state.get('a'), api.state.get('k'), api.state.get('d')]; });
    T('set new', function () { return api.state.set('n', 1); });
    T('set old', function () { return api.state.set('a', 'new'); });",
            vec![step(Op::StartWith(1, params(), state.to_string()), 0)],
        ));
    }
    // The log.
    for n in [19usize, 20, 21, 22, 40] {
        cases.push(case(
            &format!("log/{n}_lines"),
            &format!(
                "for (var i = 0; i < {n}; i++) {{ if (i % 3 === 0) api.log('l' + i); else if (i % 3 === 1) console.warn('w' + i); else console.error('e' + i); }}"
            ),
            vec![start(0)],
        ));
    }
    cases.push(case(
        "log/throwing_text_after_the_twentieth_line",
        "for (var i = 0; i < 20; i++) api.log('l' + i);
    api.log({toString: function () { throw new Error('not converted'); }});
    api.log({toString: function () { throw new Error('not converted either'); }});
    api.log('dropped');",
        vec![start(0)],
    ));
    cases.push(case(
        "log/throwing_text_inside_the_twenty",
        "T('throw', function () { return api.log({toString: function () { throw new Error('converted'); }}); });
    T('symbol', function () { return api.log(Symbol('s')); });
    api.log(undefined); api.log(null); api.log(12.5); api.log([1, 2]); api.log({}); api.log(function () { return 1; });",
        vec![start(0)],
    ));
    cases.push(case(
        "log/outside_a_call",
        "globalThis.kept = api; api.on('lights', 'state', function () { api.log('in a call'); });",
        vec![start(0)],
    ));
    for (name, text) in [
        ("399", "'x'.repeat(399)"),
        ("400", "'x'.repeat(400)"),
        ("401", "'x'.repeat(401)"),
        ("pair_at_399", "'x'.repeat(399) + '\\ud83d\\ude00' + 'tail'"),
        ("pair_at_398", "'x'.repeat(398) + '\\ud83d\\ude00' + 'tail'"),
        ("lone_high_at_399", "'x'.repeat(399) + '\\ud83d' + 'tail'"),
        ("lone_high_at_398", "'x'.repeat(398) + '\\ud83d' + 'tail'"),
        ("lone_low_at_399", "'x'.repeat(399) + '\\ude00' + 'tail'"),
        (
            "lone_halves",
            "'a\\ud800b\\udc00c\\ud800\\ud800d\\udc00\\udc00'",
        ),
        ("long_pairs", "'\\ud83d\\ude00'.repeat(250)"),
        ("long_multi_byte", "'\\u20ac'.repeat(500)"),
    ] {
        cases.push(case(
            &format!("log/line_{name}"),
            &format!("api.log({text}); console.warn({text}); console.error({text});"),
            vec![start(0)],
        ));
    }
    // Pairs and handlers.
    cases.push(case(
        "pairs/thirty_two_and_a_33rd",
        "for (var i = 0; i < 34; i++) { try { api.on('lights', 'a' + i, cb); } catch (e) { api.log('fail ' + i + ' ' + e.name + ': ' + e.message); } }
    try { api.on('lights', 'a0', cb); api.log('repeat of an alias: ok'); } catch (e) { api.log('repeat ' + e.message); }",
        vec![start(0)],
    ));
    cases.push(case(
        "pairs/two_ids_per_alias",
        "for (var i = 0; i < 18; i++) { try { api.on('lights', 'a' + i, cb); } catch (e) { api.log('fail ' + i + ' ' + e.name + ': ' + e.message); } }",
        vec![step(Op::Start(1, params2()), 0)],
    ));
    cases.push(case(
        "pairs/the_same_alias_twice_is_one_pair",
        "for (var i = 0; i < 30; i++) api.on('lights', 'state', cb);
    api.on('other', 'state', cb);
    for (var j = 0; j < 31; j++) { try { api.on('lights', 'b' + j, cb); } catch (e) { api.log('fail ' + j + ' ' + e.message); } }",
        usual(),
    ));
    cases.push(case(
        "pairs/aliases_of_64_and_65_bytes",
        "T('64', function () { return api.on('lights', 'a'.repeat(64), cb); });
    T('65', function () { return api.on('lights', 'a'.repeat(65), cb); });
    T('64 multi', function () { return api.on('lights', '\\u20ac'.repeat(21) + 'a', cb); });
    T('65 multi', function () { return api.on('lights', '\\u20ac'.repeat(21) + 'ab', cb); });
    T('emoji', function () { return api.on('lights', '\\ud83d\\ude00'.repeat(16), cb); });
    T('emoji 17', function () { return api.on('lights', '\\ud83d\\ude00'.repeat(17), cb); });
    T('number alias', function () { return api.on('lights', 12, cb); });",
        usual(),
    ));
    cases.push(case(
        "pairs/refresh_removes_an_equipment",
        "api.on('lights', 'state', function (v, id) { api.log('state ' + id + ' ' + show(v) + ' ' + JSON.stringify(api.params.lights)); });
    api.onZone('motion', function () { api.log('zone'); });
    api.onMotionReport(function (v, id) { api.log('report ' + id); });",
        vec![
            step(Op::Start(1, params2()), 0),
            step(Op::Event(1, equipment_event(L1, EventValue::Bool(true))), 1000),
            step(Op::Event(1, equipment_event(L2, EventValue::Bool(true))), 1100),
            step(Op::Refresh(1, params()), 1200),
            step(Op::Event(1, equipment_event(L1, EventValue::Bool(false))), 1300),
            step(Op::Event(1, equipment_event(L2, EventValue::Bool(false))), 1400),
            step(Op::Event(1, device_event()), 1500),
            step(Op::Refresh(1, json!({"zone": ZONE, "lights": [], "other": O1})), 1600),
            step(Op::Event(1, equipment_event(L1, EventValue::Bool(false))), 1700),
        ],
    ));
    cases.push(case(
        "pairs/handlers_added_during_a_refresh_gap",
        "api.on('other', 'state', function () { api.log('other'); });",
        vec![
            start(0),
            step(Op::Refresh(1, json!({"zone": ZONE, "lights": [L1]})), 100),
            step(
                Op::Event(1, equipment_event(O1, EventValue::Bool(true))),
                200,
            ),
        ],
    ));
    // Zone data.
    cases.push(case(
        "zone/get_and_on_zone",
        "T('motion', function () { return api.get('zone', 'motion'); });
    T('luminosity', function () { return api.get('zone', 'luminosity'); });
    T('sensors', function () { return api.get('zone', 'motionSensors'); });
    T('other', function () { return api.get('zone', 'other'); });
    T('list', function () { return api.get('lights', 'state'); });
    T('single', function () { return api.get('other', 'temperature'); });
    T('single missing', function () { return api.get('other', 'nope'); });
    T('unknown', function () { return api.get('nope', 'state'); });
    T('count', function () { return api.get('lights', 'state').length; });
    api.onZone('motion', function (a, b) { api.log('m ' + show(a) + ' ' + show(b) + ' ' + show(api.get('zone', 'motion'))); });
    api.onZone('luminosity', function (a) { api.log('l ' + show(a)); });
    api.onZone('motionSensors', function (a) { api.log('s ' + show(a)); });
    T('bad zone', function () { return api.onZone('nope', cb); });",
        vec![
            start(0),
            step(Op::Event(1, zone_event()), 1000),
            step(
                Op::Event(
                    1,
                    Event::Zone {
                        zone: ZONE.into(),
                        motion: true,
                        luminosity: Some(300),
                    },
                ),
                1100,
            ),
        ],
    ));
    cases.push(case(
        "zone/motion_reports_per_sensor",
        "api.onMotionReport(function (v, id, was) { api.log('report ' + show(v) + ' ' + id + ' ' + show(was) + ' ' + arguments.length); });
    api.onMotionReport(function (v, id) { api.log('second ' + show(v)); });",
        vec![
            start(0),
            step(Op::Event(1, device_event()), 1000),
            step(
                Op::Event(
                    1,
                    Event::Device {
                        device: "0x01".into(),
                        key: "occupancy".into(),
                        value: EventValue::Bool(false),
                        was_active: Some(true),
                    },
                ),
                1100,
            ),
            step(
                Op::Event(
                    1,
                    Event::Device {
                        device: "0x99".into(),
                        key: "occupancy".into(),
                        value: EventValue::Bool(false),
                        was_active: Some(true),
                    },
                ),
                1200,
            ),
        ],
    ));
    // get and order.
    cases.push(case(
        "order/answers",
        "T('ok', function () { return api.order('lights', 'state', true); });
    T('number', function () { return api.order('lights', 'state', 7); });
    T('full', function () { return api.order('lights', 'state', 'full'); });
    T('no binding', function () { return api.order('lights', 'nope', true); });
    T('other slot', function () { return api.order('other', 'state', true); });
    T('object', function () { return api.order('lights', 'state', {a: [1, 'b']}); });
    T('toJSON', function () { return api.order('lights', 'state', {toJSON: function () { return 5; }}); });
    T('null', function () { return api.order('lights', 'state', null); });
    T('zone slot', function () { return api.order('zone', 'state', true); });
    T('number alias', function () { return api.order('lights', 12, true); });",
        vec![step(Op::Start(1, params2()), 0)],
    ));
    cases.push(case(
        "slot/coerced_as_a_property_key",
        "T('hasOwnProperty', function () { return api.get('hasOwnProperty', 'x'); });
    T('proto', function () { return api.get('__proto__', 'x'); });
    T('constructor', function () { return api.on('constructor', 'x', cb); });
    T('toString', function () { return api.order('toString', 'x', 1); });
    T('object slot', function () { return api.get({toString: function () { return 'lights'; }}, 'state'); });
    T('array slot', function () { return api.get(['lights'], 'state'); });
    T('number slot', function () { return api.get(0, 'state'); });
    T('on object slot', function () { return api.on({toString: function () { return 'lights'; }}, 'state', cb); });",
        usual(),
    ));
    // The script's own mistakes.
    cases.push(case(
        "script/start_throws",
        "api.log('before'); api.state.set('a', 1); api.after('1s', cb); throw new Error('boom');",
        vec![start(0), tick(3_600_000)],
    ));
    cases.push(case(
        "script/start_throws_text",
        "throw 'plain text';",
        vec![start(0)],
    ));
    cases.push(case(
        "script/start_throws_null",
        "throw null;",
        vec![start(0)],
    ));
    cases.push(case(
        "script/start_throws_object",
        "throw {message: 12};",
        vec![start(0)],
    ));
    cases.push(case(
        "script/start_overflows_the_stack",
        "function f() { f(); } f();",
        vec![start(0)],
    ));
    cases.push(case(
        "script/handler_overflows_the_stack",
        "function f() { f(); }
    api.on('lights', 'state', function () { api.log('first'); f(); });
    api.on('lights', 'state', function () { api.log('never'); });",
        vec![
            start(0),
            step(
                Op::Event(1, equipment_event(L1, EventValue::Bool(true))),
                1000,
            ),
        ],
    ));
    cases.push(case(
        "script/handler_throws",
        "api.on('lights', 'state', function () { throw new Error('one'); });
    api.on('lights', 'state', function () { api.log('two'); throw {message: 'obj'}; });
    api.on('lights', 'state', function () { api.log('three'); throw undefined; });
    api.on('lights', 'state', function () { api.log('four'); throw 'str'; });",
        usual(),
    ));
    cases.push(case(
        "script/promises",
        "api.onZone('motion', function () {
      var p = Promise.reject(new Error('unhandled'));
      var q = Promise.reject(new Error('handled later')); q.catch(function () { api.log('caught'); });
      Promise.resolve().then(function () { throw new Error('in a then'); });
      Promise.reject('plain');
      Promise.reject(undefined);
      for (var i = 0; i < 12; i++) Promise.reject(new Error('many ' + i));
    });
    api.on('lights', 'state', function () { Promise.resolve().then(function f() { f(); f(); }); });",
        vec![
            start(0),
            step(Op::Event(1, zone_event()), 1000),
            step(Op::Event(1, equipment_event(L1, EventValue::Bool(true))), 1100),
        ],
    ));
    cases.push(case(
        "script/long_rejection",
        "api.onZone('motion', function () { Promise.reject(new Error('x'.repeat(2000))); });",
        vec![start(0), step(Op::Event(1, zone_event()), 1000)],
    ));
    let mut c = case(
        "script/console_at_load",
        "api.log('in start');",
        vec![start(0)],
    );
    c.top =
        "console.log('at load'); console.warn({toString: function () { throw new Error('x'); }});"
            .into();
    cases.push(c);
    cases.push(case(
        "script/api_object",
        "T('keys', function () { return Object.keys(api); });
    T('params', function () { return api.params; });
    T('state keys', function () { return Object.keys(api.state); });
    T('mode', function () { return api.mode(); });
    T('energy claim', function () { return api.energy.claim(); });
    T('energy release', function () { return api.energy.release(); });
    T('history', function () { return api.history(); });
    var st = api.state; T('detached set', function () { st.set('d', 1); return st.get('d'); });
    var after = api.after; T('detached after', function () { return after('1h', cb); });
    var on = api.on; T('detached on', function () { return on('lights', 'state', cb); });
    var now = api.now; T('detached now', function () { return now(); });
    var log = api.log; T('detached log', function () { return log('detached'); });
    T('api.log is console.log', function () { return api.log === console.log; });
    T('console keys', function () { return Object.keys(console); });
    T('shim hidden', function () { return [typeof __host, typeof __solite_shim, Object.keys(globalThis).indexOf('__solite_shim')]; });
    T('Date', function () { return [typeof Date.now(), new Date(0).toISOString(), typeof Date.UTC(2000, 1), Date.parse('2000-01-01T00:00:00Z'), new Date() instanceof Date]; });",
        vec![start(0)],
    ));
    // Validate.
    let mut c = case("script/validate_text_and_failures", "", Vec::new());
    c.validate = Some(
        "function (params, home) { if (params.lights.length === 2) return 'two lights'; if (params.lights.length === 0) throw new Error('none'); \
         if (params.lights.length === 3) { function f() { f(); } f(); } return home.equipment(params.lights[0]).name; }"
            .into(),
    );
    c.steps = vec![
        step(Op::Validate(params()), 0),
        step(Op::Validate(params2()), 0),
        step(Op::Validate(json!({"zone": ZONE, "lights": []})), 0),
        step(
            Op::Validate(json!({"zone": ZONE, "lights": [L1, L2, O1]})),
            0,
        ),
    ];
    cases.push(c);
    // Two instances, a stale API object.
    cases.push(case(
        "instances/stale_api_object",
        "globalThis.n = (globalThis.n || 0) + 1;
    if (globalThis.n === 1) { globalThis.old = api; api.state.set('first', 1); api.on('lights', 'state', function () { api.log('first instance handler'); }); api.after('1h', function () { api.log('first timer'); }); }
    else {
      T('stale after', function () { return old.after('2h', function () { api.log('stale timer fired'); }); });
      T('stale every', function () { return old.every('2h', cb); });
      T('stale at', function () { return old.at('10:30', cb); });
      T('stale cancel', function () { return old.cancel(1); });
      T('stale set', function () { return old.state.set('stale', 1); });
      T('stale get', function () { return old.state.get('first'); });
      T('stale delete', function () { return old.state.delete('first'); });
      T('stale on', function () { return old.on('lights', 'state', cb); });
      T('stale onZone', function () { return old.onZone('motion', cb); });
      T('stale onMotionReport', function () { return old.onMotionReport(cb); });
      T('stale read', function () { return old.get('lights', 'state'); });
      T('stale order', function () { return old.order('lights', 'state', true); });
      T('stale log', function () { return old.log('stale log'); });
      T('stale now', function () { return typeof old.now().time; });
      api.state.set('second', 2);
    }",
        vec![
            start(0),
            step(Op::Stop(1), 100),
            step(Op::Start(1, params()), 200),
            step(Op::Event(1, equipment_event(L1, EventValue::Bool(true))), 1000),
            step(Op::Event(1, zone_event()), 1100),
            tick(3_600_000),
            tick(7_200_000),
        ],
    ));
    cases.push(case(
        "instances/stale_after_in_its_own_case",
        "globalThis.n = (globalThis.n || 0) + 1;
    if (globalThis.n === 1) globalThis.old = api;
    else { T('stale after', function () { return old.after('2h', cb); }); T('own after', function () { return api.after('2h', cb); }); }",
        vec![start(0), step(Op::Stop(1), 100), step(Op::Start(1, params()), 200), tick(7_200_000)],
    ));
    cases.push(case(
        "instances/stale_every_and_at",
        "globalThis.n = (globalThis.n || 0) + 1;
    if (globalThis.n === 1) globalThis.old = api;
    else { T('stale every', function () { return old.every('2h', cb); }); T('stale at', function () { return old.at('10:30', cb); }); T('own every', function () { return api.every('2h', cb); }); }",
        vec![start(0), step(Op::Stop(1), 100), step(Op::Start(1, params()), 200), tick(7_200_000)],
    ));
    cases.push(case(
        "instances/restart_without_stop",
        "globalThis.n = (globalThis.n || 0) + 1;
    api.state.set('n', globalThis.n); api.after('1h', function () { api.log('timer of start ' + globalThis.n); });
    api.on('lights', 'state', function () { api.log('handler of start ' + globalThis.n); });",
        vec![
            start(0),
            step(Op::Start(1, params()), 100),
            step(Op::Event(1, equipment_event(L1, EventValue::Bool(true))), 1000),
            tick(3_600_000),
        ],
    ));
    cases.push(case(
        "instances/two_instances_and_a_cross_call",
        "globalThis.apis = globalThis.apis || []; globalThis.apis.push(api);
    var mine = globalThis.apis.length;
    function cross() {
      var other = globalThis.apis[0];
      T('A log', function () { return other.log('logged through A'); });
      T('A set', function () { return other.state.set('from B', 1); });
      T('A after', function () { return other.after('1h', cb); });
      T('A on', function () { return other.on('lights', 'again', cb); });
      T('A read', function () { return other.get('lights', 'state'); });
    }
    api.on('lights', 'state', function () {
      api.log('instance ' + mine + ' hears');
      if (mine === 2) cross();
      api.state.set('heard', mine);
    });
    api.after('1h', function () { api.log('timer of ' + mine); });",
        vec![
            start(0),
            step(Op::Start(2, params()), 10),
            step(
                Op::Event(2, equipment_event(L1, EventValue::Bool(true))),
                1000,
            ),
            step(Op::Deadline(1), 1000),
            step(
                Op::Event(1, equipment_event(L1, EventValue::Bool(true))),
                1100,
            ),
            tick(3_600_000),
            step(Op::Tick(2), 3_600_000),
            step(Op::Stop(2), 3_700_000),
            step(Op::Deadline(1), 3_700_000),
            step(
                Op::Event(1, equipment_event(L1, EventValue::Bool(true))),
                3_800_000,
            ),
        ],
    ));
    cases.push(case(
        "instances/refresh_keeps_params_object",
        "api.on('lights', 'state', function () { api.log(JSON.stringify(api.params) + ' ' + JSON.stringify(api.get('lights', 'state'))); });",
        vec![
            start(0),
            step(Op::Refresh(1, params2()), 100),
            step(Op::Event(1, equipment_event(L2, EventValue::Bool(true))), 1000),
        ],
    ));
}

fn all_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    hostile_cases(&mut cases);
    special_cases(&mut cases);
    cases
}

// ---- Running a case ----

fn level(l: Level) -> &'static str {
    match l {
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}

fn deadline(d: Deadline) -> String {
    format!("{d:?}")
}

/// The outcome of a call. Since spec 098 an update carries the state only when it changed: the
/// golden file keeps the state the engine serves after the call, which the recipe is asked for
/// (`served`), and a state the update does carry must be that one.
fn update(
    u: Result<Option<solite_recipe_sdk::Update>, solite_recipe_sdk::RecipeError>,
    served: Option<String>,
) -> Value {
    match u {
        Ok(None) => json!({"ok": null}),
        Ok(Some(u)) => {
            if let Some(carried) = &u.state {
                assert_eq!(
                    Some(carried),
                    served.as_ref(),
                    "the update's state is not the recipe's"
                );
            }
            json!({"ok": {"state": served, "listen": u.listen.map(|l| l.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())}})
        }
        Err(e) => {
            json!({"err": [match e.kind { ErrorKind::Instance => "instance", ErrorKind::Recipe => "recipe" }, e.message]})
        }
    }
}

fn run(case: &Case) -> Value {
    let host = Rec {
        logs: RefCell::new(Vec::new()),
        offset: case.offset,
        sun: case.sun.clone(),
    };
    let runtimes: Arc<dyn ScriptRuntimes> = Arc::new(SystemRuntimes);
    let clock: ScriptClock = Arc::new(|| 0);
    let src = source(case);
    let mut recipe = match ScriptRecipe::load(&src, &runtimes, &clock) {
        Ok((recipe, _)) => recipe,
        Err(error) => return json!({"name": case.name, "load_error": error}),
    };
    let mut records = Vec::new();
    for s in &case.steps {
        let clock = Clock {
            mono: s.mono,
            wall: s.wall,
        };
        host.logs.borrow_mut().clear();
        let (label, handle, result) = match &s.op {
            Op::Start(h, p) => {
                let result = recipe.start(&host, *h, p, clock).map(Some);
                ("start", Some(*h), update(result, recipe.state(*h)))
            }
            Op::StartWith(h, p, state) => {
                let result = recipe
                    .start_with_state(&host, *h, p, clock, state)
                    .map(Some);
                (
                    "start_with_state",
                    Some(*h),
                    update(result, recipe.state(*h)),
                )
            }
            Op::Stop(h) => {
                recipe.stop(*h);
                ("stop", Some(*h), json!({"ok": null}))
            }
            Op::Event(h, e) => {
                let result = recipe.on_event(&host, *h, e, clock);
                ("event", Some(*h), update(result, recipe.state(*h)))
            }
            Op::Tick(h) => {
                let result = recipe.tick(&host, *h, clock);
                ("tick", Some(*h), update(result, recipe.state(*h)))
            }
            Op::Refresh(h, p) => {
                let result = recipe.refresh(&host, *h, p).map(Some);
                ("refresh", Some(*h), update(result, recipe.state(*h)))
            }
            Op::Validate(p) => (
                "validate",
                None,
                match recipe.validate(&host, p) {
                    Ok(()) => json!({"ok": null}),
                    Err(e) => {
                        json!({"err": [match e.kind { ErrorKind::Instance => "instance", ErrorKind::Recipe => "recipe" }, e.message]})
                    }
                },
            ),
            Op::Deadline(h) => ("deadline", Some(*h), json!({"ok": null})),
        };
        let failed_recipe = result["err"][0] == "recipe";
        let logs: Vec<Value> = host
            .logs
            .borrow()
            .iter()
            .map(|(l, m)| json!([level(*l), m]))
            .collect();
        let deadline = handle.map(|h| deadline(recipe.next_deadline(&host, h)));
        records.push(json!({
            "op": label, "mono": s.mono, "wall": s.wall, "result": result, "logs": logs,
            "deadline": deadline,
        }));
        if failed_recipe {
            // The engine drops a recipe that failed as a whole.
            records.push(json!({"op": "dropped"}));
            break;
        }
    }
    json!({"name": case.name, "steps": records})
}

fn golden() -> Value {
    Value::Array(all_cases().iter().map(run).collect())
}

/// The differences from main's code that spec 088 accepts, each written here (the file itself is
/// never edited): a stale API object, the one of an instance that stopped whatever handle the
/// engine gave again, changes nothing the engine keeps (R3). What its calls answered came from the
/// dead object's own bookkeeping (a counter, its timers, its state), which the engine no longer
/// holds: `after`, `every` and `at` answer 0, `cancel` and `state.delete` answer `false`,
/// `state.get` answers `undefined`. (case, line the file records, line now expected)
const ACCEPTED: &[(&str, &str, &str)] = &[
    (
        "pairs/thirty_two_and_a_33rd",
        "repeat of an alias: ok",
        "repeat Too many handlers (at most 32)",
    ),
    (
        "instances/stale_api_object",
        "stale after => 2",
        "stale after => 0",
    ),
    (
        "instances/stale_api_object",
        "stale every => 3",
        "stale every => 0",
    ),
    (
        "instances/stale_api_object",
        "stale at => 4",
        "stale at => 0",
    ),
    (
        "instances/stale_api_object",
        "stale cancel => true",
        "stale cancel => false",
    ),
    (
        "instances/stale_api_object",
        "stale get => 1",
        "stale get => undefined",
    ),
    (
        "instances/stale_api_object",
        "stale delete => true",
        "stale delete => false",
    ),
    (
        "instances/stale_after_in_its_own_case",
        "stale after => 1",
        "stale after => 0",
    ),
    (
        "instances/stale_every_and_at",
        "stale every => 1",
        "stale every => 0",
    ),
    (
        "instances/stale_every_and_at",
        "stale at => 2",
        "stale at => 0",
    ),
];

/// The case that registers 40 handlers: spec 088 R8 bounds them (`Too many handlers (at most 32)`,
/// new, approved by the user on 2026-12-01), so main's outcome cannot be kept; it is not compared,
/// and the bound is tested in `script_recipes.rs` and in `book.rs`.
const BEYOND_THE_NEW_BOUND: &[&str] = &["pairs/the_same_alias_twice_is_one_pair"];

fn accept_changes(recorded: &mut Value) {
    for (case, old, new) in ACCEPTED {
        let found = recorded
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .filter(|c| c["name"] == *case)
            .flat_map(|c| c["steps"].as_array_mut().unwrap().iter_mut())
            .filter_map(|step| step["logs"].as_array_mut())
            .flatten()
            .find(|line| line[1] == *old)
            .map(|line| line[1] = Value::String((*new).to_string()));
        assert!(found.is_some(), "the golden file has no `{old}` in {case}");
    }
}

#[test]
fn the_shim_gives_the_outcomes_recorded_in_the_golden_file() {
    let now = golden();
    if let Some(out) = std::env::var_os("SHIM_GOLDEN_OUT") {
        // A look at the current outcomes, for a person comparing: nothing is compared or recorded.
        std::fs::write(out, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    if std::env::var_os("SHIM_GOLDEN_RECORD").is_some() {
        std::fs::write(&path, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path).expect("the golden file");
    let recorded: Value = serde_json::from_str(&text).unwrap();
    let mut recorded = recorded;
    accept_changes(&mut recorded);
    let mut now = now;
    for list in [&mut recorded, &mut now] {
        list.as_array_mut()
            .unwrap()
            .retain(|c| !BEYOND_THE_NEW_BOUND.contains(&c["name"].as_str().unwrap_or("")));
    }
    let (a, b) = (recorded.as_array().unwrap(), now.as_array().unwrap());
    let mut differences = Vec::new();
    let names: Vec<String> = a
        .iter()
        .zip(b)
        .filter(|(was, is)| was != is)
        .map(|(was, _)| was["name"].to_string())
        .collect();
    for (was, is) in a.iter().zip(b) {
        if was != is {
            differences.push(format!(
                "case {}:\n  recorded {}\n  now      {}",
                was["name"],
                was.to_string().chars().take(1500).collect::<String>(),
                is.to_string().chars().take(1500).collect::<String>()
            ));
        }
    }
    assert!(
        differences.is_empty() && a.len() == b.len(),
        "{} case(s) differ (recorded {}, now {}): {}\n{}",
        differences.len(),
        a.len(),
        b.len(),
        names.join(", "),
        differences
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn the_golden_file_is_deterministic() {
    let cases = all_cases();
    for case in cases.iter().step_by(37) {
        assert_eq!(run(case), run(case), "{}", case.name);
    }
}
