//! Spec 090: the shipped plug scenarios through the core's radio and registry: the counter's
//! deltas, the credit of a restart, and the figures the API shows.

mod support;

use serde_json::json;
use solite_core::devices::{Devices, parse_list};
use solite_core::radio::PairingEvent;
use support::{random, sim};

const PLUG: &str = include_str!("../../../scenarios/plug.json");
const PLUG_RESTART: &str = include_str!("../../../scenarios/plug-restart.json");

/// Plays a scenario to its end and applies what the radio told to `devices`; the plug's `energy`
/// after each counter report, as numbers.
fn play(devices: &mut Devices, scenario: &str, seconds: u8) -> Vec<f64> {
    let mut s = sim(scenario, None, 1);
    s.start().unwrap();
    let events = s.pair(seconds);
    let mut rng = random();
    let mut wh = Vec::new();
    let mut now = 1_795_252_323_120u64;
    for event in &events {
        now += 1_000;
        devices.apply(event, now, &mut rng).unwrap();
        if let PairingEvent::Measures(measures) = event
            && measures.measures.iter().any(|m| m.kind == "energy_total")
        {
            let energy = devices.list()[0]
                .data
                .iter()
                .find(|d| d.key == "energy")
                .and_then(|d| d.value.as_f64());
            wh.push(energy.expect("an energy value"));
        }
    }
    wh
}

fn value(devices: &Devices, key: &str) -> serde_json::Value {
    devices.list()[0]
        .data
        .iter()
        .find(|d| d.key == key)
        .unwrap_or_else(|| panic!("no data {key}"))
        .value
        .clone()
}

#[test]
fn the_plug_scenario_gives_the_counters_deltas_then_the_restart_credits_the_gap_once() {
    let mut devices = Devices::new();
    // 12.34, 12.36, 12.37 kWh: the baseline, then 20 and 10 Wh.
    assert_eq!(play(&mut devices, PLUG, 150), [0.0, 20.0, 10.0]);
    assert_eq!(value(&devices, "energy_total"), json!(12.37));
    assert_eq!(value(&devices, "voltage"), json!(230.4));
    assert_eq!(value(&devices, "power_factor"), json!(0.98));
    // Stop and start again on the same data (written, read): the second file's first counter
    // report is 12.50 kWh, 130 Wh above the saved 12.37, credited once.
    let mut devices = Devices::from_list(parse_list(&devices.to_json().unwrap()).unwrap());
    assert_eq!(value(&devices, "energy_total"), json!(12.37));
    assert_eq!(play(&mut devices, PLUG_RESTART, 150), [130.0, 10.0]);
    assert_eq!(value(&devices, "energy_total"), json!(12.51));
}
