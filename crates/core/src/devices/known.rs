//! The table of known models (spec 097): the few models whose brand-specific part the generic
//! recognition of the standard clusters does not cover, each checked against its Zigbee2MQTT
//! definition (`zigbee-herdsman-converters` 26.135.0). A device that is not in the table is
//! recognised by its clusters only, as before. Constant data in flash; no I/O.

use crate::radio::measures::{MAX_MEASURES_PER_FRAME, Measure, REMOTE_ACTION, Value};
use crate::radio::zcl::Action;

/// How the reporting of a known model is set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownSetup {
    /// From the clusters the device lists, as for any device.
    Generic,
    /// No binding and no Configure Reporting: the device reports by itself (an IAS zone is still
    /// enrolled).
    None,
    /// As `Generic`, but the Configure Reporting of `cluster` carries the manufacturer `code`.
    Code { cluster: u16, code: u16 },
}

/// How the frames of a known model are read, beyond the generic reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// The generic reading only.
    Plain,
    /// eWeLink's button: Toggle `single`, On `double`, Off `long` (Sonoff SNZB-01).
    EwelinkButton,
    /// Aqara's door sensor: its contact is an On/Off attribute (0 closed).
    LumiContact,
    /// Aqara's motion sensor: motion never reported false, illuminance in lux, 90 s timeout.
    LumiMotion,
    /// Aqara's wireless mini switch (WXKG11LM): On/Off, click count, Multistate Input.
    LumiButton,
}

/// One known model.
#[derive(Debug, Clone, Copy)]
pub struct Known {
    /// The model ids the device sends, cleaned (no NUL, no surrounding space).
    pub ids: &'static [&'static str],
    /// Zigbee2MQTT's model name.
    pub z2m: &'static str,
    /// The clusters (and `REMOTE_ACTION` for the remote's `action`) whose data and orders the
    /// device gets when identified, as if their reporting had been set up.
    pub given: &'static [u16],
    /// The IAS zone type whose data the device gets when identified.
    pub zone: Option<u16>,
    pub setup: KnownSetup,
    /// The endpoint that is the device's main endpoint when it lists it.
    pub endpoint: Option<u8>,
    /// The battery range in mV: the percentage is computed from the voltage.
    pub battery_mv: Option<(u16, u16)>,
    pub reading: Reading,
}

/// Aqara's battery range (Zigbee2MQTT's `lumi` `battery.voltageToPercentage`).
const AQARA_MV: Option<(u16, u16)> = Some((2850, 3000));
const BATTERY: u16 = 0x0001;
const WINDOW_COVERING: u16 = 0x0102;

/// The table: 9 models, 12 model ids; about 1 KB in flash.
pub const KNOWN: [Known; 9] = [
    Known {
        ids: &["WB01", "WB-01", "SNZB-01"],
        z2m: "SNZB-01",
        given: &[],
        zone: None,
        setup: KnownSetup::Generic,
        endpoint: None,
        battery_mv: None,
        reading: Reading::EwelinkButton,
    },
    Known {
        ids: &["lumi.weather"],
        z2m: "WSDCGQ11LM",
        given: &[0x0402, 0x0405, 0x0403, BATTERY],
        zone: None,
        setup: KnownSetup::None,
        endpoint: None,
        battery_mv: AQARA_MV,
        reading: Reading::Plain,
    },
    Known {
        ids: &["lumi.sensor_magnet.aq2"],
        z2m: "MCCGQ11LM",
        given: &[BATTERY],
        zone: Some(0x0015),
        setup: KnownSetup::None,
        endpoint: None,
        battery_mv: AQARA_MV,
        reading: Reading::LumiContact,
    },
    Known {
        ids: &["lumi.sensor_motion.aq2"],
        z2m: "RTCGQ11LM",
        given: &[0x0406, 0x0400, BATTERY],
        zone: None,
        setup: KnownSetup::None,
        endpoint: None,
        battery_mv: AQARA_MV,
        reading: Reading::LumiMotion,
    },
    Known {
        ids: &["lumi.sensor_wleak.aq1"],
        z2m: "SJCGQ11LM",
        given: &[BATTERY],
        zone: Some(0x002A),
        setup: KnownSetup::None,
        endpoint: None,
        battery_mv: AQARA_MV,
        reading: Reading::Plain,
    },
    Known {
        ids: &["lumi.sensor_switch.aq2", "lumi.remote.b1acn01"],
        z2m: "WXKG11LM",
        given: &[REMOTE_ACTION, BATTERY],
        zone: None,
        setup: KnownSetup::None,
        endpoint: None,
        battery_mv: AQARA_MV,
        reading: Reading::LumiButton,
    },
    Known {
        ids: &["NHPB/UNIDIM/1"],
        z2m: "WDE002960",
        given: &[],
        zone: None,
        setup: KnownSetup::Generic,
        endpoint: Some(3),
        battery_mv: None,
        reading: Reading::Plain,
    },
    Known {
        ids: &["iTRV"],
        z2m: "WV704R0A0902",
        given: &[BATTERY],
        zone: None,
        setup: KnownSetup::Generic,
        endpoint: None,
        battery_mv: Some((2500, 3200)),
        reading: Reading::Plain,
    },
    Known {
        ids: &["Shutter switch with neutral"],
        z2m: "067776",
        given: &[WINDOW_COVERING],
        zone: None,
        setup: KnownSetup::Code {
            cluster: WINDOW_COVERING,
            code: 0x1021,
        },
        endpoint: None,
        battery_mv: None,
        reading: Reading::Plain,
    },
];

/// The motion sensor's return to "no motion": Zigbee2MQTT's default `occupancy_timeout`.
pub const MOTION_TIMEOUT_MS: u64 = 90_000;

/// The index in `KNOWN` of the model with this id (exact match, case included), if any.
pub fn find(model: &str) -> Option<u8> {
    KNOWN
        .iter()
        .position(|k| k.ids.contains(&model))
        .map(|i| i as u8)
}

/// The entry at `index` (an index `find` gave).
pub fn entry(index: u8) -> Option<&'static Known> {
    KNOWN.get(usize::from(index))
}

/// Zigbee2MQTT's `toPercentage`: the voltage clamped to the range, as a rounded percentage.
pub fn battery_percent(millivolts: f64, range: (u16, u16)) -> f64 {
    let (min, max) = (f64::from(range.0), f64::from(range.1));
    ((millivolts.clamp(min, max) - min) / (max - min) * 100.0).round()
}

fn measure(kind: &'static str, value: Value, unit: &'static str) -> Measure {
    Measure {
        kind,
        value,
        unit,
        device_value: None,
    }
}

fn action(name: &'static str) -> Measure {
    measure("action", Value::Action(Action::Named(name)), "")
}

/// The model's reading of the measures of one frame (R3, R5 to R7): at most
/// `MAX_MEASURES_PER_FRAME` plus one. `has_contact`: the device has a `contact` data (a door
/// sensor paired before this version has not, and keeps its `state`). Pure.
pub fn read(known: &Known, measures: &[Measure], has_contact: bool) -> Vec<Measure> {
    let mut out: Vec<Measure> = Vec::with_capacity(measures.len() + 1);
    let mut motion_added = false;
    for m in measures {
        match (known.reading, m.kind, m.value) {
            (_, "battery", _) if known.battery_mv.is_some() => {}
            (Reading::EwelinkButton, "action", Value::Action(a)) => out.push(match a {
                Action::Toggle => action("single"),
                Action::On => action("double"),
                Action::Off => action("long"),
                _ => *m,
            }),
            (Reading::LumiContact, "on_off_state", Value::Bool(on)) if has_contact => {
                out.push(measure("alarm", Value::Bool(on), ""));
            }
            (Reading::LumiMotion, "motion", Value::Bool(false)) => {}
            (Reading::LumiMotion, "luminosity", _) => {}
            (Reading::LumiMotion, "luminosity_raw", value) => {
                out.push(measure("luminosity", value, "lx"));
                if !motion_added {
                    out.push(measure("motion", Value::Bool(true), ""));
                    motion_added = true;
                }
            }
            (Reading::LumiMotion, "motion", Value::Bool(true)) => {
                if !motion_added {
                    out.push(*m);
                    motion_added = true;
                }
            }
            (Reading::LumiButton, "on_off_state", Value::Bool(on)) => {
                if on {
                    out.push(action("single"));
                }
            }
            (Reading::LumiButton, "clicks", Value::Number(n)) => {
                if let Some(name) = [
                    (1.0, "single"),
                    (2.0, "double"),
                    (3.0, "triple"),
                    (4.0, "quadruple"),
                ]
                .iter()
                .find(|(c, _)| *c == n)
                .map(|(_, name)| *name)
                {
                    out.push(action(name));
                }
            }
            (Reading::LumiButton, "multistate", Value::Number(n)) => {
                if let Some(name) = [
                    (0.0, "hold"),
                    (1.0, "single"),
                    (2.0, "double"),
                    (3.0, "triple"),
                    (255.0, "release"),
                ]
                .iter()
                .find(|(c, _)| *c == n)
                .map(|(_, name)| *name)
                {
                    out.push(action(name));
                }
            }
            _ => out.push(*m),
        }
        // A voltage in mV on the device's own scale gives the battery percentage.
        if let (Some(range), "voltage", Some(mv)) = (known.battery_mv, m.kind, m.device_value)
            && mv > 0.0
        {
            out.push(measure(
                "battery",
                Value::Number(battery_percent(mv, range)),
                "%",
            ));
        }
    }
    out.truncate(MAX_MEASURES_PER_FRAME + 1);
    out
}
