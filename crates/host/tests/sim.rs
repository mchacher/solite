//! `--sim`: the host program on the simulated radio, from a scenario file.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

/// A host program that is killed and reaped when the test ends, however it ends.
struct Reaped(std::process::Child);

impl std::ops::Deref for Reaped {
    type Target = std::process::Child;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Reaped {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const SNZB02: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scenarios/snzb02.json");
const EUI: &str = "0x00124B0012345678";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh data folder name, not created.
fn data_dir() -> PathBuf {
    std::env::temp_dir().join(format!(
        "solite-sim-host-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ))
}

fn host() -> Command {
    Command::new(env!("CARGO_BIN_EXE_solite-host"))
}

fn run(args: &[&str], cwd: Option<&Path>) -> Output {
    let mut command = host();
    command.args(args);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    command.output().expect("the host program starts")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8 output")
}

fn lines(output: &Output) -> Vec<String> {
    text(&output.stdout).lines().map(str::to_string).collect()
}

#[test]
fn pair_on_the_snzb02_scenario_shows_the_device_its_reporting_and_its_measures() {
    let dir = data_dir();
    let dir_text = dir.to_str().unwrap();
    // Speed 20: the join (2 s) comes at once, the measures (every 30 s) every second and a half,
    // after the reporting is set up.
    let output = run(
        &[
            "--sim", SNZB02, "--pair", "5", "--speed", "20", "--data", dir_text,
        ],
        None,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let out = lines(&output);
    assert_eq!(out[0], solite_core::banner());
    assert_eq!(out[1], format!("radio: sim {SNZB02}"));
    assert!(out[2].starts_with("ezsp: protocol 13, stack type 2, EmberZNet 7.4.4.0"));
    assert_eq!(out[3], "radio address: 0x8C6FB9FFFE123456");
    assert!(out[4].starts_with("network: formed, channel 15"), "{out:?}");
    assert_eq!(out[5], "pairing: open for 5 s");
    assert!(out[6].starts_with(&format!("joined: {EUI} (0x")), "{out:?}");
    assert_eq!(out[7], format!("device: {EUI} eWeLink TH01"));
    assert_eq!(
        out[8],
        format!("reporting: {EUI} temperature, humidity, battery")
    );
    assert!(
        out.contains(&format!("{EUI} temperature 19.5 °C")),
        "{out:?}"
    );
    assert!(out.contains(&format!("{EUI} humidity 54.5 %")), "{out:?}");
    assert!(out.contains(&format!("{EUI} battery 100 %")), "{out:?}");
    assert_eq!(out.last().unwrap(), "pairing: closed");
    // The radio's memory and the host's backup are in the data folder.
    assert!(dir.join("sim-snzb02.json").is_file());
    assert!(dir.join("network.json").is_file());

    // `--listen` on the same scenario and data resumes the network and shows measures.
    let mut child = Reaped(
        host()
            .args([
                "--sim", SNZB02, "--listen", "--speed", "100", "--data", dir_text,
            ])
            .stdout(Stdio::piped())
            .spawn()
            .expect("the host program starts"),
    );
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let (sender, receiver) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in stdout.lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let mut shown = Vec::new();
    while !shown.iter().any(|l: &String| l.contains("temperature")) {
        match receiver.recv_timeout(Duration::from_secs(20)) {
            Ok(line) => shown.push(line),
            Err(_) => {
                let _ = child.kill();
                panic!("the host stopped or stayed silent: {shown:?}");
            }
        }
    }
    let signal = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(signal.success());
    assert_eq!(child.wait().unwrap().code(), Some(130));
    assert_eq!(shown[1], format!("radio: sim {SNZB02}"));
    assert!(
        shown[4].starts_with("network: resumed, channel 15"),
        "{shown:?}"
    );
    assert_eq!(shown[5], "listening");
    assert_eq!(shown[6], format!("{EUI} temperature 19.5 °C"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sim_with_radio_speed_without_sim_or_speed_out_of_range_prints_the_usage_and_exits_2() {
    let cases: [&[&str]; 9] = [
        &["--sim", SNZB02, "--radio", "tcp://127.0.0.1:1"],
        &["--radio", "tcp://127.0.0.1:1", "--sim", SNZB02],
        &["--radio", "tcp://127.0.0.1:1", "--speed", "10"],
        &["--speed", "10"],
        &["--sim", SNZB02, "--speed", "0"],
        &["--sim", SNZB02, "--speed", "101"],
        &["--sim", SNZB02, "--speed", "1.5"],
        &["--sim", SNZB02, "--speed", "fast"],
        &["--sim"],
    ];
    for args in cases {
        let output = run(args, None);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let usage = text(&output.stderr);
        assert!(
            usage.contains("--radio") && usage.contains("--sim"),
            "{usage}"
        );
        assert!(text(&output.stdout).is_empty(), "{args:?}");
    }
}

#[test]
fn a_missing_scenario_file_is_a_one_line_error_and_exit_1() {
    let missing = data_dir().join("nothing.json");
    let file = missing.to_str().unwrap();
    let output = run(&["--sim", file], None);
    assert_eq!(output.status.code(), Some(1));
    let error = text(&output.stderr);
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.starts_with(&format!("scenario: {file}: ")), "{error}");
}

#[test]
fn sim_without_data_writes_under_solite_data_sim_and_never_touches_the_real_backup() {
    let cwd = data_dir();
    std::fs::create_dir_all(&cwd).unwrap();
    let output = run(
        &["--sim", SNZB02, "--pair", "2", "--speed", "100"],
        Some(&cwd),
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let sim = cwd.join("solite-data/sim");
    assert!(sim.join("network.json").is_file());
    assert!(sim.join("sim-snzb02.json").is_file());
    assert!(
        !cwd.join("solite-data/network.json").exists(),
        "the real radio's backup is never touched"
    );
    std::fs::remove_dir_all(&cwd).unwrap();
}

#[test]
fn a_formed_network_in_the_scenario_is_resumed_as_made_by_another_program() {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let scenario = dir.join("formed.json");
    let formed = std::fs::read_to_string(SNZB02)
        .unwrap()
        .replace("\"none\"", "\"formed\"");
    std::fs::write(&scenario, formed).unwrap();
    let data = dir.join("data");
    let output = run(
        &[
            "--sim",
            scenario.to_str().unwrap(),
            "--pair",
            "1",
            "--speed",
            "100",
            "--data",
            data.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let out = lines(&output);
    assert_eq!(
        out[4],
        "network: resumed (made by another program), channel 15, PAN 0x5A5A, \
         extended PAN 0x5A5A5A5A5A5A5A5A"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

const GARAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scenarios/garage.json");

#[test]
fn pair_on_the_garage_scenario_enrolls_the_motion_sensor_and_says_so() {
    let dir = data_dir();
    let output = run(
        &[
            "--sim",
            GARAGE,
            "--pair",
            "8",
            "--speed",
            "20",
            "--data",
            dir.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let out = lines(&output);
    assert!(
        out.contains(&"reporting: 0x00124B0012345679 battery, enrolled (motion)".to_string()),
        "{out:#?}"
    );
    // The sensor's motion reaches the host once it is enrolled.
    assert!(out.contains(&"0x00124B0012345679 alarm true".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The realistic home of the firmware's QEMU image (spec 016): the same files, the same scenario.
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../firmware/fixtures");

#[test]
fn the_firmwares_scenario_with_its_home_ends_with_every_device_reported() {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "devices.json",
        "zones.json",
        "equipments.json",
        "recipes.json",
        "sim-realistic.json",
    ] {
        std::fs::copy(Path::new(FIXTURES).join(name), dir.join(name)).unwrap();
    }
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let scenario = format!("{FIXTURES}/realistic.json");
    let mut child = Reaped(
        host()
            .args([
                "--sim",
                &scenario,
                "--serve",
                &port.to_string(),
                "--verbose",
                "--speed",
                "10",
                "--recipe-script",
                "../../recipes/scripts/motion-light.js",
                "--data",
                dir.to_str().unwrap(),
            ])
            .stdout(Stdio::piped())
            .spawn()
            .expect("the host program starts"),
    );
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let (sender, receiver) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in stdout.lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    // Speed 10, not 100: each sensor reports its measure once, and past 16 callbacks waiting the
    // radio drops the oldest. At 100, a busy machine that holds the program for 0.8 s plays 80 s of
    // the scenario at once and loses devices for good; at 10 it is seven seconds in all and a
    // freeze of 2.5 s loses none.
    // Every device (0x00124B00123456<NN>, NN
    // from 00 to 31 hexadecimal) must show a measure, and a light order must have been sent: the
    // motion sensors' alarms make `motion-light` switch the lights on, and the scenario reports
    // each light `on` once, so a light that shows `on` twice was switched by an order (the
    // simulated light answers an order with its state).
    let mut waiting: Vec<String> = (0..50)
        .map(|i| format!("0x00124B00123456{i:02X} "))
        .collect();
    let mut shown = Vec::new();
    let mut ordered = false;
    while !waiting.is_empty() || !ordered {
        match receiver.recv_timeout(Duration::from_secs(60)) {
            Ok(line) => {
                waiting.retain(|eui| !line.starts_with(eui.as_str()));
                if line.ends_with(" on_off_state on") {
                    let on = shown.iter().filter(|l| **l == line).count();
                    ordered |= on >= 1;
                }
                shown.push(line);
            }
            Err(_) => {
                let _ = child.kill();
                panic!(
                    "silent, still waiting for {waiting:?} (a light order seen: {ordered}); shown: {shown:?}"
                );
            }
        }
    }
    let signal = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(signal.success());
    assert_eq!(child.wait().unwrap().code(), Some(130));
    let _ = std::fs::remove_dir_all(&dir);
}

const BUTTON: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scenarios/button.json");

#[test]
fn pair_on_the_button_scenario_shows_its_actions_in_order_the_same_one_twice() {
    let dir = data_dir();
    let dir_text = dir.to_str().unwrap();
    let output = run(
        &[
            "--sim", BUTTON, "--pair", "8", "--speed", "20", "--data", dir_text,
        ],
        None,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let out = lines(&output);
    let eui = "0x00124B0012345681";
    assert!(
        out.contains(&format!("reporting: {eui} battery, action")),
        "{out:?}"
    );
    let actions: Vec<&str> = out
        .iter()
        .filter_map(|l| l.strip_prefix(&format!("{eui} action ")))
        .collect();
    assert_eq!(
        actions,
        vec!["toggle", "toggle", "on", "brightness_move_up", "off"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Two-output relays (spec 093) ----

const RELAY_DUO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scenarios/relay-duo.json"
);

#[test]
fn pair_on_the_relay_duo_scenario_lists_both_outputs_and_keeps_the_first_endpoint() {
    let dir = data_dir();
    let output = run(
        &[
            "--sim",
            RELAY_DUO,
            "--pair",
            "8",
            "--speed",
            "20",
            "--data",
            dir.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let out = lines(&output);
    assert!(
        out.contains(&"device: 0x00124B00D0102040 SONOFF MINI-ZB2GS".to_string()),
        "{out:#?}"
    );
    assert!(
        out.contains(&"reporting: 0x00124B00D0102040 on/off l1, on/off l2".to_string()),
        "{out:#?}"
    );
    // The scenario's reports: output 1 on, output 2 off.
    assert!(out.contains(&"0x00124B00D0102040 on_off_state on".to_string()));
    assert!(out.contains(&"0x00124B00D0102040 on_off_state off".to_string()));
    // The stored device: `state_l1` true, `state_l2` false, no `state`, and the route still on
    // endpoint 1 although the second output reported from endpoint 2.
    let stored: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("devices.json")).unwrap()).unwrap();
    let device = &stored[0];
    let keys: Vec<&str> = device["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, vec!["state_l1", "state_l2"]);
    assert_eq!(device["endpoint"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pair_on_the_garage_scenario_gives_the_relay_its_single_output_line_as_before() {
    let dir = data_dir();
    let output = run(
        &[
            "--sim",
            GARAGE,
            "--pair",
            "8",
            "--speed",
            "20",
            "--data",
            dir.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let out = lines(&output);
    let reporting: Vec<&String> = out.iter().filter(|l| l.starts_with("reporting:")).collect();
    assert_eq!(reporting.len(), 3, "{out:#?}");
    assert!(
        out.iter()
            .any(|l| l.starts_with("reporting: 0x") && l.ends_with(" on_off_state")),
        "{out:#?}"
    );
    assert!(!out.iter().any(|l| l.contains("on/off l")), "{out:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

const BRANDS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scenarios/brands.json");

/// The data keys and the values stored of the device with this model, and its order keys.
fn stored(
    devices: &[serde_json::Value],
    values: &serde_json::Value,
    model: &str,
) -> (
    Vec<String>,
    std::collections::BTreeMap<String, serde_json::Value>,
    Vec<String>,
) {
    let device = devices
        .iter()
        .find(|d| d["model"] == model)
        .unwrap_or_else(|| panic!("no device of model {model:?}"));
    let keys = device["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap().to_string())
        .collect();
    let orders = device["orders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap().to_string())
        .collect();
    let readings = values["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == device["id"])
        .map(|d| {
            d["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| (r[0].as_str().unwrap().to_string(), r[1].clone()))
                .collect()
        })
        .unwrap_or_default();
    (keys, readings, orders)
}

#[test]
fn pair_on_the_brands_scenario_gives_the_eighteen_devices_their_data_orders_and_values() {
    use serde_json::json;
    let dir = data_dir();
    let dir_text = dir.to_str().unwrap();
    // Speed 20: the eighteen sleepy devices join 150 ms apart (they listen 10 s of real time after
    // joining, so a burst of joins would starve the last ones on a busy machine) and the whole
    // scenario (4 minutes) plays in 12 s of the 16 s window.
    let output = run(
        &[
            "--sim", BRANDS, "--pair", "16", "--speed", "20", "--data", dir_text,
        ],
        None,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let shown = lines(&output);
    // The Aqara devices are set up with nothing, the leak sensor's zone enrolled.
    let none = "none (the device reports by itself)";
    assert_eq!(
        shown.iter().filter(|l| l.contains(none)).count(),
        5,
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|l| l.ends_with("none (the device reports by itself), enrolled (water leak)"))
    );
    // The Legrand models are cleaned.
    for model in [
        "Connected outlet",
        "Dimmer switch w/o neutral",
        "Shutter switch with neutral",
    ] {
        assert!(
            shown
                .iter()
                .any(|l| l.starts_with("device: ") && l.ends_with(&format!("Legrand {model}"))),
            "{model}: {shown:?}"
        );
    }
    let devices: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(dir.join("devices.json")).unwrap()).unwrap();
    let values: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("device-values.json")).unwrap())
            .unwrap();
    assert_eq!(devices.len(), 18);
    let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    // (model, data keys, order keys)
    let expected: [(&str, &[&str], &[&str]); 18] = [
        ("WB01", &["battery", "voltage", "action"], &[]),
        (
            "TH01",
            &["temperature", "humidity", "battery", "voltage"],
            &[],
        ),
        ("MS01", &["occupancy", "battery", "voltage"], &[]),
        ("DS01", &["contact", "battery", "voltage"], &[]),
        ("ZBMINIL2", &["state"], &["state"]),
        ("S26R2ZB", &["state"], &["state"]),
        (
            "lumi.weather",
            &["temperature", "humidity", "pressure", "battery", "voltage"],
            &[],
        ),
        (
            "lumi.sensor_magnet.aq2",
            &["contact", "battery", "voltage"],
            &[],
        ),
        (
            "lumi.sensor_motion.aq2",
            &["illuminance", "occupancy", "battery", "voltage"],
            &[],
        ),
        (
            "lumi.sensor_wleak.aq1",
            &["water_leak", "battery", "voltage"],
            &[],
        ),
        (
            "lumi.sensor_switch.aq2",
            &["battery", "voltage", "action"],
            &[],
        ),
        (
            "SMARTPLUG/1",
            &["state", "power", "energy", "energy_total", "current"],
            &["state"],
        ),
        ("NHPB/SWITCH/1", &["state"], &["state"]),
        (
            "NHPB/UNIDIM/1",
            &["state", "brightness"],
            &["state", "brightness"],
        ),
        (
            "iTRV",
            &["battery", "voltage", "local_temperature", "setpoint"],
            &["setpoint"],
        ),
        (
            "Connected outlet",
            &["state", "power", "energy", "energy_total", "current"],
            &["state"],
        ),
        (
            "Dimmer switch w/o neutral",
            &["state", "brightness"],
            &["state", "brightness"],
        ),
        (
            "Shutter switch with neutral",
            &["position"],
            &["state", "position"],
        ),
    ];
    for (model, keys, orders) in expected {
        let (got_keys, _, got_orders) = stored(&devices, &values, model);
        assert_eq!(got_keys, strings(keys), "{model}");
        assert_eq!(got_orders, strings(orders), "{model}");
    }
    // Values after the scenario.
    let reading = |model: &str, key: &str| stored(&devices, &values, model).1[key].clone();
    assert_eq!(reading("lumi.weather", "temperature"), json!(21.7));
    assert_eq!(reading("lumi.weather", "pressure"), json!(1011));
    assert_eq!(reading("lumi.weather", "battery"), json!(67));
    assert_eq!(reading("lumi.weather", "voltage"), json!(2950));
    assert_eq!(reading("lumi.sensor_magnet.aq2", "contact"), json!(false));
    assert_eq!(reading("lumi.sensor_motion.aq2", "illuminance"), json!(150));
    assert_eq!(reading("lumi.sensor_motion.aq2", "occupancy"), json!(true));
    assert_eq!(reading("lumi.sensor_motion.aq2", "battery"), json!(100));
    assert_eq!(reading("lumi.sensor_wleak.aq1", "water_leak"), json!(false));
    assert_eq!(reading("lumi.sensor_switch.aq2", "action"), json!("double"));
    assert_eq!(reading("WB01", "action"), json!("long"));
    assert_eq!(reading("iTRV", "battery"), json!(57));
    assert_eq!(
        reading("Shutter switch with neutral", "position"),
        json!(60)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
