//! Reading what a device measures, generically, from the standard Zigbee clusters: no device
//! definition (the model's own reading is the device registry's, `devices/known.rs`, and Lumi's
//! structure is `lumi.rs`). The measures take the names of Sowel's `DataCategory`
//! (`src/shared/types.ts` of the Sowel repository). Bytes in, measures out; no I/O.

use std::fmt;

use super::zcl::{
    ATTRIBUTE_COLOR_TEMPERATURE, ATTRIBUTE_CURRENT_HUE, ATTRIBUTE_CURRENT_SATURATION,
    ATTRIBUTE_CURRENT_X, ATTRIBUTE_CURRENT_Y, ATTRIBUTE_ZONE_STATUS, Action, AttributeRecord,
    CLUSTER_COLOR_CONTROL, CLUSTER_IAS_ZONE, CLUSTER_SCENES, CLUSTER_WINDOW_COVERING,
    ReportingRecord,
};

/// The number the setup reports (in the clusters set up) when a remote's output clusters are
/// bound: not a cluster of the Zigbee specification, the catalog's key to the remote's `action`.
pub const REMOTE_ACTION: u16 = 0xFFFF;

/// The output clusters of a remote that are bound (spec 049).
const REMOTE_OUTPUTS: [u16; 3] = [CLUSTER_ON_OFF, CLUSTER_LEVEL, CLUSTER_SCENES];

/// A frame gives at most this many measures: the rest is dropped.
pub const MAX_MEASURES_PER_FRAME: usize = 16;

const TYPE_BOOLEAN: u8 = 0x10;
const TYPE_BITMAP8: u8 = 0x18;
const TYPE_BITMAP16: u8 = 0x19;
const TYPE_UINT8: u8 = 0x20;
const TYPE_UINT16: u8 = 0x21;
const TYPE_INT8: u8 = 0x28;
const TYPE_INT16: u8 = 0x29;
const TYPE_UINT48: u8 = 0x25;
const TYPE_INT24: u8 = 0x2A; // ZCL: int8 0x28, int16 0x29, int24 0x2A, int32 0x2B

const CLUSTER_POWER: u16 = 0x0001;
const CLUSTER_ON_OFF: u16 = 0x0006;
const CLUSTER_LEVEL: u16 = 0x0008;
/// Window Covering attribute CurrentPositionLiftPercentage (uint8, 100 is closed).
const ATTR_LIFT_PERCENTAGE: u16 = 0x0008;
/// Thermostat attributes: LocalTemperature and OccupiedHeatingSetpoint (int16, 0.01 °C).
const ATTR_LOCAL_TEMPERATURE: u16 = 0x0000;
const ATTR_HEATING_SETPOINT: u16 = 0x0012;
const CLUSTER_COLOR: u16 = CLUSTER_COLOR_CONTROL;
const CLUSTER_THERMOSTAT: u16 = 0x0201;
const CLUSTER_ILLUMINANCE: u16 = 0x0400;
const CLUSTER_PRESSURE: u16 = 0x0403;
const CLUSTER_TEMPERATURE: u16 = 0x0402;
const CLUSTER_HUMIDITY: u16 = 0x0405;
const CLUSTER_OCCUPANCY: u16 = 0x0406;
/// Multistate Input: the PresentValue of an Aqara wireless switch (spec 097).
const CLUSTER_MULTISTATE: u16 = 0x0012;
/// On/Off attribute 0x8000 of an Aqara wireless switch: the click count (spec 097).
const ATTR_CLICKS: u16 = 0x8000;
const ATTR_PRESENT_VALUE: u16 = 0x0055;
/// Metering (energy, demand).
pub const CLUSTER_METERING: u16 = 0x0702;
/// Electrical Measurement (active power, current, mains voltage, power factor).
pub const CLUSTER_ELECTRICAL: u16 = 0x0B04;

const ATTR_RMS_VOLTAGE: u16 = 0x0505;
const ATTR_RMS_CURRENT: u16 = 0x0508;
const ATTR_ACTIVE_POWER: u16 = 0x050B;
const ATTR_POWER_FACTOR: u16 = 0x0510;
const ATTR_AC_VOLTAGE_MULTIPLIER: u16 = 0x0600;
const ATTR_AC_VOLTAGE_DIVISOR: u16 = 0x0601;
const ATTR_AC_CURRENT_MULTIPLIER: u16 = 0x0602;
const ATTR_AC_CURRENT_DIVISOR: u16 = 0x0603;
const ATTR_AC_POWER_MULTIPLIER: u16 = 0x0604;
const ATTR_AC_POWER_DIVISOR: u16 = 0x0605;
const ATTR_SUMMATION_DELIVERED: u16 = 0x0000;
const ATTR_SUMMATION_MULTIPLIER: u16 = 0x0301;
const ATTR_SUMMATION_DIVISOR: u16 = 0x0302;
const ATTR_INSTANTANEOUS_DEMAND: u16 = 0x0400;

/// The mains voltage the radio accepts (V): above it, a reading is no measure.
const MAX_MAINS_VOLTS: f64 = 500.0;

/// The attributes to read to know the scale of a cluster (`None`: the cluster has none). At most
/// six, the size of one state read.
pub fn scale_attributes(cluster: u16) -> Option<&'static [u16]> {
    match cluster {
        CLUSTER_ELECTRICAL => Some(&[
            ATTR_AC_POWER_MULTIPLIER,
            ATTR_AC_POWER_DIVISOR,
            ATTR_AC_CURRENT_MULTIPLIER,
            ATTR_AC_CURRENT_DIVISOR,
            ATTR_AC_VOLTAGE_MULTIPLIER,
            ATTR_AC_VOLTAGE_DIVISOR,
        ]),
        CLUSTER_METERING => Some(&[ATTR_SUMMATION_MULTIPLIER, ATTR_SUMMATION_DIVISOR]),
        _ => None,
    }
}

/// A multiplier and a divisor, each at least 1 (a divisor of 0 or absent counts as 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    pub multiplier: u32,
    pub divisor: u32,
}

impl Ratio {
    const ONE: Ratio = Ratio {
        multiplier: 1,
        divisor: 1,
    };

    fn apply(self, raw: f64) -> f64 {
        raw * f64::from(self.multiplier) / f64::from(self.divisor)
    }
}

/// The scales of one device (spec 048): three ratios for Electrical Measurement, one for Metering.
/// A cluster's scale is `None` until it is read: its values are not published before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scale {
    /// (power, current, voltage).
    pub electrical: Option<(Ratio, Ratio, Ratio)>,
    pub metering: Option<Ratio>,
}

/// The unsigned value of a 1 to 4 byte attribute (the types of the scale attributes).
fn unsigned(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 4 {
        return None;
    }
    Some(
        bytes
            .iter()
            .rev()
            .fold(0u32, |a, b| (a << 8) | u32::from(*b)),
    )
}

impl Scale {
    /// Takes the scale attributes of `records` of a cluster. `answered`: the records are a Read
    /// Attributes Response, so the scale is known even when it carries none of them (absent
    /// attributes count as 1); a report only updates a scale already known.
    pub fn absorb(&mut self, cluster: u16, records: &[AttributeRecord], answered: bool) {
        let get = |attribute: u16| {
            records
                .iter()
                .find(|r| r.attribute == attribute)
                .and_then(|r| unsigned(&r.value))
        };
        let ratio = |old: Ratio, multiplier: u16, divisor: u16| Ratio {
            multiplier: get(multiplier).filter(|m| *m > 0).unwrap_or(old.multiplier),
            divisor: get(divisor).filter(|d| *d > 0).unwrap_or(old.divisor),
        };
        match cluster {
            CLUSTER_ELECTRICAL if answered || self.electrical.is_some() => {
                let (power, current, voltage) =
                    self.electrical
                        .unwrap_or((Ratio::ONE, Ratio::ONE, Ratio::ONE));
                self.electrical = Some((
                    ratio(power, ATTR_AC_POWER_MULTIPLIER, ATTR_AC_POWER_DIVISOR),
                    ratio(current, ATTR_AC_CURRENT_MULTIPLIER, ATTR_AC_CURRENT_DIVISOR),
                    ratio(voltage, ATTR_AC_VOLTAGE_MULTIPLIER, ATTR_AC_VOLTAGE_DIVISOR),
                ));
            }
            CLUSTER_METERING if answered || self.metering.is_some() => {
                self.metering = Some(ratio(
                    self.metering.unwrap_or(Ratio::ONE),
                    ATTR_SUMMATION_MULTIPLIER,
                    ATTR_SUMMATION_DIVISOR,
                ));
            }
            _ => {}
        }
    }
}

/// What a measure is worth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Number(f64),
    Bool(bool),
    /// A remote's command (`action`).
    Action(Action),
}

/// One measure of a device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    /// A name of Sowel's `DataCategory` (`temperature`, `humidity`, `battery`...), or `alarm`,
    /// `tamper` and `battery_low` for an IAS zone.
    pub kind: &'static str,
    pub value: Value,
    /// `°C`, `%`, `hPa`, `lx`, `V`; empty when the value has none.
    pub unit: &'static str,
    /// The value on the device's own scale when it is not the one shown: brightness 0..254,
    /// voltage in mV (the scales of the device data, spec 008). `None`: the same as `value`.
    pub device_value: Option<f64>,
}

impl fmt::Display for Measure {
    /// `temperature 19.52 °C`, `on_off_state on`, `motion true`: trailing zeros are dropped.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ", self.kind)?;
        match self.value {
            Value::Number(number) => write!(f, "{number}")?,
            Value::Bool(on) if self.kind == "on_off_state" => {
                write!(f, "{}", if on { "on" } else { "off" })?;
            }
            Value::Bool(on) => write!(f, "{on}")?,
            Value::Action(action) => write!(f, "{}", action.name())?,
        }
        if !self.unit.is_empty() {
            write!(f, " {}", self.unit)?;
        }
        Ok(())
    }
}

fn number(kind: &'static str, value: f64, unit: &'static str) -> Option<Measure> {
    Some(Measure {
        kind,
        value: Value::Number(value),
        unit,
        device_value: None,
    })
}

fn flag(kind: &'static str, value: bool) -> Option<Measure> {
    Some(Measure {
        kind,
        value: Value::Bool(value),
        unit: "",
        device_value: None,
    })
}

/// CurrentX or CurrentY: raw / 65535 on four decimals; above 0xFEFF is invalid (ZCL).
fn colour_xy(kind: &'static str, raw: u16) -> Option<Measure> {
    if raw > 0xFEFF {
        return None;
    }
    number(
        kind,
        (f64::from(raw) / 65535.0 * 10_000.0).round() / 10_000.0,
        "",
    )
}

/// Reads one attribute as a measure, or `None` when the cluster or attribute is not one of the
/// table, the type is not the table's, the bytes are not the right size, or the value is invalid
/// or implausible (an automation never acts on it).
pub fn decode(cluster: u16, attribute: u16, data_type: u8, bytes: &[u8]) -> Option<Measure> {
    let u16_value = || Some(u16::from_le_bytes([*bytes.first()?, *bytes.get(1)?]));
    let i16_value = || u16_value().map(|v| v as i16);
    let u8_value = || bytes.first().copied();
    match (cluster, attribute, data_type) {
        (CLUSTER_TEMPERATURE, 0x0000, TYPE_INT16) => {
            let raw = i16_value()?;
            if raw == i16::MIN {
                return None;
            }
            let degrees = f64::from(raw) / 100.0;
            (-50.0..=150.0)
                .contains(&degrees)
                .then(|| number("temperature", degrees, "°C"))?
        }
        (CLUSTER_HUMIDITY, 0x0000, TYPE_UINT16) => {
            let raw = u16_value()?;
            if raw == u16::MAX {
                return None;
            }
            let percent = f64::from(raw) / 100.0;
            (0.0..=100.0)
                .contains(&percent)
                .then(|| number("humidity", percent, "%"))?
        }
        // kPa times 10 is hPa.
        (CLUSTER_PRESSURE, 0x0000, TYPE_INT16) => {
            let raw = i16_value()?;
            (raw != i16::MIN).then(|| number("pressure", f64::from(raw), "hPa"))?
        }
        (CLUSTER_ILLUMINANCE, 0x0000, TYPE_UINT16) => {
            let raw = u16_value()?;
            if raw == u16::MAX {
                return None;
            }
            let lux = if raw == 0 {
                0.0
            } else {
                10f64.powf((f64::from(raw) - 1.0) / 10_000.0).round()
            };
            number("luminosity", lux, "lx")
        }
        (CLUSTER_OCCUPANCY, 0x0000, TYPE_BITMAP8) => flag("motion", u8_value()? & 1 != 0),
        (CLUSTER_ON_OFF, 0x0000, TYPE_BOOLEAN) => flag("on_off_state", u8_value()? != 0),
        // Hidden kinds (not in `MeasureEvent::lines`), read by the model's reading only (spec 097).
        (CLUSTER_ON_OFF, ATTR_CLICKS, TYPE_UINT8) => number("clicks", f64::from(u8_value()?), ""),
        (CLUSTER_MULTISTATE, ATTR_PRESENT_VALUE, TYPE_UINT16) => {
            number("multistate", f64::from(u16_value()?), "")
        }
        (CLUSTER_LEVEL, 0x0000, TYPE_UINT8) => {
            let percent = (f64::from(u8_value()?) / 254.0 * 100.0).round();
            let mut measure = number("light_brightness", percent.min(100.0), "%")?;
            measure.device_value = Some(f64::from(u8_value()?));
            Some(measure)
        }
        // The ZCL's 100 is closed; Sowel's `shutter_position` has 100 open. Above 100 (0xFF:
        // unknown) is no measure.
        (CLUSTER_WINDOW_COVERING, ATTR_LIFT_PERCENTAGE, TYPE_UINT8) => {
            let lift = u8_value()?;
            (lift <= 100).then(|| number("shutter_position", f64::from(100 - lift), "%"))?
        }
        // A thermostat's measured temperature and heating setpoint, to 0.1 °C; 0x8000 is invalid.
        (CLUSTER_THERMOSTAT, ATTR_LOCAL_TEMPERATURE | ATTR_HEATING_SETPOINT, TYPE_INT16) => {
            let raw = i16_value()?;
            if raw == i16::MIN {
                return None;
            }
            let degrees = (f64::from(raw) / 10.0).round() / 10.0;
            if !(-50.0..=150.0).contains(&degrees) {
                return None;
            }
            let kind = if attribute == ATTR_LOCAL_TEMPERATURE {
                "local_temperature"
            } else {
                "setpoint"
            };
            number(kind, degrees, "°C")
        }
        (CLUSTER_COLOR, ATTRIBUTE_COLOR_TEMPERATURE, TYPE_UINT16) => {
            let mireds = u16_value()?;
            (1..=1000)
                .contains(&mireds)
                .then(|| number("light_color_temp", f64::from(mireds), "mired"))?
        }
        (CLUSTER_COLOR, ATTRIBUTE_CURRENT_X, TYPE_UINT16) => colour_xy("color_x", u16_value()?),
        (CLUSTER_COLOR, ATTRIBUTE_CURRENT_Y, TYPE_UINT16) => colour_xy("color_y", u16_value()?),
        (CLUSTER_COLOR, ATTRIBUTE_CURRENT_HUE, TYPE_UINT8) => {
            let raw = u8_value()?;
            (raw != u8::MAX)
                .then(|| number("color_hue", (f64::from(raw) * 360.0 / 254.0).round(), "°"))?
        }
        (CLUSTER_COLOR, ATTRIBUTE_CURRENT_SATURATION, TYPE_UINT8) => {
            let raw = u8_value()?;
            (raw != u8::MAX).then(|| {
                number(
                    "color_saturation",
                    (f64::from(raw) * 100.0 / 254.0).round(),
                    "%",
                )
            })?
        }
        (CLUSTER_POWER, 0x0021, TYPE_UINT8) => {
            let raw = u8_value()?;
            (raw != u8::MAX).then(|| number("battery", (f64::from(raw) / 2.0).round(), "%"))?
        }
        (CLUSTER_POWER, 0x0020, TYPE_UINT8) => {
            let raw = u8_value()?;
            if raw == u8::MAX {
                return None;
            }
            let mut measure = number("voltage", f64::from(raw) / 10.0, "V")?;
            measure.device_value = Some(f64::from(raw) * 100.0);
            Some(measure)
        }
        _ => None,
    }
}

/// A measure of the electrical clusters, with the device's scale; `Err(())` when the scale of the
/// cluster is not known yet (the value is dropped, the next report carries it), `Ok(None)` for
/// anything else that is no measure.
fn decode_scaled(
    cluster: u16,
    record: &AttributeRecord,
    scale: &Scale,
) -> Result<Option<Measure>, ()> {
    let bytes = record.value.as_slice();
    let signed = |width: usize| -> Option<i64> {
        let raw = i64::from(unsigned(bytes.get(..width)?)?);
        let bits = width * 8;
        Some(if raw >> (bits - 1) != 0 {
            raw - (1 << bits)
        } else {
            raw
        })
    };
    Ok(match (cluster, record.attribute, record.data_type) {
        (CLUSTER_ELECTRICAL, ATTR_ACTIVE_POWER, TYPE_INT16) => {
            let (power, _, _) = scale.electrical.ok_or(())?;
            signed(2)
                .filter(|raw| *raw != i64::from(i16::MIN))
                .and_then(|raw| number("power", power.apply(raw as f64).round(), "W"))
        }
        (CLUSTER_ELECTRICAL, ATTR_RMS_CURRENT, TYPE_UINT16) => {
            let (_, current, _) = scale.electrical.ok_or(())?;
            bytes
                .get(..2)
                .and_then(unsigned)
                .filter(|raw| *raw != u32::from(u16::MAX))
                .and_then(|raw| number("current", round2(current.apply(f64::from(raw))), "A"))
        }
        // The mains voltage, to 0.1 V; 0xFFFF is invalid, above 500 V is implausible (spec 090).
        (CLUSTER_ELECTRICAL, ATTR_RMS_VOLTAGE, TYPE_UINT16) => {
            let (_, _, voltage) = scale.electrical.ok_or(())?;
            bytes
                .get(..2)
                .and_then(unsigned)
                .filter(|raw| *raw != u32::from(u16::MAX))
                .map(|raw| (voltage.apply(f64::from(raw)) * 10.0).round() / 10.0)
                .filter(|volts| (0.0..=MAX_MAINS_VOLTS).contains(volts))
                .and_then(|volts| number("mains_voltage", volts, "V"))
        }
        // The power factor, a percentage in an int8; 0x80 is invalid, beyond ±100 implausible.
        (CLUSTER_ELECTRICAL, ATTR_POWER_FACTOR, TYPE_INT8) => signed(1)
            .filter(|raw| (-100..=100).contains(raw))
            .and_then(|raw| number("power_factor", round2(raw as f64 / 100.0), "")),
        (CLUSTER_METERING, ATTR_SUMMATION_DELIVERED, TYPE_UINT48) => {
            let ratio = scale.metering.ok_or(())?;
            let raw = bytes
                .get(..6)
                .map(|b| b.iter().rev().fold(0u64, |a, x| (a << 8) | u64::from(*x)));
            // The counter, to 1 Wh: the registry makes the Wh delta from it (spec 090).
            raw.and_then(|raw| {
                number(
                    "energy_total",
                    (ratio.apply(raw as f64) * 1000.0).round() / 1000.0,
                    "kWh",
                )
            })
        }
        // kW times the ratio, shown in W; not read when the device has Electrical Measurement.
        (CLUSTER_METERING, ATTR_INSTANTANEOUS_DEMAND, TYPE_INT24) if scale.electrical.is_none() => {
            let ratio = scale.metering.ok_or(())?;
            signed(3)
                .and_then(|raw| number("power", (ratio.apply(raw as f64) * 1000.0).round(), "W"))
        }
        _ => None,
    })
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The measures of the electrical clusters (`0x0B04`, `0x0702`) of one frame, with the device's
/// scale, and whether a value was dropped because its scale is not known yet (the caller then
/// reads the scale). At most `MAX_MEASURES_PER_FRAME`.
pub fn from_records_scaled(
    cluster: u16,
    records: &[AttributeRecord],
    scale: &Scale,
) -> (Vec<Measure>, bool) {
    let mut missing = false;
    let measures = records
        .iter()
        .filter_map(|r| match decode_scaled(cluster, r, scale) {
            Ok(measure) => measure,
            Err(()) => {
                missing = true;
                None
            }
        })
        .take(MAX_MEASURES_PER_FRAME)
        .collect();
    (measures, missing)
}

/// The measures of the records of one frame, for the cluster it came on: at most
/// `MAX_MEASURES_PER_FRAME`. The zone status attribute of the IAS Zone cluster, which some
/// devices report instead of sending notifications, reads as a notification does.
///
/// An Illuminance report also gives a hidden `luminosity_raw`, its MeasuredValue as is, after the
/// `luminosity` the ZCL's logarithm gives: the model's reading takes it for an Aqara motion sensor
/// (spec 097).
pub fn from_records(cluster: u16, records: &[AttributeRecord]) -> Vec<Measure> {
    records
        .iter()
        .flat_map(|r| {
            let raw = (cluster == CLUSTER_ILLUMINANCE
                && r.attribute == 0x0000
                && r.data_type == TYPE_UINT16)
                .then(|| match r.value.as_slice() {
                    [low, high] => {
                        let raw = u16::from_le_bytes([*low, *high]);
                        (raw != u16::MAX).then(|| number("luminosity_raw", f64::from(raw), "lx"))
                    }
                    _ => None,
                })
                .flatten()
                .flatten();
            let zone_status = cluster == CLUSTER_IAS_ZONE
                && r.attribute == ATTRIBUTE_ZONE_STATUS
                && r.data_type == TYPE_BITMAP16;
            let mut measures: Vec<Measure> = match r.value.as_slice() {
                [low, high] if zone_status => from_zone_status(u16::from_le_bytes([*low, *high])),
                _ => decode(cluster, r.attribute, r.data_type, &r.value)
                    .into_iter()
                    .collect(),
            };
            measures.extend(raw);
            measures
        })
        .take(MAX_MEASURES_PER_FRAME)
        .collect()
}

/// The measure of a remote's command received on its output cluster, if it is one of the table
/// (spec 049).
pub fn from_remote_command(action: Action) -> Measure {
    Measure {
        kind: "action",
        value: Value::Action(action),
        unit: "",
        device_value: None,
    }
}

/// The output clusters of a remote to bind: those of the table among `outputs`, when the device
/// is a remote (it has none of the On/Off cluster among its inputs: a light that also sends is
/// not one). Empty for anything else.
pub fn remote_clusters_to_bind(inputs: &[u16], outputs: &[u16]) -> Vec<u16> {
    if inputs.contains(&CLUSTER_ON_OFF) {
        return Vec::new();
    }
    REMOTE_OUTPUTS
        .iter()
        .copied()
        .filter(|c| outputs.contains(c))
        .collect()
}

/// The measures of an IAS zone status: `alarm` (bit 0), `tamper` (bit 2) and `battery_low`
/// (bit 3).
pub fn from_zone_status(status: u16) -> Vec<Measure> {
    [
        ("alarm", status & 0x0001 != 0),
        ("tamper", status & 0x0004 != 0),
        ("battery_low", status & 0x0008 != 0),
    ]
    .into_iter()
    .filter_map(|(kind, on)| flag(kind, on))
    .collect()
}

/// A cluster the coordinator sets up reporting for, with the attributes to report.
#[derive(Debug)]
pub struct ReportingCluster {
    pub cluster: u16,
    /// What the cluster measures, shown in the `reporting:` line.
    pub name: &'static str,
    pub attributes: &'static [ReportingRecord],
}

const fn record(
    attribute: u16,
    data_type: u8,
    min_interval: u16,
    max_interval: u16,
    change: Option<u16>,
) -> ReportingRecord {
    ReportingRecord {
        attribute,
        data_type,
        min_interval,
        max_interval,
        change,
    }
}

/// The clusters set up on pairing, in the order they are set up: a sleepy device is awake for a
/// few seconds only, so the measures that matter most come first. Thirteen entries: the bound of
/// the setup's work per device.
pub const REPORTING: [ReportingCluster; 13] = [
    ReportingCluster {
        cluster: CLUSTER_TEMPERATURE,
        name: "temperature",
        attributes: &[record(0x0000, TYPE_INT16, 30, 3600, Some(20))],
    },
    ReportingCluster {
        cluster: CLUSTER_HUMIDITY,
        name: "humidity",
        attributes: &[record(0x0000, TYPE_UINT16, 30, 3600, Some(100))],
    },
    ReportingCluster {
        cluster: CLUSTER_PRESSURE,
        name: "pressure",
        attributes: &[record(0x0000, TYPE_INT16, 30, 3600, Some(1))],
    },
    ReportingCluster {
        cluster: CLUSTER_ILLUMINANCE,
        name: "luminosity",
        attributes: &[record(0x0000, TYPE_UINT16, 30, 3600, Some(10))],
    },
    ReportingCluster {
        cluster: CLUSTER_OCCUPANCY,
        name: "motion",
        attributes: &[record(0x0000, TYPE_BITMAP8, 0, 3600, None)],
    },
    ReportingCluster {
        cluster: CLUSTER_ON_OFF,
        name: "on_off_state",
        attributes: &[record(0x0000, TYPE_BOOLEAN, 0, 3600, None)],
    },
    ReportingCluster {
        cluster: CLUSTER_LEVEL,
        name: "light_brightness",
        attributes: &[record(0x0000, TYPE_UINT8, 1, 3600, Some(1))],
    },
    ReportingCluster {
        cluster: CLUSTER_COLOR,
        name: "light_color",
        attributes: &[
            record(ATTRIBUTE_COLOR_TEMPERATURE, TYPE_UINT16, 1, 3600, Some(1)),
            record(ATTRIBUTE_CURRENT_X, TYPE_UINT16, 1, 3600, Some(16)),
            record(ATTRIBUTE_CURRENT_Y, TYPE_UINT16, 1, 3600, Some(16)),
        ],
    },
    ReportingCluster {
        cluster: CLUSTER_POWER,
        name: "battery",
        attributes: &[
            record(0x0021, TYPE_UINT8, 3600, 62_000, Some(2)),
            record(0x0020, TYPE_UINT8, 3600, 62_000, Some(1)),
        ],
    },
    ReportingCluster {
        cluster: CLUSTER_ELECTRICAL,
        name: "power",
        attributes: &[
            // Each longest silence is half of Sowel's stale window of the category (spec 090).
            record(ATTR_ACTIVE_POWER, TYPE_INT16, 10, 60, Some(1)),
            record(ATTR_RMS_CURRENT, TYPE_UINT16, 10, 150, Some(1)),
            record(ATTR_RMS_VOLTAGE, TYPE_UINT16, 60, 150, Some(1)),
            record(ATTR_POWER_FACTOR, TYPE_INT8, 60, 600, Some(5)),
        ],
    },
    ReportingCluster {
        cluster: CLUSTER_METERING,
        name: "energy",
        attributes: &[
            record(ATTR_SUMMATION_DELIVERED, TYPE_UINT48, 60, 300, Some(1)),
            // The power of a plug with Metering only (spec 048 R1); a plug with Electrical
            // Measurement takes its power from `0x0B04` and this one is not published.
            record(ATTR_INSTANTANEOUS_DEMAND, TYPE_INT24, 10, 60, Some(1)),
        ],
    },
    ReportingCluster {
        cluster: CLUSTER_WINDOW_COVERING,
        name: "shutter_position",
        attributes: &[record(ATTR_LIFT_PERCENTAGE, TYPE_UINT8, 1, 300, Some(1))],
    },
    ReportingCluster {
        cluster: CLUSTER_THERMOSTAT,
        name: "thermostat",
        attributes: &[
            record(ATTR_LOCAL_TEMPERATURE, TYPE_INT16, 30, 600, Some(10)),
            record(ATTR_HEATING_SETPOINT, TYPE_INT16, 1, 600, Some(10)),
        ],
    },
];

/// The reporting setup of a cluster, if it is one of the table.
pub fn reporting_cluster(cluster: u16) -> Option<&'static ReportingCluster> {
    REPORTING.iter().find(|r| r.cluster == cluster)
}

/// Where a cluster comes in the reporting table; past the table for any other.
pub fn cluster_rank(cluster: u16) -> usize {
    REPORTING
        .iter()
        .position(|r| r.cluster == cluster)
        .unwrap_or(REPORTING.len())
}

/// The name shown for a cluster in the `reporting:` line: what it measures, or its number.
pub fn cluster_name(cluster: u16) -> String {
    if cluster == REMOTE_ACTION {
        return "action".to_string();
    }
    reporting_cluster(cluster).map_or_else(|| format!("0x{cluster:04X}"), |r| r.name.to_string())
}

/// The clusters of `inputs` that are set up, in the table's order.
pub fn clusters_to_set_up(inputs: &[u16]) -> Vec<u16> {
    REPORTING
        .iter()
        .map(|r| r.cluster)
        .filter(|c| inputs.contains(c))
        .collect()
}
