//! The examples the core and the interface share (spec 123 R1), in `fixtures/binding-plans.json`:
//! - `devices`: every device of `scenarios/` as the box holds it once paired, and hand-made ones
//!   for the cases no scenario has;
//! - `rules`: for each type with a contract, the alias of each data and order a device of the box
//!   can have, whether the type binds it or the person adds it by hand;
//! - `plans`: for each device, type and channel, the bindings as `[key, alias]`.
//!
//! `ui/src/lib/binding-plans.test.ts` reads the same file. The contracts themselves
//! (`equipments/contracts.rs`) are in `ui/src/lib/equipment-contracts.json`, which the interface
//! loads. Both are written only with `SOLITE_WRITE_FIXTURES=1`, and compared otherwise.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use solite_core::devices::{
    DeviceData, DeviceOrder, DeviceWithDetails, Devices, Id, ValueType, catalog, parse_list,
};
use solite_core::equipments::candidates::candidates;
use solite_core::equipments::contracts::{Besides, CONTRACTS, Role, Source, USUAL_NAMES};
use solite_core::equipments::propose::plan;
use solite_core::equipments::rules::{self, Side};
use solite_core::equipments::{Alias, EquipmentType};
use solite_core::radio::{NetworkSettings, Radio};
use solite_sim::{FakeClock, Scenario, SimTransport};

const T0: u64 = 1_795_252_323_120;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Fixture {
    devices: Vec<Example>,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default)]
    plans: Vec<Plan>,
}

/// The alias each data and order of the catalogue takes on one type, by its key.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Rule {
    #[serde(rename = "type")]
    kind: String,
    data: BTreeMap<String, String>,
    orders: BTreeMap<String, String>,
}

/// The bindings of one device for one type, on one channel when there are several.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Plan {
    device: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    channel: Option<String>,
    data: Vec<(String, String)>,
    orders: Vec<(String, String)>,
}

/// A device with its data and orders in the order the box serves them; the ids are derived from
/// the position by the readers.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Example {
    name: String,
    data: Vec<Point>,
    orders: Vec<Point>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Point {
    key: String,
    /// Absent for an order without a category.
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    #[serde(rename = "type")]
    kind: String,
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kind_name(value: solite_core::devices::ValueType) -> String {
    serde_json::to_value(value)
        .unwrap()
        .as_str()
        .unwrap()
        .to_string()
}

fn example(name: String, device: &DeviceWithDetails) -> Example {
    Example {
        name,
        data: device
            .data
            .iter()
            .map(|d| Point {
                key: d.key.to_string(),
                category: Some(d.category.to_string()),
                kind: kind_name(d.value_type),
            })
            .collect(),
        orders: device
            .orders
            .iter()
            .map(|o| Point {
                key: o.key.to_string(),
                category: o.category.as_deref().map(str::to_string),
                kind: kind_name(o.value_type),
            })
            .collect(),
    }
}

/// Plays a whole scenario on the simulated radio, pairing open all along, and gives the devices
/// the box then holds, named `<scenario>/<id>`, in the scenario's order.
fn paired(file: &Path) -> Vec<Example> {
    let stem = file.file_stem().unwrap().to_str().unwrap().to_string();
    let scenario = Scenario::load(file).unwrap();
    let clock = FakeClock::default();
    let time = clock.time.clone();
    let transport = SimTransport::for_scenario(&scenario, None, 1, clock).unwrap();
    let reader = time.clone();
    let mut radio = Radio::new(transport, Box::new(move || reader.get()));
    radio.identify().unwrap();
    let mut random = {
        let mut n = 0u32;
        move |buffer: &mut [u8]| {
            n += 1;
            for (at, byte) in buffer.iter_mut().enumerate() {
                *byte = n.to_le_bytes()[at % 4];
            }
            Ok(())
        }
    };
    radio
        .start_network(
            &NetworkSettings::default(),
            None,
            false,
            &mut random,
            &mut |_| Ok(()),
        )
        .unwrap();

    let mut devices = Devices::new();
    let start = time.get();
    // Past the last event, time for its device to be set up.
    let end = start + scenario.events.last().map_or(0, |e| e.at_ms) + 60_000;
    let mut reopen = start;
    while time.get() < end {
        if time.get() >= reopen {
            radio.permit_join(254).unwrap();
            reopen = time.get() + 250_000;
        }
        let events = radio.poll_pairing().unwrap();
        let now = T0 + (time.get() - start);
        for activity in radio.take_activity() {
            devices.apply_activity(&activity, now);
        }
        for event in &events {
            devices.apply(event, now, &mut random).unwrap();
        }
    }

    scenario
        .devices
        .iter()
        .map(|spec| {
            let source = format!("0x{:016x}", u64::from_be_bytes(spec.eui64));
            let device = devices
                .list()
                .iter()
                .find(|d| *d.device.source_device_id == *source)
                .unwrap_or_else(|| panic!("{stem}: {} was not paired", spec.id));
            example(format!("{stem}/{}", spec.id), device)
        })
        .collect()
}

/// The scenarios' devices, in the order of the file names; a device with the same data and
/// orders as one before it is left out.
fn from_scenarios() -> Vec<Example> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(repository().join("scenarios"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let mut examples: Vec<Example> = Vec::new();
    for file in files {
        for found in paired(&file) {
            if !examples
                .iter()
                .any(|e| e.data == found.data && e.orders == found.orders)
            {
                examples.push(found);
            }
        }
    }
    examples
}

fn points(list: &[(&str, &str, &str)]) -> Vec<Point> {
    list.iter()
        .map(|(key, category, kind)| Point {
            key: (*key).to_string(),
            category: (!category.is_empty()).then(|| (*category).to_string()),
            kind: (*kind).to_string(),
        })
        .collect()
}

fn made(name: &str, data: &[(&str, &str, &str)], orders: &[(&str, &str, &str)]) -> Example {
    Example {
        name: format!("made/{name}"),
        data: points(data),
        orders: points(orders),
    }
}

/// The cases of spec 123 R1 that no scenario has: `(key, category, type)`, an empty category for
/// an order without one.
fn hand_made() -> Vec<Example> {
    const LONG: &str = "a_vendor_reading_with_a_long_name_36";
    vec![
        made(
            "relay-duo-metering",
            &[
                ("state_l1", "on_off_state", "boolean"),
                ("state_l2", "on_off_state", "boolean"),
                ("voltage", "voltage", "number"),
                ("power", "power", "number"),
                ("energy", "energy", "number"),
                ("current", "current", "number"),
            ],
            &[
                ("state_l1", "toggle_power", "boolean"),
                ("state_l2", "toggle_power", "boolean"),
            ],
        ),
        made(
            "dimmer-duo",
            &[
                ("state_l1", "on_off_state", "boolean"),
                ("state_l2", "on_off_state", "boolean"),
                ("brightness_l1", "light_brightness", "number"),
                ("brightness_l2", "light_brightness", "number"),
            ],
            &[
                ("state_l1", "toggle_power", "boolean"),
                ("state_l2", "toggle_power", "boolean"),
                ("brightness_l1", "set_brightness", "number"),
                ("brightness_l2", "set_brightness", "number"),
            ],
        ),
        made(
            "door-end-state",
            &[
                ("position", "shutter_position", "number"),
                ("state", "generic", "text"),
            ],
            &[
                ("state", "shutter_move", "text"),
                ("position", "set_shutter_position", "number"),
            ],
        ),
        made(
            "gate-contact",
            &[
                ("contact", "contact_door", "boolean"),
                ("state", "on_off_state", "boolean"),
            ],
            &[("state", "toggle_power", "boolean")],
        ),
        made(
            "gate-triggers",
            &[("contact", "contact_door", "boolean")],
            &[
                ("command", "", "text"),
                ("gate_trigger", "", "boolean"),
                ("R1", "", "boolean"),
                ("R2", "", "boolean"),
                ("R3", "", "boolean"),
                ("R4", "", "boolean"),
                ("R5", "", "boolean"),
                ("pulse", "gate_trigger", "boolean"),
            ],
        ),
        made(
            "door-own-word",
            &[
                ("position", "shutter_position", "number"),
                ("door", "generic", "text"),
            ],
            &[
                ("door", "shutter_move", "text"),
                ("position", "set_shutter_position", "number"),
            ],
        ),
        made(
            "light-colour-keys",
            &[
                ("state", "on_off_state", "boolean"),
                ("brightness", "light_brightness", "number"),
            ],
            &[
                ("state", "toggle_power", "boolean"),
                ("brightness", "set_brightness", "number"),
                ("color_temperature", "", "number"),
                ("color_temp_startup", "", "number"),
                ("color_hs", "", "text"),
                ("color", "", "text"),
                ("colour", "", "text"),
            ],
        ),
        made(
            "thermostat",
            &[
                ("local_temperature", "temperature", "number"),
                ("outdoor", "temperature_outdoor", "number"),
                ("setpoint", "setpoint", "number"),
                ("running", "power", "boolean"),
                ("mode", "operation_mode", "text"),
            ],
            &[
                ("setpoint", "set_setpoint", "number"),
                ("mode", "set_operation_mode", "text"),
                ("child_lock", "", "boolean"),
            ],
        ),
        made(
            "thermostat-on-off",
            &[
                ("local_temperature", "temperature", "number"),
                ("setpoint", "setpoint", "number"),
                ("state", "on_off_state", "boolean"),
            ],
            &[
                ("setpoint", "set_setpoint", "number"),
                ("state", "toggle_power", "boolean"),
            ],
        ),
        made(
            "valve",
            &[
                ("state", "on_off_state", "boolean"),
                ("battery", "battery", "number"),
                ("flow", "generic", "number"),
                ("current_device_status", "generic", "text"),
            ],
            &[
                ("state", "toggle_power", "boolean"),
                ("irrigation_duration", "", "number"),
                ("irrigation_interval", "", "number"),
                ("irrigation_capacity", "", "number"),
                ("total_number", "", "number"),
                ("auto_close_when_water_shortage", "", "boolean"),
            ],
        ),
        made(
            "many-data",
            &[
                ("temperature", "temperature", "number"),
                ("humidity", "humidity", "number"),
                ("pressure", "pressure", "number"),
                ("illuminance", "luminosity", "number"),
                ("co2", "co2", "number"),
                ("voc", "voc", "number"),
                ("noise", "noise", "number"),
                ("occupancy", "motion", "boolean"),
                ("water_leak", "water_leak", "boolean"),
                ("battery", "battery", "number"),
            ],
            &[],
        ),
        made(
            "long-alias",
            &[
                (LONG, "generic", "number"),
                ("temperature", "temperature", "number"),
                ("setpoint", "setpoint", "number"),
            ],
            &[(LONG, "", "number"), ("setpoint", "set_setpoint", "number")],
        ),
    ]
}

fn types_with_rules() -> impl Iterator<Item = EquipmentType> {
    EquipmentType::ALL
        .into_iter()
        .filter(|kind| rules::has_rules(*kind))
}

fn rule(kind: EquipmentType) -> Rule {
    let alias = |side: Side, key: &str, category: &str, value: ValueType| {
        let alias = rules::resolve_alias(key, kind, side, Some(category), value);
        (format!("{key} ({category})"), alias)
    };
    Rule {
        kind: kind.as_str().to_string(),
        data: catalog::all_data()
            .map(|d| alias(Side::Data, d.key, d.category, d.value_type))
            .collect(),
        orders: catalog::all_orders()
            .map(|o| alias(Side::Order, o.key, o.category, o.value_type))
            .collect(),
    }
}

/// The device of an example, its ids derived from the positions. Built by hand: a device read by
/// the box is cut at its bounds, and some examples are past them.
fn device_of(example: &Example) -> DeviceWithDetails {
    let id = |kind: u8, at: usize| {
        Id::parse(&format!(
            "{kind:02x}0000{at:02x}-0000-4000-8000-000000000000"
        ))
        .unwrap()
    };
    let value_type = |name: &str| -> ValueType { serde_json::from_value(name.into()).unwrap() };
    let json = serde_json::json!([{
        "id": id(0xd0, 0).to_string(), "integrationId": "solite",
        "sourceDeviceId": "0x00124b00ee000123", "name": example.name, "zoneId": null,
        "source": "solite", "status": "online", "powerSource": "mains", "lastSeen": null,
        "createdAt": solite_core::devices::format_iso(T0),
        "updatedAt": solite_core::devices::format_iso(T0), "data": [], "orders": [],
    }]);
    let mut device = parse_list(&json.to_string()).unwrap().remove(0);
    device.data = example
        .data
        .iter()
        .enumerate()
        .map(|(at, p)| DeviceData {
            id: id(0xda, at),
            key: p.key.clone().into(),
            value_type: value_type(&p.kind),
            category: p.category.clone().unwrap_or_default().into(),
            value: serde_json::Value::Null,
            unit: None,
            last_updated: None,
            last_changed: None,
        })
        .collect();
    device.orders = example
        .orders
        .iter()
        .enumerate()
        .map(|(at, p)| DeviceOrder {
            id: id(0xdb, at),
            key: p.key.clone().into(),
            value_type: value_type(&p.kind),
            category: p.category.clone().map(Into::into),
            min: None,
            max: None,
            value_on: None,
            value_off: None,
        })
        .collect();
    device
}

fn plans(examples: &[Example]) -> Vec<Plan> {
    let mut all = Vec::new();
    for example in examples {
        let device = device_of(example);
        for kind in types_with_rules() {
            let found = candidates(kind, &device.data, &device.orders);
            let channels: Vec<Option<&str>> = if found.len() > 1 {
                found.iter().map(|c| Some(c.id)).collect()
            } else {
                vec![None]
            };
            for channel in channels {
                let planned = plan(&device, kind, channel);
                let named = |bindings: &[(Id, Alias)], key: &dyn Fn(Id) -> String| {
                    bindings
                        .iter()
                        .map(|(id, alias)| (key(*id), alias.to_string()))
                        .collect()
                };
                all.push(Plan {
                    device: example.name.clone(),
                    kind: kind.as_str().to_string(),
                    channel: channel.map(str::to_string),
                    data: named(&planned.data, &|id| {
                        let found = device.data.iter().find(|d| d.id == id);
                        found.unwrap().key.to_string()
                    }),
                    orders: named(&planned.orders, &|id| {
                        let found = device.orders.iter().find(|o| o.id == id);
                        found.unwrap().key.to_string()
                    }),
                });
            }
        }
    }
    all
}

/// One element per line, so that the file stays small and a change reads in a diff.
fn written(fixture: &Fixture) -> String {
    fn lines<T: Serialize>(list: &[T]) -> String {
        list.iter()
            .map(|item| serde_json::to_string(item).unwrap())
            .collect::<Vec<_>>()
            .join(",\n")
    }
    format!(
        "{{\n\"devices\": [\n{}\n],\n\"rules\": [\n{}\n],\n\"plans\": [\n{}\n]\n}}\n",
        lines(&fixture.devices),
        lines(&fixture.rules),
        lines(&fixture.plans)
    )
}

/// Every difference between two lists of items told apart by a label, field by field.
fn differences<T: Serialize>(built: &[T], held: &[T], label: fn(&T) -> String) -> Vec<String> {
    let index = |list: &[T]| -> BTreeMap<String, serde_json::Value> {
        list.iter()
            .map(|item| (label(item), serde_json::to_value(item).unwrap()))
            .collect()
    };
    let (built, held) = (index(built), index(held));
    let mut found = Vec::new();
    for name in built.keys().chain(held.keys()).collect::<BTreeSet<_>>() {
        let (Some(core), Some(file)) = (built.get(name), held.get(name)) else {
            let side = if built.contains_key(name) {
                "the core"
            } else {
                "the file"
            };
            found.push(format!("{name}: only in {side}"));
            continue;
        };
        let core = core.as_object().unwrap();
        for (field, mine) in core {
            let theirs = &file[field.as_str()];
            if mine == theirs {
                continue;
            }
            found.push(format!("{name}, {field}: core {mine}, file {theirs}"));
        }
    }
    found
}

/// The contracts as the interface loads them: what is empty is left out, one type per line.
fn contracts_json() -> String {
    let role = |r: &Role| {
        let mut out = serde_json::json!({"role": r.role});
        for (name, list) in [("data", r.data), ("orders", r.orders), ("keys", r.keys)] {
            if !list.is_empty() {
                out[name] = serde_json::json!(list);
            }
        }
        if r.own_key {
            out["ownKey"] = true.into();
        }
        if r.own_use {
            out["ownUse"] = true.into();
        }
        out
    };
    let types: Vec<String> = CONTRACTS
        .iter()
        .map(|c| {
            let source = match c.source {
                Source::Device => "device",
                Source::Output => "output",
                Source::Channel => "channel",
            };
            let mut out = serde_json::json!({
                "source": source,
                "roles": c.roles.iter().map(role).collect::<Vec<_>>(),
            });
            match c.besides {
                Besides::None => {}
                Besides::Readings => out["besides"] = "readings".into(),
                Besides::All => out["besides"] = "all".into(),
            }
            format!("\"{}\": {out}", c.kind.as_str())
        })
        .collect();
    let names: BTreeMap<&str, &str> = USUAL_NAMES.into_iter().collect();
    format!(
        "{{\n\"names\": {},\n\"types\": {{\n{}\n}}\n}}\n",
        serde_json::to_string(&names).unwrap(),
        types.join(",\n")
    )
}

/// Writes the file when asked, never green while writing: a variable left in a shell would hide a
/// difference.
fn write_when_asked(file: &Path, text: &str) {
    if std::env::var("SOLITE_WRITE_FIXTURES").is_ok_and(|v| v == "1") {
        std::fs::write(file, text).unwrap();
        panic!("the file is written: run again without SOLITE_WRITE_FIXTURES");
    }
}

#[test]
fn the_interface_loads_the_contracts_of_the_core() {
    let file = repository().join("ui/src/lib/equipment-contracts.json");
    let built = contracts_json();
    write_when_asked(&file, &built);
    let held = std::fs::read_to_string(&file).unwrap_or_default();
    for (built, held) in built.lines().zip(held.lines()) {
        assert_eq!(built, held, "SOLITE_WRITE_FIXTURES=1 writes the file again");
    }
    assert_eq!(built, held, "SOLITE_WRITE_FIXTURES=1 writes the file again");
}

#[test]
fn the_examples_are_those_of_the_shared_file() {
    let mut devices = from_scenarios();
    devices.extend(hand_made());
    let built = Fixture {
        rules: types_with_rules().map(rule).collect(),
        plans: plans(&devices),
        devices,
    };
    for kind in types_with_rules() {
        assert!(
            built
                .plans
                .iter()
                .any(|p| p.kind == kind.as_str() && !(p.data.is_empty() && p.orders.is_empty())),
            "no example gives {} a binding",
            kind.as_str()
        );
    }
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/binding-plans.json");
    write_when_asked(&file, &written(&built));
    let held: Fixture = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let mut found = differences(&built.devices, &held.devices, |d| {
        format!("device {}", d.name)
    });
    found.extend(differences(&built.rules, &held.rules, |r| {
        format!("rules of type {}", r.kind)
    }));
    found.extend(differences(&built.plans, &held.plans, |p| {
        let channel = p.channel.as_deref().unwrap_or("-");
        format!("device {}, type {}, channel {channel}", p.device, p.kind)
    }));
    assert!(
        found.is_empty(),
        "{} differences with the file (SOLITE_WRITE_FIXTURES=1 writes it again):\n{}",
        found.len(),
        found.join("\n")
    );
}
