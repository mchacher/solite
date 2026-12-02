//! Lumi's structure (spec 097): Aqara devices report their battery voltage inside a manufacturer
//! structure, not in the Power Configuration cluster. Zigbee2MQTT's `lumi_basic` reads it; only
//! the battery voltage (tag 0x01) is read here. Bytes in, measures out; no I/O.

use super::measures::{Measure, Value};
use super::zcl::{self, CLUSTER_BASIC, FrameType, fixed_size};

/// Lumi's manufacturer code.
const LUMI_CODE: u16 = 0x115F;
/// The cluster newer Aqara firmwares report on.
pub const CLUSTER_LUMI: u16 = 0xFCC0;
const COMMAND_REPORT_ATTRIBUTES: u8 = 0x0A;
const ATTRIBUTE_STRUCTURE: u16 = 0xFF01;
const ATTRIBUTE_STRUCTURE_NEW: u16 = 0x00F7;
const TYPE_OCTET_STRING: u8 = 0x41;
const TYPE_CHARACTER_STRING: u8 = 0x42;
const TAG_BATTERY_VOLTAGE: u8 = 0x01;
const TYPE_UINT16: u8 = 0x21;
/// The highest battery voltage taken as true, in mV.
const MAX_MILLIVOLTS: u16 = 5000;

/// The size of a value of `data_type` at the start of `bytes`, with the bytes it takes before the
/// value (a string's length byte); `None` for a size not known or a cut value.
fn value_span(data_type: u8, bytes: &[u8]) -> Option<(usize, usize)> {
    let (skip, length) = match data_type {
        TYPE_OCTET_STRING | TYPE_CHARACTER_STRING => (1, usize::from(*bytes.first()?)),
        0x43 | 0x44 => (
            2,
            usize::from(u16::from_le_bytes([*bytes.first()?, *bytes.get(1)?])),
        ),
        other => (0, fixed_size(other)?),
    };
    (bytes.len() >= skip + length).then_some((skip, length))
}

/// The battery voltage in a structure of `tag, type, value` records, if its tag 0x01 is there
/// before a value of unknown size or a cut.
fn structure_voltage(mut rest: &[u8]) -> Option<u16> {
    while let [tag, data_type, tail @ ..] = rest {
        let (skip, length) = value_span(*data_type, tail)?;
        let value = &tail[skip..skip + length];
        if *tag == TAG_BATTERY_VOLTAGE && *data_type == TYPE_UINT16 {
            let [low, high] = value else { return None };
            return Some(u16::from_le_bytes([*low, *high]));
        }
        rest = &tail[skip + length..];
    }
    None
}

/// The measures of a Report Attributes frame on `cluster` (Basic or 0xFCC0) with Lumi's
/// structure: the `voltage` (V, with its mV as `device_value`), when it is there and between 1
/// and 5000 mV. A frame of another manufacturer or any other attribute gives none.
pub fn measures(cluster: u16, frame: &[u8]) -> Vec<Measure> {
    let Ok((header, mut rest)) = zcl::parse_header(frame) else {
        return Vec::new();
    };
    if header.frame_type != FrameType::Global
        || header.command != COMMAND_REPORT_ATTRIBUTES
        || header.manufacturer.is_some_and(|code| code != LUMI_CODE)
    {
        return Vec::new();
    }
    while let [low, high, data_type, tail @ ..] = rest {
        let attribute = u16::from_le_bytes([*low, *high]);
        let Some((skip, length)) = value_span(*data_type, tail) else {
            break;
        };
        let value = &tail[skip..skip + length];
        let structure = matches!(
            (cluster, attribute, *data_type),
            (CLUSTER_BASIC, ATTRIBUTE_STRUCTURE, TYPE_CHARACTER_STRING)
                | (CLUSTER_BASIC, ATTRIBUTE_STRUCTURE_NEW, TYPE_OCTET_STRING)
                | (CLUSTER_LUMI, ATTRIBUTE_STRUCTURE_NEW, TYPE_OCTET_STRING)
        );
        if structure
            && let Some(millivolts) =
                structure_voltage(value).filter(|mv| (1..=MAX_MILLIVOLTS).contains(mv))
        {
            return vec![Measure {
                kind: "voltage",
                value: Value::Number(f64::from(millivolts) / 1000.0),
                unit: "V",
                device_value: Some(f64::from(millivolts)),
            }];
        }
        rest = &tail[skip + length..];
    }
    Vec::new()
}
