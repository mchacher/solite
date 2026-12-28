//! A light bound to several modules is one light (spec 122): what a recipe reads and sends, the
//! plug that meters it, and `ofPlug` in the API.

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use solite_core::radio::zcl::Command;
use solite_core::recipes::script::SystemRuntimes;
use support::*;

/// One command per zone change: on, off or a level, chosen by what the zone's motion does.
const SCRIPT: &str = r#"
recipe({
  api: 1,
  id: "lights-probe",
  name: "Lights probe",
  description: "d",
  slots: {
    zone: { type: "zone", name: "Zone", required: true },
    lights: { type: "equipment", name: "Lights", required: true, list: true },
    value: { type: "text", name: "Value", required: true },
  },
  start: function (api) {
    api.onZone("motion", function () {
      var value = api.params.value;
      if (value === "read") return api.log("read " + JSON.stringify(api.get("lights", "state")));
      var level = Number(value);
      var refused = isNaN(level)
        ? api.order("lights", "state", value)
        : api.order("lights", "brightness", level);
      api.log("refused " + JSON.stringify(refused.map(function (r) { return r.reason; })));
    });
  },
});
"#;

/// A module written as a device: its EUI ends in `n`.
struct Module {
    n: u8,
    /// Its `state` reading.
    on: bool,
    /// It never reported: its `state` reading is null.
    silent: bool,
    measures: bool,
    /// The range of its brightness order, when it dims.
    dims: Option<(i64, i64)>,
    online: bool,
    /// The type of its on/off order: `text` has no command, so it refuses.
    toggle: &'static str,
}

fn module(n: u8) -> Module {
    Module {
        n,
        on: false,
        silent: false,
        measures: false,
        dims: None,
        online: true,
        toggle: "boolean",
    }
}

fn device(m: &Module) -> Value {
    let mut data = vec![if m.silent {
        ("state", "on_off_state", "boolean", Value::Null, None)
    } else {
        ("state", "on_off_state", "boolean", json!(m.on), Some(T0))
    }];
    if m.measures {
        data.push(("power", "power", "number", json!(3), Some(T0)));
    }
    let mut device = device_json(m.n, &format!("Module {}", m.n), false, &data);
    let order = |j: u8, key: &str, category: &str, kind: &str| {
        json!({
            "id": format!("0e{:02x}{j:02x}00-0000-4000-8000-000000000000", m.n),
            "deviceId": device["id"],
            "key": key,
            "type": kind,
            "category": category,
        })
    };
    let mut orders = vec![order(0, "state", "toggle_power", m.toggle)];
    if let Some((min, max)) = m.dims {
        let mut brightness = order(1, "brightness", "set_brightness", "number");
        brightness["min"] = json!(min);
        brightness["max"] = json!(max);
        orders.push(brightness);
    }
    device["orders"] = json!(orders);
    if !m.online {
        device["status"] = json!("offline");
        // Silent for two days: offline whenever the statuses are judged again.
        device["lastSeen"] = json!(solite_core::devices::format_iso(T0 - 48 * HOUR));
    }
    device
}

struct Room {
    rig: Rig,
    zone: String,
    light: String,
}

/// A light of these modules, bound in their order as `state`, `state_2`... and `brightness`,
/// `brightness_2`..., in a zone with a motion sensor.
fn room(modules: &[Module]) -> Room {
    let mut rig = Rig::new();
    let zone = rig.zone("Salon");
    let pir = rig.motion_sensor(PIR);
    rig.equipment("Motion", "sensor", &zone, &[&pir]);
    let devices: Vec<Value> = modules.iter().map(device).collect();
    rig.add_devices(devices.clone());
    let light = rig.equipment("Lamp", "light_dimmable", &zone, &[]);
    let mut dimmers = 0;
    for (i, device) in devices.iter().enumerate() {
        let suffix = |n: usize| {
            if n == 0 {
                String::new()
            } else {
                format!("_{}", n + 1)
            }
        };
        let base = format!("/api/v1/equipments/{light}");
        let (status, body) = rig.post(
            &format!("{base}/data-bindings"),
            json!({"deviceDataId": device["data"][0]["id"], "alias": format!("state{}", suffix(i))}),
        );
        assert_eq!(status, 201, "{body}");
        for order in device["orders"].as_array().unwrap() {
            let alias = if order["key"] == "state" {
                format!("state{}", suffix(i))
            } else {
                dimmers += 1;
                format!("brightness{}", suffix(dimmers - 1))
            };
            let (status, body) = rig.post(
                &format!("{base}/order-bindings"),
                json!({"deviceOrderId": order["id"], "alias": alias}),
            );
            assert_eq!(status, 201, "{body}");
        }
    }
    Room { rig, zone, light }
}

impl Room {
    /// The script told `value`, run once; its log line and the commands sent, by module.
    fn run(&mut self, value: &str) -> (String, Vec<(u8, Command)>) {
        self.rig
            .load_script(SCRIPT, Arc::new(SystemRuntimes), Arc::new(|| 0))
            .unwrap();
        let (status, body) = self.rig.post(
            "/api/v1/recipe-instances",
            json!({"recipeId": "lights-probe",
                   "params": {"zone": self.zone, "lights": [self.light], "value": value}}),
        );
        assert_eq!(status, 201, "{body}");
        let id = body["id"].as_str().unwrap().to_string();
        self.rig.report(&motion(PIR, true));
        let mut sent = Vec::new();
        while let Some(queued) = self.rig.home.orders().take(self.rig.now) {
            sent.extend(
                queued
                    .request
                    .commands
                    .iter()
                    .map(|c| (c.eui64[7], c.command)),
            );
            self.rig.home.orders().done();
        }
        let line = self.rig.messages(&id).pop().unwrap_or_default();
        (line, sent)
    }

    fn of_plug(&mut self) -> Vec<Value> {
        let (status, body) = self.rig.get(&format!("/api/v1/equipments/{}", self.light));
        assert_eq!(status, 200);
        body["orderBindings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b.get("ofPlug").cloned().unwrap_or(Value::Null))
            .collect()
    }
}

#[test]
fn a_recipe_drives_every_module_and_an_off_ends_with_the_first() {
    let (_, sent) = room(&[module(1), module(2)]).run("ON");
    assert_eq!(sent, [(1, Command::On), (2, Command::On)]);
    let (_, sent) = room(&[module(1), module(2)]).run("OFF");
    assert_eq!(sent, [(2, Command::Off), (1, Command::Off)]);
}

#[test]
fn a_light_is_on_when_only_the_second_module_is() {
    let second = Module {
        on: true,
        ..module(2)
    };
    let (line, _) = room(&[module(1), second]).run("read");
    assert_eq!(line, "read [true]");
}

#[test]
fn an_offline_module_left_on_does_not_keep_the_light_on_unless_all_are_offline() {
    let gone = |n| Module {
        on: true,
        online: false,
        ..module(n)
    };
    let (line, _) = room(&[module(1), gone(2)]).run("read");
    assert_eq!(line, "read [false]");
    let (line, _) = room(&[gone(1), gone(2)]).run("read");
    assert_eq!(line, "read [true]");
    // The first is online and never reported: unknown, whatever the other is frozen on.
    for on in [true, false] {
        let silent = Module {
            silent: true,
            ..module(1)
        };
        let frozen = Module { on, ..gone(2) };
        let (line, _) = room(&[silent, frozen]).run("read");
        assert_eq!(line, "read [null]");
    }
    let mut room = room(&[module(1), gone(2)]);
    let (_, body) = room.rig.get(&format!("/api/v1/equipments/{}", room.light));
    assert_eq!(
        body["statusReason"]["offlineDeviceIds"],
        json!(["d0020000-0000-4000-8000-000000000000"])
    );
}

#[test]
fn the_plug_that_meters_the_light_is_not_a_module() {
    let plug = |n| Module {
        measures: true,
        ..module(n)
    };
    let lamp = |n| Module {
        dims: Some((0, 254)),
        ..module(n)
    };
    // The plug second: the lamp alone, as before; the plug's order says so.
    let mut after = room(&[lamp(1), plug(2)]);
    assert_eq!(after.of_plug(), [Value::Null, Value::Null, json!(true)]);
    assert_eq!(after.run("ON").1, [(1, Command::On)]);
    // The plug first: the first order alone, as before.
    let mut before = room(&[plug(1), lamp(2)]);
    assert_eq!(before.of_plug()[0], json!(true));
    assert_eq!(before.run("OFF").1, [(1, Command::Off)]);
    // The plug first, two lamps after it: still the first order alone.
    let mut three = room(&[plug(1), lamp(2), lamp(3)]);
    assert_eq!(three.run("OFF").1, [(1, Command::Off)]);
    // A plug left on beside a lamp that is off: the light is off.
    let fed = Module {
        on: true,
        ..plug(2)
    };
    assert_eq!(room(&[lamp(1), fed]).run("read").0, "read [false]");
    // Relays that all measure are all modules.
    let mut both = room(&[plug(1), plug(2)]);
    assert_eq!(both.of_plug(), [Value::Null, Value::Null]);
    assert_eq!(both.run("ON").1, [(1, Command::On), (2, Command::On)]);
}

#[test]
fn a_brightness_is_the_same_share_of_each_dimmers_scale_and_never_the_minimum() {
    let two = || {
        [
            Module {
                dims: Some((0, 254)),
                ..module(1)
            },
            Module {
                dims: Some((0, 100)),
                ..module(2)
            },
        ]
    };
    let (_, sent) = room(&two()).run("64");
    assert_eq!(
        sent,
        [(1, Command::MoveToLevel(64)), (2, Command::MoveToLevel(25))]
    );
    let (_, sent) = room(&two()).run("1");
    assert_eq!(
        sent,
        [(1, Command::MoveToLevel(1)), (2, Command::MoveToLevel(1))]
    );
}

#[test]
fn a_module_that_refuses_leaves_the_others_driven_and_the_recipe_gets_the_failure() {
    let refuses = |n| Module {
        toggle: "text",
        ..module(n)
    };
    let (line, sent) = room(&[module(1), refuses(2), module(3)]).run("ON");
    assert_eq!(sent, [(1, Command::On), (3, Command::On)]);
    assert_eq!(line, r#"refused ["value refused"]"#);
}

#[test]
fn a_light_with_one_module_is_read_and_driven_as_before() {
    let (_, sent) = room(&[module(1)]).run("ON");
    assert_eq!(sent, [(1, Command::On)]);
    let lit = Module {
        on: true,
        ..module(1)
    };
    let (line, _) = room(&[lit]).run("read");
    assert_eq!(line, "read [true]");
}
